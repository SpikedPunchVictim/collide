// The state of the window's UI: one value, changed only by the reducer (0.15, Pass 1: one reducer for UI state). It is
// plain data with no React type, so a reducer test needs no browser. Ids are plain strings: the window's own state
// mirrors no protocol type, because it holds what the screen shows, not what the daemon stores.
//
// The Tasks page's part of the state is the Tasks page's own (ts-0202-ab): its filter is the filter bar's choices, so a
// `set_view` shows as chips, and its sort and grouping are what the Tasks page lays its columns out by.
import { type Filters, NO_FILTERS } from '../filters/model.ts'

/** The four surfaces the in-app agent may open (0.11). Queue and Experiments have no view of their own yet. */
export const SURFACES = ['tasks', 'tracks', 'queue', 'experiments'] as const
export type SurfaceId = (typeof SURFACES)[number]

/** The two surfaces that have a view the agent may set, a lens and highlights (0.11, `set_view`). */
export const VIEW_SURFACES = ['tasks', 'tracks'] as const
export type ViewSurface = (typeof VIEW_SURFACES)[number]

/** The surfaces that have a lens from `show_groups` (0.11, `show_groups`; revision 14, features Sort). */
export const GROUPS_SURFACES = ['tasks', 'tracks', 'features'] as const
export type GroupsSurface = (typeof GROUPS_SURFACES)[number]

/** The surfaces that have highlights from `highlight` (0.11; Tracks and Queue items, ts-0429-af). */
export const HIGHLIGHT_SURFACES = ['tasks', 'tracks', 'queue'] as const
export type HighlightSurface = (typeof HIGHLIGHT_SURFACES)[number]

/** The surfaces a tool call may reach today (0.11; Tracks and runs added in Stage 9d, ts-0429-af). */
export const BUILT_VIEW_SURFACES: readonly ViewSurface[] = ['tasks', 'tracks']
export const BUILT_GROUPS_SURFACES: readonly GroupsSurface[] = ['tasks', 'tracks', 'features']
export const BUILT_HIGHLIGHT_SURFACES: readonly HighlightSurface[] = ['tasks', 'tracks', 'queue']
export const BUILT_SURFACES: readonly SurfaceId[] = ['tasks', 'tracks', 'queue', 'experiments']

/** What `query` may be asked for today. */
export const BUILT_SUBJECTS = ['tasks', 'runs', 'features'] as const
export const QUERY_SUBJECTS = ['tasks', 'runs', 'features'] as const

export type SortDir = 'asc' | 'desc'

/** Run filters are status, task, workflow and ids (0.11). */
export interface TracksFilter {
  readonly status?: readonly string[]
  readonly task?: readonly string[]
  readonly workflow?: readonly string[]
  readonly ids?: readonly string[]
}

export const TASKS_SORT_KEYS = ['id', 'title', 'epic', 'labels', 'status'] as const
export type TasksSortKey = (typeof TASKS_SORT_KEYS)[number]

/** Tracks sorts are total, start, end, spend, wait, and `phase:<name>`, the seconds a run spent in that phase. */
export const TRACKS_SORT_KEYS = ['total', 'start', 'end', 'spend', 'wait'] as const
export type TracksSortKey = (typeof TRACKS_SORT_KEYS)[number] | `phase:${string}`

export interface Sort<Key extends string> {
  readonly by: Key
  readonly dir: SortDir
}

/** 0.11: `status` is the source's own, `category` the six of 0.10. */
export const GROUP_BYS = ['status', 'category', 'epic', 'label', 'source'] as const
export type GroupBy = (typeof GROUP_BYS)[number]

/**
 * What the person picked in the Columns menu (ts-0304-xv, note 102): one of the five modes, or Auto. Only the person
 * can pick Auto; the agent's `group_by` stays the five modes.
 */
export type ColumnsChoice = GroupBy | 'auto'

/** A clock window on Tracks: two times such as `09:15` (0.11). */
export interface ClockWindow {
  readonly from: string
  readonly to: string
}

/**
 * A view is typed state and stays live over the corpus (0.11, a view and a lens are two things). The Tasks page's
 * filter is the filter bar's choices: task filters are epic, status, label, source, text and ids, and each is a chip.
 */
export interface TasksView {
  readonly filter: Filters
  readonly sort: Sort<TasksSortKey> | null
  readonly groupBy: ColumnsChoice | null
}

export interface TracksView {
  readonly filter: TracksFilter
  readonly sort: Sort<TracksSortKey> | null
  readonly window: ClockWindow | null
}

/** Who made a change: the agent and model that made it, or a client outside the window (0.11, Chips). */
export type ActionSource =
  | { readonly kind: 'agent'; readonly agent: string; readonly model: string }
  | { readonly kind: 'external' }

export interface LensGroup {
  readonly name: string
  readonly ids: readonly string[]
  readonly reason: string
}

/**
 * A lens is a judgement at a moment, not an expression, so it does not follow the corpus (0.11). The ids left out of
 * every group show as "not grouped", dimmed or hidden by `rest`. The strings are the agent's words, cleaned.
 */
export interface Lens {
  readonly title: string
  readonly groups: readonly LensGroup[]
  readonly rest: 'dim' | 'hide'
  readonly source: ActionSource
  readonly at: string
}

/** Marks ids and filters nothing (0.11, `highlight`). */
export interface Highlight {
  readonly ids: readonly string[]
  readonly note: string | null
  readonly title: string | null
  readonly source: ActionSource
  readonly at: string
}

export type PerViewSurface<T> = { readonly [S in ViewSurface]: T }
export type PerGroupsSurface<T> = { readonly [S in GroupsSurface]: T }
export type PerHighlightSurface<T> = { readonly [S in HighlightSurface]: T }

/**
 * Everything an agent tool call may change, and so everything a snapshot holds. A snapshot is a reference to the
 * value that was replaced, which is safe because the reducer never mutates one.
 */
export interface ScreenState {
  readonly surface: SurfaceId
  /** The item open on each surface, from `open` with an id. */
  readonly selection: { readonly [S in SurfaceId]: string | null }
  readonly tasks: TasksView
  readonly tracks: TracksView
  readonly lens: PerGroupsSurface<Lens | null>
  readonly highlight: PerHighlightSurface<Highlight | null>
}

/**
 * What the window holds of the corpus that the agent's calls are validated against (0.9: ids are checked against the
 * window's live state, and an invented id rejects the whole call). Only ids and names: the rows live elsewhere.
 * `epics`, `statuses`, `labels` and `sources` are the values a Tasks filter may name.
 */
export interface Corpus {
  readonly tasks: readonly string[]
  /** The Tasks page's tasks through its view, before the filter bar: a lens's "not grouped" is counted over them. */
  readonly inView: readonly string[]
  readonly runs: readonly string[]
  /** Task ids attached to listed runs across all open boards, for Tracks `filter.task`. */
  readonly runTasks: readonly string[]
  readonly phases: readonly string[]
  /** Queue item ids the window holds, for `highlight` and `open` on the Queue. */
  readonly queueItems: readonly string[]
  /** Feature ids (`<proposalKey>#<F<n>>`) of proposals that are not dropped, for Sort (revision 14). */
  readonly features: readonly string[]
  readonly epics: readonly string[]
  readonly statuses: readonly string[]
  readonly labels: readonly string[]
  readonly sources: readonly string[]
}

export const NO_CORPUS: Corpus = {
  tasks: [],
  inView: [],
  runs: [],
  runTasks: [],
  phases: [],
  queueItems: [],
  features: [],
  epics: [],
  statuses: [],
  labels: [],
  sources: [],
}

export type ToolName = 'query' | 'set_view' | 'show_groups' | 'highlight' | 'open'

/**
 * The chip a screen-changing call leaves (0.11, Chips). `statement` is Collide's own words, built from the validated
 * action. `title` and `reason` are the agent's, shown as plain text and marked as the agent's.
 */
export interface Chip {
  readonly id: string
  readonly tool: ToolName
  readonly source: ActionSource
  readonly at: string
  readonly statement: string
  readonly title: string | null
  readonly reason: string | null
  /**
   * The Tasks page's view as this change left it, for a `set_view` on the Tasks page. Save as View writes it, so a
   * person's later edit of the filter does not change what is saved (ts-0203-xn).
   */
  readonly view?: TasksView
  /**
   * The Tracks view as this change left it, for a `set_view` on Tracks. Saving it keeps its filter and sort, and drops
   * its clock window (0.11, A view and a lens are two things).
   */
  readonly tracksView?: TracksView
  /**
   * The lens a `show_groups` change made, or a snapshot opened again drew, so Save snapshot keeps what was drawn even
   * after a later change of the screen (ts-0204-ea). Never a view: a lens has no expression to save.
   */
  readonly lens?: Lens
  /** Which surface a chip changed, so each surface ignores chips meant for another. */
  readonly surface?: SurfaceId | 'features'
  /** Set on the chip of a snapshot opened again: its name, and when it was saved (ISO). Its Undo is not offered. */
  readonly snapshot?: { readonly name: string; readonly savedAt: string }
  /** The person closed the chip with Keep, Close the lens or Clear the marks: no chip shows until a new change. */
  readonly dismissed?: boolean
  readonly undone: boolean
}

/**
 * The state a change replaced, taken at that call, for Undo (0.11). One deep: Undo undoes the last change only, and a
 * person's own change to the screen drops it.
 */
export interface UndoSnapshot {
  readonly chip: string
  readonly before: ScreenState
}

export interface UiState {
  readonly screen: ScreenState
  /**
   * The board and view the Tasks page's filter, sort and grouping are for, or null before the Tasks page says. They go
   * with the view: when it changes, they start again (`user/tasks_scoped`).
   */
  readonly tasksScope: string | null
  readonly corpus: Corpus
  /** The tasks a person selected, to Launch (0.11). Not part of a snapshot. */
  readonly selectedTasks: readonly string[]
  readonly chips: readonly Chip[]
  readonly undo: UndoSnapshot | null
  readonly nextChip: number
}

export function initialState(): UiState {
  return {
    screen: {
      surface: 'tasks',
      selection: { tasks: null, tracks: null, queue: null, experiments: null },
      tasks: { filter: NO_FILTERS, sort: null, groupBy: null },
      tracks: { filter: {}, sort: null, window: null },
      lens: { tasks: null, tracks: null, features: null },
      highlight: { tasks: null, tracks: null, queue: null },
    },
    tasksScope: null,
    corpus: NO_CORPUS,
    selectedTasks: [],
    chips: [],
    undo: null,
    nextChip: 1,
  }
}
