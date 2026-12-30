// Model of the command palette (Stage 9d; ts-0431-nc): lists every Stage 6a named action with its shortcut,
// searches tasks and runs by id and title, and gates every action by the exact condition the page's own button uses
// so the palette does nothing the page would refuse.
import { ACTIONS, type ActionName, type ActionScope, type NamedAction, keyWords, onMac } from './actions.ts'
import type { TabId } from './tabs.ts'

export type PaletteGroup = 'Navigation' | 'Board' | 'Task drawer' | 'Palette' | 'App'
export type ExtraCommandId = 'open-settings' | 'show-daemon-log'

export type Availability =
  | { readonly enabled: true }
  | { readonly enabled: false; readonly reason: string }

const YES: Availability = { enabled: true }
const no = (reason: string): Availability => ({ enabled: false, reason })

export interface PaletteActionContext {
  readonly tab: TabId
  readonly settingsOpen: boolean
  readonly hasBoard: boolean
  readonly boardMissing: boolean
  /** True when `FirstRunPage` ("Open a project") is shown in place of the board's `TasksPage`. */
  readonly firstRunOpen?: boolean
  /** False when the board's tasks have not loaded (`tasksPage.data === null`, loading or failed initial read). */
  readonly boardLoaded?: boolean
  /** True when the board renders `EmptyBoard` (`corpus.length === 0 && !settling`). */
  readonly boardEmpty?: boolean
  readonly drawerOpen: boolean
  readonly drawerCanBack: boolean
  readonly drawerHasEdge: boolean
  readonly hasCards: boolean
  /** True when the Tasks Board columns layout (which handles `card-*` keys) is active. */
  readonly boardLayout?: boolean
}

export interface PaletteActionSpec {
  readonly group: Exclude<PaletteGroup, 'App'>
  readonly availability: (ctx: PaletteActionContext) => Availability
}

const always = (): Availability => YES

const boardReady = (ctx: PaletteActionContext): Availability =>
  !ctx.hasBoard
    ? no('Open a board first')
    : ctx.boardMissing
      ? no('The board folder is missing')
      : ctx.firstRunOpen === true
        ? no('Finish opening this folder or choose a board first')
        : YES

const filtersReady = (ctx: PaletteActionContext): Availability => {
  const ready = boardReady(ctx)
  if (!ready.enabled) return ready
  if (ctx.boardLoaded === false) return no('The board is not loaded yet')
  if (ctx.boardEmpty === true) return no('No tasks on this board yet')
  return YES
}

const cardReady = (ctx: PaletteActionContext): Availability => {
  const ready = boardReady(ctx)
  if (!ready.enabled) return ready
  if (ctx.settingsOpen || ctx.tab !== 'tasks') return no('Open the Tasks page to move between cards')
  if (ctx.boardLayout === false) return no('Switch to the Board layout to move between cards')
  if (!ctx.hasCards) return no('No task cards are on the board')
  return YES
}

const drawerEdgeReady = (ctx: PaletteActionContext): Availability => {
  if (!ctx.drawerOpen) return no('No task drawer is open')
  if (!ctx.drawerHasEdge) return no('The task drawer cannot be resized here')
  return YES
}

/**
 * Exhaustive palette specification for every Stage 6a named action in `ACTIONS`.
 * TypeScript fails to compile if a new action is added to `ACTIONS` without an entry here.
 */
export const PALETTE_ACTION_SPECS: Record<ActionName, PaletteActionSpec> = {
  'show-overview': { group: 'Navigation', availability: always },
  'show-tasks': { group: 'Navigation', availability: always },
  'show-runs': { group: 'Navigation', availability: always },
  'show-waiting': { group: 'Navigation', availability: always },
  'show-planning': { group: 'Navigation', availability: always },
  'show-comms': { group: 'Navigation', availability: always },
  'show-events': { group: 'Navigation', availability: always },
  'filter-search': { group: 'Board', availability: filtersReady },
  'card-down': { group: 'Board', availability: cardReady },
  'card-up': { group: 'Board', availability: cardReady },
  'card-right': { group: 'Board', availability: cardReady },
  'card-left': { group: 'Board', availability: cardReady },
  'card-open': { group: 'Board', availability: cardReady },
  'drawer-close': {
    group: 'Task drawer',
    availability: (ctx) => (ctx.drawerOpen ? YES : no('No task drawer is open')),
  },
  'drawer-back': {
    group: 'Task drawer',
    availability: (ctx) =>
      !ctx.drawerOpen
        ? no('No task drawer is open')
        : !ctx.drawerCanBack
          ? no('No earlier task in the drawer')
          : YES,
  },
  'drawer-wider': { group: 'Task drawer', availability: drawerEdgeReady },
  'drawer-narrower': { group: 'Task drawer', availability: drawerEdgeReady },
  'open-palette': { group: 'Palette', availability: always },
}

export const EXTRA_COMMANDS: readonly {
  readonly id: ExtraCommandId
  readonly label: string
  readonly group: 'App'
  readonly keywords: string
}[] = [
  { id: 'open-settings', label: 'Open Settings', group: 'App', keywords: 'settings preferences config' },
  { id: 'show-daemon-log', label: 'Show the daemon log', group: 'App', keywords: 'daemon log logs tail diagnostics' },
]

/** Returns the names of any actions missing from `specs` (tested directly so drift always fails). */
export function missingPaletteActions(
  actions: readonly NamedAction[],
  specs: Readonly<Record<string, unknown>>,
): string[] {
  return actions.filter((action) => !Object.hasOwn(specs, action.name)).map((action) => action.name)
}

export interface PaletteTask {
  readonly key: string
  readonly shortId: string
  readonly title: string
  readonly status: string
}

export interface PaletteRun {
  readonly id: string
  readonly taskKey: string | null
  readonly title: string | null
  readonly workflow: string
  readonly state: string
}

export type PaletteItem =
  | {
      readonly kind: 'action'
      readonly id: string
      readonly name: ActionName
      readonly label: string
      readonly shortcut: string
      readonly scope: ActionScope
      readonly group: Exclude<PaletteGroup, 'App'>
      readonly enabled: boolean
      readonly disabledReason: string | null
    }
  | {
      readonly kind: 'command'
      readonly id: string
      readonly command: ExtraCommandId
      readonly label: string
      readonly shortcut: null
      readonly group: 'App'
      readonly enabled: true
      readonly disabledReason: null
    }
  | {
      readonly kind: 'task'
      readonly id: string
      readonly key: string
      readonly shortId: string
      readonly title: string
      readonly status: string
      readonly enabled: boolean
      readonly disabledReason: string | null
    }
  | {
      readonly kind: 'run'
      readonly id: string
      readonly runId: string
      readonly taskKey: string | null
      readonly title: string | null
      readonly workflow: string
      readonly state: string
      readonly enabled: true
      readonly disabledReason: null
    }

const DEFAULT_TASK_LIMIT = 8
const DEFAULT_RUN_LIMIT = 8
const SEARCH_RESULT_LIMIT = 20

function matchesTerms(haystack: string, terms: readonly string[]): boolean {
  const lower = haystack.toLowerCase()
  return terms.every((term) => lower.includes(term))
}

function rankMatch(primaryId: string, title: string, query: string): number {
  const idLower = primaryId.toLowerCase()
  const titleLower = title.toLowerCase()
  if (idLower === query) return 0
  if (idLower.startsWith(query)) return 1
  if (titleLower.startsWith(query)) return 2
  if (idLower.includes(query)) return 3
  return 4
}

/** Builds the complete list of named-action palette entries (one per entry in `ACTIONS`). */
export function actionPaletteItems(
  context: PaletteActionContext,
  mac = onMac(),
): Extract<PaletteItem, { kind: 'action' }>[] {
  return ACTIONS.map((action) => {
    const spec = PALETTE_ACTION_SPECS[action.name]
    const avail = spec.availability(context)
    return {
      kind: 'action' as const,
      id: `action:${action.name}`,
      name: action.name,
      label: action.label,
      shortcut: keyWords(action.name, mac),
      scope: action.scope,
      group: spec.group,
      enabled: avail.enabled,
      disabledReason: avail.enabled ? null : avail.reason,
    }
  })
}

export interface BuildPaletteArgs {
  readonly query: string
  readonly context: PaletteActionContext
  readonly tasks: readonly PaletteTask[]
  readonly runs: readonly PaletteRun[]
  readonly mac?: boolean
}

/**
 * Produces the filtered, ordered palette items for `query`.
 * When `query` is blank, every named action is returned so the palette always lists the full Stage 6a list.
 */
export function buildPaletteItems({ query, context, tasks, runs, mac = onMac() }: BuildPaletteArgs): PaletteItem[] {
  const q = query.trim().toLowerCase()
  const terms = q === '' ? [] : q.split(/\s+/).filter(Boolean)

  const allActions = actionPaletteItems(context, mac)
  const actions =
    terms.length === 0
      ? allActions
      : allActions
          .filter((item) => matchesTerms(`${item.name} ${item.label} ${item.group} ${item.shortcut}`, terms))
          .sort((a, b) => rankMatch(a.name, a.label, q) - rankMatch(b.name, b.label, q))

  const commands = EXTRA_COMMANDS.filter(
    (cmd) => terms.length === 0 || matchesTerms(`${cmd.id} ${cmd.label} ${cmd.keywords}`, terms),
  ).map((cmd) => ({
    kind: 'command' as const,
    id: `cmd:${cmd.id}`,
    command: cmd.id,
    label: cmd.label,
    shortcut: null,
    group: cmd.group,
    enabled: true as const,
    disabledReason: null,
  }))

  const taskAvail = boardReady(context)
  const matchedTasks = (
    terms.length === 0
      ? tasks.slice(0, DEFAULT_TASK_LIMIT)
      : tasks
          .filter((task) => matchesTerms(`${task.key} ${task.shortId} ${task.title}`, terms))
          .sort(
            (a, b) =>
              Math.min(rankMatch(a.shortId, a.title, q), rankMatch(a.key, a.title, q)) -
              Math.min(rankMatch(b.shortId, b.title, q), rankMatch(b.key, b.title, q)),
          )
          .slice(0, SEARCH_RESULT_LIMIT)
  ).map((task) => ({
    kind: 'task' as const,
    id: `task:${task.key}`,
    key: task.key,
    shortId: task.shortId,
    title: task.title,
    status: task.status,
    enabled: taskAvail.enabled,
    disabledReason: taskAvail.enabled ? null : taskAvail.reason,
  }))

  const matchedRuns = (
    terms.length === 0
      ? runs.slice(0, DEFAULT_RUN_LIMIT)
      : runs
          .filter((run) => matchesTerms(`${run.id} ${run.taskKey ?? ''} ${run.title ?? ''} ${run.workflow}`, terms))
          .sort(
            (a, b) =>
              rankMatch(a.id, a.title ?? a.taskKey ?? a.workflow, q) -
              rankMatch(b.id, b.title ?? b.taskKey ?? b.workflow, q),
          )
          .slice(0, SEARCH_RESULT_LIMIT)
  ).map((run) => ({
    kind: 'run' as const,
    id: `run:${run.id}`,
    runId: run.id,
    taskKey: run.taskKey,
    title: run.title,
    workflow: run.workflow,
    state: run.state,
    enabled: true as const,
    disabledReason: null,
  }))

  return [...actions, ...commands, ...matchedTasks, ...matchedRuns]
}
