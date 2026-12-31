// The words of runs and of what waits (0.11, "Who it is for": plain words before ids and terms of art, a state in words
// as well as in colour). The words of a run's state, a Queue kind and an answer are in `../components/words.ts`, and are
// used as they are. Each function here is total over its type, so a new tag fails `pnpm typecheck` until it has words.
import { durationWords } from '../components/words.ts'
import { countOf, countWords as digits, dayWords } from '../lib/format.ts'
import type { ToolKind } from '../components/types.ts'
import type { AgentVersions, DiffFile, FollowUp, HeldHost, RunSummary } from './types.ts'

type PhaseState = RunSummary['phases'][number]['instances'][number]['state']

/** Where one phase of a run is, as a sentence about the agent. */
export function phaseWords(state: PhaseState): string {
  switch (state.state) {
    case 'pending':
      return 'Getting ready'
    case 'running':
      return 'The agent is working'
    case 'paused':
      if (state.cause === 'person') return 'You paused the run'
      return state.cause === 'ask_human' ? 'The agent is waiting for your answer' : 'The agent is paused'
    case 'ended':
      return 'The agent has finished'
    case 'failed':
      return 'The agent failed'
    case 'stopped':
      return 'The agent was stopped'
    case 'lost':
      return 'Lost contact with the agent'
  }
}

/** What a permission request asks to do, as a request: the words of `TOOL_KIND_WORDS` say what was done. */
export const REQUEST_WORDS: Record<ToolKind, string> = {
  read: 'Wants to read a file',
  edit: 'Wants to change a file',
  delete: 'Wants to delete a file',
  move: 'Wants to move a file',
  search: 'Wants to search',
  execute: 'Wants to run a command',
  think: 'Wants to think',
  fetch: 'Wants to fetch a web page',
  other: 'Wants to use a tool',
}

export const INPUT_UNKNOWN_WORDS = 'input not available until approved'

const STATUS_WORDS: Record<DiffFile['status'], string> = {
  added: 'new',
  modified: 'changed',
  deleted: 'deleted',
  renamed: 'renamed',
}

export function fileStatusWords(status: DiffFile['status']): string {
  return STATUS_WORDS[status]
}

/** A file's counts as words: a binary file has none. */
export function countWords(file: DiffFile): string {
  if (file.additions == null || file.deletions == null) return 'binary file'
  return `${digits(file.additions)} added, ${digits(file.deletions)} removed`
}

export interface Chip {
  /** The chip's accessible name. */
  readonly name: string
  readonly text: string
  readonly tooltip: string
  /** Set for the in-use chip when its version is outside the tested range: the words that mark it. */
  readonly flag: string | null
}

export interface VersionChips {
  readonly inUse: Chip
  /** Null when the daemon sends no published versions (`claude.check_published: false`): the chip is hidden. */
  readonly published: Chip | null
}

function smokeWords(agent: AgentVersions, nowMs: number): string {
  const { smoke } = agent
  if (smoke == null) return agent.in_tested_range === false ? 'The smoke check has not run on this version yet.' : ''
  if (smoke.passed) return `The smoke check passed ${dayWords(smoke.at_ms, nowMs)}.`
  return `The smoke check failed ${dayWords(smoke.at_ms, nowMs)}${smoke.reason ? `: ${smoke.reason}` : ''}.`
}

function inUseChip(agent: AgentVersions, nowMs: number): Chip {
  const outside = agent.in_tested_range === false
  const range = `Tested from ${agent.tested.from} through ${agent.tested.through}.`
  const why =
    agent.in_use == null ? (agent.in_use_error ?? 'Collide could not read the version of Claude.') : null
  const lead = outside ? 'This version is outside the range Collide has tested.' : null
  return {
    name: `Claude version in use: ${agent.in_use ?? 'unknown'}`,
    text: agent.in_use ?? 'unknown',
    tooltip: [lead, why, range, smokeWords(agent, nowMs)].filter((part) => part).join(' '),
    flag: outside ? 'Outside the tested range' : null,
  }
}

function publishedChip(agent: AgentVersions, nowMs: number): Chip | null {
  const { published } = agent
  if (published == null) return null
  const latest = published.latest ?? 'unknown'
  const parts = [
    published.stable ? `Stable is ${published.stable}.` : null,
    published.fetched_ms == null ? null : `Checked ${durationWords(Math.max(0, nowMs - published.fetched_ms))} ago.`,
    published.error ? `The last check failed: ${published.error}.` : null,
  ]
  return {
    name: `Latest published Claude version: ${latest}`,
    text: `latest ${latest}`,
    tooltip: parts.filter((part) => part).join(' '),
    flag: null,
  }
}

/** The two chips (0.3, Two version chips), or none when the daemon gave no entry for the agent. */
export function versionChips(agent: AgentVersions | null, nowMs: number): VersionChips | null {
  if (agent === null) return null
  return { inUse: inUseChip(agent, nowMs), published: publishedChip(agent, nowMs) }
}

/** The notice after an answer that worked, in words. */
export const ACCEPTED_WORDS = 'Accepted. The work is merged into your checkout.'
export const QUEUED_WORDS = 'Collide could not finish this and added another item that needs you.'
export const INTEGRATING_WORDS = 'Accepted. The pull request is open and not merged yet.'
export const SENT_BACK_WORDS = 'Sent back. The agent is working on it again.'
export const DISMISSED_WORDS = 'Dismissed. Nothing was written.'

/** The notices of the card of a source that could not be checked (ts-0289-fe; the mock's `answerSourceCheck`). */
export const sourceFreshWords = (source: string) => `${source} checked: it is fresh. The card is gone.`
export const sourceStillStaleWords = (source: string) =>
  `${source} still could not be checked. The card stays, and so do its tasks.`
export const sourceDismissedWords = (source: string) =>
  `Dismissed. It shows again if ${source} is fresh and fails again, or after a restart.`

/** The notice of Dismiss on the card of a status the board does not map (ts-0300-rw; mock note 108). */
export const STATUS_DISMISSED_WORDS = 'Dismissed. It shows again after a restart, while the option stays unmapped.'
export const DISCARDED_WORDS = 'Discarded. The work and its copy of the project are deleted.'
/** What an answer to a permission request did. */
export const ALLOWED_ONCE_WORDS = 'Allowed once. The agent carries on.'
export const DENIED_WORDS = 'Denied. The agent is told no, and the run goes on.'
export const NO_BOARD_WORDS = 'Choose a repository first.'

/** The words of a Keep that found the item changed since the page read it (ts-0240-fu). */
export const keepChangedWords = (id: string): string =>
  `${id} changed since the page read it. It is read again: press Keep in the plan again.`

export const foldChangedWords = (id: string): string =>
  `${id} changed since the page read it. It is read again: try Fold into… again.`

export const dismissChangedWords = (id: string): string =>
  `${id} changed since the page read it. It is read again: try Dismiss again.`

export const resolveChangedWords = (id: string): string =>
  `${id} changed since the page read it. It is read again: answer it again.`

/** What a re-prompt built from a resolved follow-up question sends to the next run. */
export const formatQuestionReprompt = (followUp: Pick<FollowUp, 'id' | 'title'>, answer: string): string =>
  `Answer to question ${followUp.id} (${followUp.title}): ${answer.trim()}`

/** The question Accept asks when the run filed follow-ups that are not in the plan. `count` is above zero. */
export const acceptQuestionWords = (count: number): string =>
  `This run filed ${countOf(count, 'follow-up')} that ${count === 1 ? 'is' : 'are'} not in your plan.`

/** The diff lists a capped number of files, so plan items the branch adds may be among those left out. */
export function unlistedPlanItemsWords(more: number): string | null {
  if (more <= 0) return null
  return (
    `The branch changes ${countOf(more, 'more file')} than Collide lists; ` +
    'plan items among them are not shown.'
  )
}

/** What discarding does to the follow-ups, or null when the run has none to speak of. */
export function discardFollowUpWords(followUps: readonly FollowUp[]): string | null {
  const parts = []
  if (followUps.some((each) => each.where === 'private')) {
    parts.push("Follow-ups it filed stay private: they are not in the agent's copy, and discard leaves them.")
  }
  if (followUps.some((each) => each.where === 'branch')) parts.push('Plan items on its branch are deleted with it.')
  return parts.length === 0 ? null : parts.join(' ')
}

// ---- why a call asks, and the host card (Stage 3e; ts-0254-dc) ---------------------------------------------------

/**
 * Why a call asks, by the kind of reason Claude gave (`decision_reason_type`; the daemon's own type for a host is
 * `host`). The type is Claude's word, never shown as it came.
 */
const REASON_WORDS: Readonly<Record<string, string>> = {
  host: "This board's list of hosts",
  hook: "Collide's rule for this run",
  other: "Claude's own check",
  subcommandResults: "Claude's check of a command with several parts",
  sandboxOverride: 'A call that asks to leave the sandbox',
}

/** What a reason type this page has no words for shows: not the type itself. */
export const UNKNOWN_REASON_WORDS = 'Another reason'

/** The reason type in plain words, or null when the call gave no type. A type with no words here shows as another. */
export function reasonTypeWords(type: string | null | undefined): string | null {
  if (type == null || type.trim() === '') return null
  return Object.hasOwn(REASON_WORDS, type) ? REASON_WORDS[type]! : UNKNOWN_REASON_WORDS
}

/** Why a host is asked about: the sandbox asks for every host that is not on the board's list. */
export const HOST_WHY_WORDS = 'It is not on the list for this board or its pack.'

/** What a yes to Allow for this run covers, and for how long. */
export const allowForRunWords = (host: string, role: string): string =>
  `${host}, for the ${role} role, until this run ends. You can revoke it.`

/** What a yes to Allow for this phase covers. The phase is unnamed when the daemon gave none. */
export const allowForPhaseWords = (host: string, phase: string | null): string =>
  `${host}, for this ${phase === null ? '' : `${phase} `}phase only. The next phase asks again.`

export const DENY_HOST_WORDS = 'Claude is told no, and the run goes on.'

/** The warning on a host that serves git: a script could push with the saved sign-in (0.11; open question 33). */
export const GIT_HOST_WARNING = 'A script in this run could push with your saved sign-in.'
export const gitHostWords = (host: string): string =>
  `${host} serves git, so it has no Allow for this run: a yes covers this phase only.`

/** A refusal of the daemon starts with these words, then says its own. */
export const REFUSED_WORDS = 'Collide refused that.'

/** The notices after a host answer or a Revoke that worked. */
export const allowedForRunNotice = (host: string, run: string, role: string): string =>
  `${host}: allowed for ${run}, for the ${role} role. It ends when the run ends; Revoke ends it sooner.`
export const allowedForPhaseNotice = (host: string, phase: string | null): string =>
  `${host}: allowed for this ${phase === null ? '' : `${phase} `}phase. The next phase asks again.`
export const deniedHostNotice = (run: string): string => `Denied. ${run} was told no, and goes on.`
export const revokedNotice = (host: string): string =>
  `Revoked. ${host} stays reachable until the current phase ends. The next phase asks again.`

export const HELD_HOSTS_CAPTION =
  "Revoke: from the run's next phase, you are asked again for the host; the phase running now keeps it. " +
  'Every one ends when the run ends.'

export const heldRoleWords = (held: HeldHost): string => `${held.role} role`

export const SANDBOX_SOURCE_WORDS = 'Claude’s sandbox'
export const PERSON_SOURCE_WORDS = 'You'
export const DAEMON_SOURCE_WORDS = 'Collide'
export const PROXY_SOURCE_WORDS = 'Run’s proxy'
export const PROXY_NO_REVOKE_WORDS = 'Set when the run started; no Revoke'
export const HOST_DENIED_RULE_WORDS = 'You denied the host'
export const NO_RULE_WORDS = 'No rule named'

