// An issue or pull request as GitHub's issues endpoint sends it, read into the one shape the pack uses, and then into a
// task. Nothing here talks to GitHub.
import type { TaskInput } from '@collide/pack-sdk'
import { ApiError } from './api.ts'

export const STATUSES = [
  { name: 'open', category: 'ready' },
  { name: 'closed', category: 'done' },
  { name: 'not_planned', category: 'dropped' },
] as const

/** What the pack keeps of an entry of the issues endpoint. */
export interface Issue {
  number: number
  title: string
  body: string | null
  state: 'open' | 'closed'
  stateReason: string | null
  updatedAt: string
  closedAt: string | null
  labels: string[]
  assignees: string[]
  /** The address of the issue on github.com, which the UI opens. */
  url: string
  author: string | null
  association: string | null
  pullRequest: boolean
}

const bad = (what: string): never => {
  throw new ApiError('other', `GitHub sent an issue the pack cannot read: ${what}`)
}

const text = (value: unknown, name: string): string => (typeof value === 'string' ? value : bad(`${name} is not text`))

const textOrNull = (value: unknown): string | null => (typeof value === 'string' ? value : null)

/** The names of a list of labels, which GitHub sends as objects (and once sent as plain strings). */
const labelsOf = (value: unknown): string[] =>
  (Array.isArray(value) ? value : [])
    .map((label: unknown) => (typeof label === 'string' ? label : (label as { name?: unknown } | null)?.name))
    .filter((name): name is string => typeof name === 'string')

const loginsOf = (value: unknown): string[] =>
  (Array.isArray(value) ? value : [])
    .map((person: unknown) => (person as { login?: unknown } | null)?.login)
    .filter((login): login is string => typeof login === 'string')

/** Reads one entry of the issues endpoint. An entry the pack cannot read is an error: a list is whole or fails. */
export function readIssue(raw: unknown): Issue {
  if (typeof raw !== 'object' || raw === null) return bad('the issue is not an object')
  const issue = raw as Record<string, unknown>
  const number = issue.number
  if (typeof number !== 'number' || !Number.isInteger(number) || number < 1) return bad('number is not a count')
  const state = issue.state
  if (state !== 'open' && state !== 'closed') return bad(`state is ${JSON.stringify(state)}`)
  return {
    number,
    title: text(issue.title, 'title'),
    body: textOrNull(issue.body),
    state,
    stateReason: textOrNull(issue.state_reason),
    updatedAt: text(issue.updated_at, 'updated_at'),
    closedAt: textOrNull(issue.closed_at),
    labels: labelsOf(issue.labels),
    assignees: loginsOf(issue.assignees),
    url: text(issue.html_url, 'html_url'),
    author: textOrNull((issue.user as { login?: unknown } | null)?.login),
    association: textOrNull(issue.author_association),
    pullRequest: typeof issue.pull_request === 'object' && issue.pull_request !== null,
  }
}

/** GitHub's owner and repository names are not case sensitive. */
export const sameRepo = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()

/** The repo of an `html_url` such as `https://github.com/Acme/Edge/issues/7`, or null. */
const ISSUE_URL = /^https?:\/\/[^/]+\/([^/]+\/[^/]+)\/(?:issues|pull)\/\d+/
const repoOfUrl = (url: string): string | null => ISSUE_URL.exec(url)?.[1] ?? null

/**
 * The name of the repo as GitHub spells it: the one `html_url` names when it is the repo that was read (the case may
 * differ), otherwise the name the request used.
 */
export function spelledRepo(issue: Issue, requested: string): string {
  const named = repoOfUrl(issue.url)
  return named !== null && sameRepo(named, requested) ? named : requested
}

const statusOf = (issue: Issue): (typeof STATUSES)[number] => {
  const name = issue.state === 'open' ? 'open' : issue.stateReason === 'not_planned' ? 'not_planned' : 'closed'
  return STATUSES.find((status) => status.name === name) ?? STATUSES[0]
}

/** Why a task cannot be launched here, or null when it can. Only the board's own repository can be. */
function launchReason(issue: Issue, repo: string, origin: string | null): string | null {
  if (issue.pullRequest) return 'A pull request is read-only here'
  if (origin === null) return `The checkout has no GitHub origin: launch from a board in ${repo}`
  if (!sameRepo(origin, repo)) return `No board here for ${repo}: launch from a board in that repository`
  return null
}

/**
 * The task for an issue of `requested` (the repo name the pack asked GitHub for). `origin` is the board's own
 * repository, or null when the checkout has none on GitHub. The key and id keep the case GitHub spells.
 */
export function taskOf(issue: Issue, requested: string, origin: string | null): TaskInput {
  const repo = spelledRepo(issue, requested)
  const id = `${repo}#${issue.number}`
  const status = statusOf(issue)
  const reason = launchReason(issue, repo, origin)
  const provenance = {
    ...(issue.author === null ? {} : { author: issue.author }),
    ...(issue.association === null ? {} : { association: issue.association }),
  }
  return {
    key: `github:${id}`,
    id,
    title: issue.title,
    ...(issue.body === null ? {} : { body: issue.body }),
    state: { status: status.name, category: status.category },
    version: issue.updatedAt,
    kind: issue.pullRequest ? 'pull-request' : 'issue',
    links: [],
    owners: issue.assignees,
    labels: issue.labels,
    fields: {
      repo,
      number: issue.number,
      url: issue.url,
      state_reason: issue.stateReason,
      launchable: reason === null,
      launch_reason: reason,
    },
    ...(Object.keys(provenance).length === 0 ? {} : { provenance }),
  }
}

/** The start of the closed window, as GitHub's `since` takes it: `days` before `now` (epoch milliseconds). */
export const windowStart = (now: number, days: number): string =>
  new Date(now - days * 86_400_000).toISOString().replace(/\.\d{3}Z$/, 'Z')

/** Whether a closed issue was closed before `start` (an ISO time); one with no close time is kept. */
export const closedBefore = (issue: Issue, start: string): boolean =>
  issue.state === 'closed' && issue.closedAt !== null && issue.closedAt < start
