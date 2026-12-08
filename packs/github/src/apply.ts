// The writes of the GitHub pack: `setStatus` and `comment` on an issue, and `setStatus` on a Projects item (a draft,
// or an issue in a named project), which writes the Status field (`project-write.ts`). GitHub has no conditional
// write, so the version check is a read before the write: it catches an edit that was made before the caller asked,
// and not one that lands between the read and the write. A pull request is read-only here.
import type { ApplyParamsOutput, ApplyResultInput, TaskInput } from '@collide/pack-sdk'
import { ApiError } from './api.ts'
import type { Answer } from './api.ts'
import { DRAFT_ID, heldTask, readIssueItems, splitVersion } from './project-items.ts'
import type { IssueItem, Made } from './project-items.ts'
import { effectOf, madeOf, plain, refuse, writeStatus } from './project-write.ts'
import type { ProjectEnv } from './project-write.ts'
import { sameProject } from './projects.ts'
import { STATUSES, readIssue, sameRepo, taskOf } from './issues.ts'

/** What an apply needs of its source: the repositories and projects it reads, and the board's origin, as now. */
export type ApplyEnv = ProjectEnv

const ID = /^([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)#([0-9]+)$/
const GONE = [301, 404, 410]

/** The state a status name or category asks for, or the words that refuse it. */
type Target = { state: 'open' } | { state: 'closed'; reason: 'completed' | 'not_planned' }

const BY_NAME: Record<string, Target> = {
  open: { state: 'open' },
  ready: { state: 'open' },
  closed: { state: 'closed', reason: 'completed' },
  done: { state: 'closed', reason: 'completed' },
  not_planned: { state: 'closed', reason: 'not_planned' },
  dropped: { state: 'closed', reason: 'not_planned' },
}

const NO_STATUS = ['backlog', 'active', 'review']

/** The status name of the state a target leads to. */
const statusNameOf = (target: Target): string =>
  target.state === 'open' ? 'open' : target.reason === 'completed' ? 'closed' : 'not_planned'

/** What `setStatus` asks for, from its args, or the refusal. */
function targetOf(args: Record<string, unknown>): Target | ApplyResultInput {
  const status = args.status
  if (typeof status !== 'string') return refuse('setStatus needs a status')
  if (NO_STATUS.includes(status)) return refuse(`GitHub Issues have no ${status} status`)
  const target = BY_NAME[status]
  if (target === undefined) {
    return refuse(`GitHub Issues have no ${status} status: use ${STATUSES.map((known) => known.name).join(', ')}`)
  }
  const reason = args.state_reason
  if (reason === undefined || reason === null) return target
  if (status !== 'closed') return refuse('state_reason goes only with the status closed')
  if (reason !== 'completed' && reason !== 'not_planned') {
    return refuse('state_reason is completed or not_planned')
  }
  return { state: 'closed', reason }
}

const isRefusal = (value: Target | ApplyResultInput): value is ApplyResultInput => 'outcome' in value

/** The words of a write that GitHub refused: the missing permission when that is what the status says. */
function writeRefusal(error: ApiError, repo: string, classic: boolean | null): string {
  const said = plain(error.said)
  const because = said === '' ? '' : `: ${said}`
  if (error.status === 403 || error.status === 404) {
    const fix = classic
      ? 'the token needs the public_repo or repo scope: run `gh auth refresh -s public_repo`'
      : `the token needs Issues: read and write on ${repo}`
    return `GitHub would not let the token write to ${repo} (HTTP ${error.status}): ${fix}`
  }
  return `GitHub refused the write (HTTP ${error.status ?? 'none'})${because}`
}

/** The scopes that let a classic token write issues. */
const WRITES = ['public_repo', 'repo']

/** The statuses that are an issue's own state: they go by REST, in a project or not. */
const REST_STATUSES = ['open', 'closed', 'not_planned']

/** The status `setStatus` asks for, or the refusal. A state reason goes with `closed` alone. */
function statusOf(args: Record<string, unknown>): string | ApplyResultInput {
  const { status, state_reason: reason } = args
  if (typeof status !== 'string') return refuse('setStatus needs a status')
  if (reason !== undefined && reason !== null && status !== 'closed') {
    return refuse('state_reason goes only with the status closed')
  }
  return status
}

/**
 * Applies `setStatus` or `comment`. An `ApiError` that is not about the write itself (401, a rate limit, a network
 * failure, or any failure of the read before it) is thrown, for the caller to turn into the source's stale cause.
 */
export async function applyOp(env: ApplyEnv, params: ApplyParamsOutput): Promise<ApplyResultInput> {
  if (params.op !== 'setStatus' && params.op !== 'comment') {
    return refuse(`the GitHub source has no op ${params.op}`)
  }
  const draft = DRAFT_ID.exec(params.id ?? '')
  if (draft !== null) return applyToDraft(env, params, draft)
  const match = ID.exec(params.id ?? '')
  if (match === null) return refuse(`${params.id ?? 'no id'} is not a GitHub issue id like acme/edge#7`)
  const named = env.repos.find((name) => sameRepo(name, match[1] ?? ''))
  if (named === undefined && env.projects.length === 0) {
    return refuse(`${match[1] ?? ''} is not one of the repositories this board reads`)
  }

  let status: string | null = null
  if (params.op === 'setStatus') {
    const asked = statusOf(params.args)
    if (typeof asked !== 'string') return asked
    status = asked
  } else if (typeof params.args.body !== 'string' || params.args.body.trim() === '') {
    return refuse('a comment needs a body')
  }

  // The projects that hold the issue: a Status write goes to the first, and the task carries its option.
  const repoName = named ?? match[1] ?? ''
  const number = Number(match[2])
  const read =
    env.projects.length === 0 ? null : await readIssueItems(env.api, env.projects, repoName, number, env.statusField)
  const held = read?.held[0]
  if (read?.content.issue.pullRequest === true) return refuse('A pull request is read-only here')
  if (named === undefined && (held === undefined || status === null || REST_STATUSES.includes(status))) {
    return refuse(`${match[1] ?? ''} is not one of the repositories this board reads`)
  }
  if (read !== null && held !== undefined && status !== null && !REST_STATUSES.includes(status)) {
    return writeStatus(env, { project: held.project, itemId: held.id }, status, params.version)
  }
  if (named === undefined) return refuse(`${match[1] ?? ''} is not one of the repositories this board reads`)
  return applyToIssue(env, params, { repo: named, number, status, holds: held !== undefined })
}

/** `setStatus` on a draft is a Status write, and a draft has nothing else to write to. */
async function applyToDraft(
  env: ApplyEnv,
  params: ApplyParamsOutput,
  draft: RegExpExecArray,
): Promise<ApplyResultInput> {
  if (params.op === 'comment') return refuse('a draft item has no comments')
  const asked = statusOf(params.args)
  if (typeof asked !== 'string') return asked
  const project = env.projects.find((named) => sameProject(named, draft[1] ?? '', draft[2] ?? ''))
  if (project === undefined) {
    return refuse(`${draft[1] ?? ''}/projects/${draft[2] ?? ''} is not one of the projects this board names`)
  }
  return writeStatus(env, { project, itemId: draft[3] ?? '' }, asked, params.version)
}

/**
 * The Stage 5 writes of an issue, by REST. An issue a project holds is read with the option and the joined version: the
 * version it is asked for is checked by its issue half, and the answer is the joined task.
 */
async function applyToIssue(
  env: ApplyEnv,
  params: ApplyParamsOutput,
  issueAt: { repo: string; number: number; status: string | null; holds: boolean },
): Promise<ApplyResultInput> {
  const { repo, number, status, holds } = issueAt
  const path = `/repos/${repo}/issues/${number}`
  let target: Target | null = null
  if (status !== null) {
    const asked = targetOf(params.args)
    if (isRefusal(asked)) return asked
    target = asked
  }

  // What the issue is now. A gone issue and a pull request are answers, not failures.
  let current: Answer
  try {
    current = await env.api.get(path, { refuseRedirects: true })
  } catch (error) {
    if (error instanceof ApiError && error.status !== null && GONE.includes(error.status)) {
      return refuse('the issue no longer exists')
    }
    throw error
  }
  const issue = readIssue(current.body)
  if (issue.pullRequest) return refuse('A pull request is read-only here')
  const was = taskOf(issue, repo, env.origin)

  let classic: boolean | null = null
  if (current.scopes !== null) classic = !current.scopes.some((scope) => WRITES.includes(scope))
  /** The write's answer, or the refusal that GitHub's answer makes. 401, a rate limit and a network failure throw. */
  const write = async (send: () => Promise<Answer>): Promise<Answer | ApplyResultInput> => {
    try {
      return await send()
    } catch (error) {
      if (!(error instanceof ApiError)) throw error
      if (error.status === 401 || error.cls === 'rate_limit' || error.cls === 'network') throw error
      return refuse(writeRefusal(error, repo, classic))
    }
  }

  // The task as core holds it: an issue a project holds has its option and the joined version.
  const held = async (task: TaskInput): Promise<{ task: TaskInput; made?: Made }> => {
    if (!holds) return { task }
    const read = await readIssueItems(env.api, env.projects, repo, number, env.statusField)
    const item = read?.held[0]
    if (read === null || item === undefined) return { task }
    const joined: IssueItem = { ...item, content: read.content }
    return { task: heldTask(task, item, env.mapping), made: { ...madeOf(env, joined), plain: task } }
  }

  if (target !== null) {
    const before = await held(was)
    const asked = params.version
    if (asked !== undefined && asked !== null && splitVersion(asked).issue !== was.version) {
      return { outcome: 'conflict', current: before.task }
    }
    if (was.state.status === statusNameOf(target)) {
      return { outcome: 'ok', files: [], items: [], task: before.task, version: before.task.version }
    }
    const body =
      target.state === 'open'
        ? { state: 'open', state_reason: 'reopened' }
        : { state: 'closed', state_reason: target.reason }
    const answer = await write(() => env.api.patch(path, body))
    if ('outcome' in answer) return answer
    const now = await held(taskOf(readIssue(answer.body), repo, env.origin))
    env.note(now.task, now.made)
    const items = [effectOf(before.task, now.task)]
    return { outcome: 'ok', files: [], items, task: now.task, version: now.task.version }
  }

  const before = await held(was)
  const posted = await write(() => env.api.post(`${path}/comments`, { body: params.args.body }))
  if ('outcome' in posted) return posted
  const after = await env.api.get(path, { refuseRedirects: true })
  const now = await held(taskOf(readIssue(after.body), repo, env.origin))
  env.note(now.task, now.made)
  const items = [effectOf(before.task, now.task)]
  return { outcome: 'ok', files: [], items, task: now.task, version: now.task.version }
}
