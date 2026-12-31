// The shapes Tracks and Queue hold, named from the generated protocol types, as `components/types.ts` does.
import type { QueueItem, RunSummary } from '../components/types.ts'
import type {
  BoardListResultOutput,
  DaemonAgentVersionsResultOutput,
  GuardModeOutput,
  GuardSourceOutput,
  PresenceOutput,
  QueueAnswerParamsInput,
  QueueAnswerResultOutput,
  RunDiffResultOutput,
  RunGuardResultOutput,
  RunRecordResultOutput,
  UserFlagOutput,
} from '../owner/generated.ts'

export type { QueueItem, RunSummary }
export type BoardSummary = BoardListResultOutput['boards'][number]
/** Why a board is missing: its folder is gone, is no longer a checkout, or now holds another repository. */
export type MissingReason = NonNullable<BoardSummary['missing_reason']>
export type AgentVersions = DaemonAgentVersionsResultOutput['agents'][number]
/** What `run.record` gives: the cap a run started with, the failure of its phase, and its model calls. */
export type RunRecord = RunRecordResultOutput
/** A host a person allowed for the run, with its role and when: one row of `run.record`'s `held_hosts`. */
export type HeldHost = NonNullable<RunRecord['held_hosts']>[number]

/** One connection a run's proxy answered: one row of `run.record`'s `egress_decisions`. */
export type EgressRecord = NonNullable<RunRecord['egress_decisions']>[number]
/** A branch or tag of the main checkout that a run changed and should not have, or the word it was not compared. */
export type RefFinding = NonNullable<RunRecord['ref_findings']>[number]
export type DiffResult = RunDiffResultOutput
/** How much a run's agent asks before it acts (ts-0246-ft), and where that came from. */
export type GuardMode = GuardModeOutput
export type GuardSource = GuardSourceOutput
/** Whether a person is there to answer what would ask (ts-0251-fc): `absent` is "Don't wait for me". */
export type Presence = PresenceOutput
/** What `run.guard` says of a board: the mode a launch would get, its source, and the reason when it needs one. */
export type GuardFacts = RunGuardResultOutput
/** One setting of the person's own Claude settings that can change how a run asks, with its sentence (ts-0256-jw). */
export type UserFlag = UserFlagOutput
/**
 * The daemon's answer to `run.guard`, with what it was asked: the board, and the mode the person had chosen then
 * (`null` when none), so an answer for a board or a mode no longer shown is told from the one that is (ts-0262-jp).
 */
export interface GuardRead {
  readonly board: string
  readonly asked: GuardMode | null
  readonly facts: GuardFacts
}
export type DiffFile = DiffResult['files'][number]
export type FilePatch = NonNullable<DiffResult['patch']>
export type ItemAnswer = QueueAnswerParamsInput['answer']
export type AnsweredResult = Exclude<QueueAnswerResultOutput, { outcome: 'refused' }>

/** The run the page shows, and its task. `board` and `prompt` are null for a run whose task is not found. */
export interface Followed {
  readonly board: string | null
  readonly task: string | null
  readonly prompt: string | null
  readonly run: string
}

/**
 * An item a run left for the person (ts-0240-fu). `private` is one its agent filed, which is in no branch and no diff
 * and can be kept, folded, carried or dismissed. `kept` is one that was, now in the checkout and not committed.
 * `branch` is a plan item the run's branch adds, which comes with Accept as any file of the branch does.
 */
export interface FollowUp {
  /** The item's key, as the daemon takes it: `plan:ts-0001-aa`. */
  readonly key: string
  readonly id: string
  readonly title: string
  /** One line of what it is about, or null when it says nothing yet. */
  readonly brief: string | null
  readonly where: 'private' | 'kept' | 'branch'
  /** Where the file is, as the provider reports it. */
  readonly path: string | null
  /** The version read, which a Keep, Fold, Carry, Dismiss or Resolve sends back. */
  readonly version: string
  /** The item's kind (`task`, `question`, etc.). Defaults to `task` when absent. */
  readonly kind?: string
  /** The item's status (`ready`, `dropped`, `resolved`, etc.). */
  readonly status?: string
  /** The item's category (`ready`, `done`, `dropped`, etc.). */
  readonly category?: 'backlog' | 'ready' | 'active' | 'review' | 'done' | 'dropped'
  /** What the agent suggested (`keep`, `carry`, `dismiss`, or `fold:<id>`). */
  readonly suggest?: string | null
  /** A question's options, with the recommended one first when it is in the list. */
  readonly options?: readonly string[]
  /** A question's recommended option, when present in `options`. */
  readonly recommended?: string | null
  /** A resolved question's answer (from its `## Decision` section). */
  readonly decision?: string | null
  /** Why the item moved (`fields.reason`), e.g. a dismiss reason or `folded into <id>`. */
  readonly reason?: string | null
  /** Target item id from a `folded-into` link, when folded. */
  readonly foldedInto?: string | null
}

/** A line folded into the run's task's `## Success criteria` after the run started (0.10, Task flow). */
export interface FoldedLine {
  readonly line: string
  readonly date: string
  readonly id: string
  readonly title: string
}

/** One of the four answers of 0.10's Task flow for a found-work follow-up. */
export type FollowUpAnswer =
  | { readonly kind: 'keep' }
  | { readonly kind: 'fold'; readonly into: string }
  | { readonly kind: 'carry' }
  | { readonly kind: 'dismiss'; readonly reason?: string }
