// Every user action and every in-app agent tool call is one member of `UiAction` (0.15; 0.11). The reducer switches
// over `type` with an exhaustiveness check, so a member without a branch fails `tsc --noEmit`.
import type { Filters } from '../filters/model.ts'
import type {
  ActionSource,
  ColumnsChoice,
  Corpus,
  GroupsSurface,
  HighlightSurface,
  Lens,
  SurfaceId,
  ToolName,
  TracksFilter,
  UiState,
} from './state.ts'

/** A person's actions are typed by the window itself, so the reducer trusts their shape. */
export type UserAction =
  | { readonly type: 'user/corpus_loaded'; readonly corpus: Corpus }
  | { readonly type: 'user/surface_shown'; readonly surface: SurfaceId }
  | { readonly type: 'user/task_toggled'; readonly id: string }
  | { readonly type: 'user/tasks_scoped'; readonly scope: string }
  | { readonly type: 'user/filter_set'; readonly surface: 'tasks'; readonly filter: Filters }
  | { readonly type: 'user/filter_set'; readonly surface: 'tracks'; readonly filter: TracksFilter }
  /** The Columns menu: what the columns of the Tasks page are, a mode or Auto. It is one edit, so one Undo step. */
  | { readonly type: 'user/columns_set'; readonly groupBy: ColumnsChoice }
  | { readonly type: 'user/lens_cleared'; readonly surface: GroupsSurface }
  | { readonly type: 'user/highlight_cleared'; readonly surface: HighlightSurface }
  /** A group is selected as a whole (ts-0204-ea): its ids join the selection. It launches nothing. */
  | { readonly type: 'user/ids_selected'; readonly ids: readonly string[] }
  | { readonly type: 'user/ids_deselected'; readonly ids: readonly string[] }
  /** Keep, Close the lens and Clear the marks end the chip: it is dismissed, and the screen is left as it is. */
  | { readonly type: 'user/chip_dismissed' }
  /** A snapshot is opened: its lens is drawn again on the Tasks page, marked with its name and when it was saved. */
  | {
      readonly type: 'user/snapshot_opened'
      readonly name: string
      readonly lens: Lens
      readonly savedAt: string
    }
  | { readonly type: 'user/undo' }

/**
 * One call of an agent tool. `input` is what the agent sent, and it is untrusted (0.9): the reducer validates it
 * against the state before it applies anything, and a call that fails changes nothing. The tools' definitions and
 * the mapping from an MCP `tools/call` to this action are `tools.ts` and `call.ts`.
 */
export type AgentAction = {
  readonly [T in ToolName]: {
    readonly type: `agent/${T}`
    readonly source: ActionSource
    /** When the call was made, as an ISO time. It comes with the action so the reducer stays a pure function. */
    readonly at: string
    readonly input: unknown
  }
}[ToolName]

export type UiAction = UserAction | AgentAction
export type ActionType = UiAction['type']

/** Why an action was refused. The message tells the agent what to do and never holds a token or a path (0.9). */
export interface ActionError {
  readonly code: 'invalid_input' | 'unknown_id' | 'duplicate_id' | 'unknown_action'
  readonly message: string
}

/**
 * What applying an action gives. `state` is always the state to keep: on a refusal it is the very state that came in,
 * and `changed` is false when an action was valid and altered nothing, so that it left no chip and no snapshot.
 */
export type ActionResult =
  | { readonly ok: true; readonly state: UiState; readonly changed: boolean }
  | { readonly ok: false; readonly state: UiState; readonly error: ActionError }
