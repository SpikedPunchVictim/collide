// The shapes the thin-loop page holds, named from the generated protocol types, as `components/types.ts` does.
import type { QueueItem, RunSummary } from '../components/types.ts'
import type {
  BoardListResultOutput,
  DaemonAgentVersionsResultOutput,
  QueueAnswerParamsInput,
  QueueAnswerResultOutput,
  RunDiffResultOutput,
  RunRecordResultOutput,
} from '../owner/generated.ts'

export type { QueueItem, RunSummary }
export type BoardSummary = BoardListResultOutput['boards'][number]
/** Why a board is missing: its folder is gone, is no longer a checkout, or now holds another repository. */
export type MissingReason = NonNullable<BoardSummary['missing_reason']>
export type AgentVersions = DaemonAgentVersionsResultOutput['agents'][number]
/** What `run.record` gives: the cap a run started with, the failure of its phase, and its model calls. */
export type RunRecord = RunRecordResultOutput
export type DiffResult = RunDiffResultOutput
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
