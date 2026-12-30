// Pure helpers for the Hosts tab of Settings (ts-0486-hk): hosts from both `run.hosts` files and hosts runs on this
// board have asked for, with the same host-name and git-host rules as `core/src/run_hosts.rs`.
import { dayWords } from '../lib/format.ts'
import type {
  AskedHostAnswerOutput,
  ConfigHostsResultOutput,
  RunHostScopeOutput,
} from '../owner/generated.ts'

export type RunHostScope = RunHostScopeOutput
export type AskedHostAnswer = AskedHostAnswerOutput
export type HostsData = ConfigHostsResultOutput

/** Hosts that always serve git, whatever a board's remotes say (`core/src/run_hosts.rs::GIT_HOSTS`). */
export const GIT_HOSTS: readonly string[] = ['github.com', 'gitlab.com']

const MAX_HOST_BYTES = 253
const MAX_LABEL_BYTES = 63

/** Where a `run.hosts` entry applies, in plain words. */
export const SCOPE_WORD: Readonly<Record<RunHostScope, string>> = {
  global: 'Every board',
  board: 'This board',
}

/** What was answered when a run asked for a host, in plain words. */
export const ANSWER_WORD: Readonly<Record<AskedHostAnswer, string>> = {
  allowed_run: 'Allowed for the run',
  allowed_phase: 'Allowed for the phase',
  denied: 'Denied',
  denied_no_person: 'Denied (no person present)',
  revoked: 'Revoked',
}

export const HOSTS_EXPLANATION =
  "Runs reach these hosts without asking, besides the hosts of each pack's role. " +
  'A change holds from the next phase on.'

export const COMMENT_RULE_WORDS =
  'Saving refuses to write a file that has a comment. Edit the file by hand if it has one.'

/** Whether `host` serves git: one of `GIT_HOSTS` or `extraGitHosts`, or a subdomain under one. */
export function isGitHost(host: string, extraGitHosts: readonly string[] = []): boolean {
  const lower = host.trim().toLowerCase()
  const all = [...GIT_HOSTS, ...extraGitHosts.map((each) => each.toLowerCase())]
  return all.some((gitHost) => lower === gitHost || lower.endsWith(`.${gitHost}`))
}

/** Why `host` serves git and cannot be added to `run.hosts`. */
export function gitHostRefusal(host: string): string {
  return (
    `${host.toLowerCase()} serves git, so it cannot be added to run.hosts; ` +
    'a git host is allowed for one phase at a time, when it is asked about.'
  )
}

/** Why `typed` is not a valid host name, matching `core/src/run_hosts.rs::check_host`, or null when valid. */
export function checkHostName(typed: string): string | null {
  const host = typed.trim().toLowerCase()
  if (host === '') return 'Enter a host name.'
  if (host.includes('://')) return `\`${host}\` has a scheme; write the host name alone.`
  if (host.includes('*')) return `\`${host}\` has a wildcard; name each host.`
  if (host.includes('/')) return `\`${host}\` has a path; write the host name alone.`
  if (host.includes(':')) return `\`${host}\` has a port; write the host name alone.`
  const labels = host.split('.')
  const labelOk = (label: string) =>
    label.length > 0 &&
    label.length <= MAX_LABEL_BYTES &&
    !label.startsWith('-') &&
    !label.endsWith('-') &&
    /^[a-z0-9-]+$/.test(label)
  if (host.length > MAX_HOST_BYTES || !labels.every(labelOk)) {
    return `\`${host}\` is not a host name (dot-separated labels of letters, digits and hyphens).`
  }
  return null
}

/** Why `typed` cannot be added to `run.hosts` (bad host name or git host), or null when it can. */
export function hostProblem(typed: string, extraGitHosts: readonly string[] = []): string | null {
  const invalid = checkHostName(typed)
  if (invalid !== null) return invalid
  const lower = typed.trim().toLowerCase()
  if (isGitHost(lower, extraGitHosts)) return gitHostRefusal(lower)
  return null
}

export interface HostRow {
  readonly host: string
  readonly scope: RunHostScope
  readonly scopeWord: string
  readonly path: string
  readonly hasComment: boolean
}

/** Every host from both `run.hosts` files, sorted by host then scope (`global` first). */
export function hostRows(data: HostsData): readonly HostRow[] {
  const rows: HostRow[] = []
  for (const file of data.files) {
    for (const host of file.hosts ?? []) {
      rows.push({
        host: host.toLowerCase(),
        scope: file.scope,
        scopeWord: SCOPE_WORD[file.scope],
        path: file.path,
        hasComment: file.has_comment ?? false,
      })
    }
  }
  rows.sort((a, b) => a.host.localeCompare(b.host) || (a.scope === b.scope ? 0 : a.scope === 'global' ? -1 : 1))
  return rows
}

/** The hosts already on either file's `run.hosts` list, lowercased. */
export function listedHosts(data: HostsData): ReadonlySet<string> {
  const set = new Set<string>()
  for (const file of data.files) {
    for (const host of file.hosts ?? []) set.add(host.toLowerCase())
  }
  return set
}

export interface AskedHostRow {
  readonly host: string
  readonly lastAskedMs: number
  readonly lastAskedWord: string
  readonly run: string
  readonly task: string
  readonly answer: AskedHostAnswer
  readonly answerWord: string
  readonly git: boolean
  readonly gitReason: string | null
}

/** Asked-for hosts not already on `run.hosts`, newest first, with plain words and git-host refusal reasons. */
export function askedHostRows(data: HostsData, nowMs: number): readonly AskedHostRow[] {
  const listed = listedHosts(data)
  const extraGit = data.git_hosts ?? []
  return (data.asked ?? [])
    .filter((item) => !listed.has(item.host.toLowerCase()))
    .map((item) => {
      const host = item.host.toLowerCase()
      const git = item.git === true || isGitHost(host, extraGit)
      return {
        host,
        lastAskedMs: item.last_asked_ms,
        lastAskedWord: dayWords(item.last_asked_ms, nowMs),
        run: item.run,
        task: item.task ?? item.run,
        answer: item.answer,
        answerWord: ANSWER_WORD[item.answer],
        git,
        gitReason: git ? gitHostRefusal(host) : null,
      }
    })
}
