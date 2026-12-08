// The writes of the GitHub pack: `setStatus` and `comment` on an issue. GitHub has no conditional write, so the
// version check is a read before the write: it catches an edit that was made before the caller asked, and not one
// that lands between the read and the PATCH. A pull request is read-only here.
import type { ApplyParamsOutput, ApplyResultInput, TaskInput } from '@collide/pack-sdk'
import { ApiError } from './api.ts'
import type { Answer, ApiClient } from './api.ts'
import { DRAFT_ID } from './project-items.ts'
import { STATUSES, readIssue, sameRepo, taskOf } from './issues.ts'

/** What an apply needs of its source: the effective repositories and the board's origin, as they are now. */
export interface ApplyEnv {
  api: ApiClient
  repos: string[]
  origin: string | null
  /** Records a task that a write produced, so that the next poll does not tell it again. */
  note(task: TaskInput): void
}

const ID = /^([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)#([0-9]+)$/
const GONE = [301, 404, 410]
const MAX_SAID = 200

const refuse = (message: string): ApplyResultInput => ({ outcome: 'refused', message })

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

/** GitHub's own words as one short line of plain text. */
const plain = (said: string): string => {
  const line = said.replace(/[\u0000-\u001f\u007f-\u009f]+/g, ' ').trim()
  return line.length > MAX_SAID ? `${line.slice(0, MAX_SAID)}...` : line
}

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

/**
 * Applies `setStatus` or `comment`. An `ApiError` that is not about the write itself (401, a rate limit, a network
 * failure, or any failure of the read before it) is thrown, for the caller to turn into the source's stale cause.
 */
export async function applyOp(env: ApplyEnv, params: ApplyParamsOutput): Promise<ApplyResultInput> {
  if (params.op !== 'setStatus' && params.op !== 'comment') {
    return refuse(`the GitHub source has no op ${params.op}`)
  }
  if (DRAFT_ID.test(params.id ?? '')) return refuse('A draft item has no issue to write to')
  const match = ID.exec(params.id ?? '')
  if (match === null) return refuse(`${params.id ?? 'no id'} is not a GitHub issue id like acme/edge#7`)
  const repo = env.repos.find((name) => sameRepo(name, match[1] ?? ''))
  if (repo === undefined) return refuse(`${match[1] ?? ''} is not one of the repositories this board reads`)
  const path = `/repos/${repo}/issues/${match[2]}`

  let target: Target | null = null
  if (params.op === 'setStatus') {
    const asked = targetOf(params.args)
    if (isRefusal(asked)) return asked
    target = asked
  } else if (typeof params.args.body !== 'string' || params.args.body.trim() === '') {
    return refuse('a comment needs a body')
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

  if (target !== null) {
    if (params.version !== undefined && params.version !== null && params.version !== was.version) {
      return { outcome: 'conflict', current: was }
    }
    if (was.state.status === statusNameOf(target)) {
      return { outcome: 'ok', files: [], items: [], task: was, version: was.version }
    }
    const body =
      target.state === 'open'
        ? { state: 'open', state_reason: 'reopened' }
        : { state: 'closed', state_reason: target.reason }
    const answer = await write(() => env.api.patch(path, body))
    if ('outcome' in answer) return answer
    const now = taskOf(readIssue(answer.body), repo, env.origin)
    env.note(now)
    return { outcome: 'ok', files: [], items: [effectOf(was, now)], task: now, version: now.version }
  }

  const posted = await write(() => env.api.post(`${path}/comments`, { body: params.args.body }))
  if ('outcome' in posted) return posted
  const after = await env.api.get(path, { refuseRedirects: true })
  const now = taskOf(readIssue(after.body), repo, env.origin)
  env.note(now)
  return { outcome: 'ok', files: [], items: [effectOf(was, now)], task: now, version: now.version }
}

type Effect = Extract<ApplyResultInput, { outcome: 'ok' }>['items'][number]

const effectOf = (from: TaskInput, to: TaskInput): Effect => ({
  key: to.key,
  version: to.version,
  from: { category: from.state.category, status: from.state.status },
  to: { category: to.state.category, status: to.state.status },
})
