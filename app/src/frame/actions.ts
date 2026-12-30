// The app's named actions, each with its key (Stage 6a, Named actions). Keys are bound from this list and nowhere
// else, so a key is changed here once. The palette (Stage 9d) and the in-app agent's tools (Stage 6b) use the names.
// A later item adds its actions to the list.
import type { TabId } from './tabs.ts'

/** Where a key is heard: anywhere in the window, on the Tasks page's board, in the task drawer, or on its edge. */
export type ActionScope = 'window' | 'tasks' | 'drawer' | 'drawer-edge'

export interface NamedAction {
  /** The name the palette and the agent use. */
  readonly name: string
  /** What it does, in a few words. */
  readonly label: string
  /** The `KeyboardEvent.key` that does it. */
  readonly key: string
  readonly scope: ActionScope
  /** The key is pressed with the command key on macOS, and with Ctrl elsewhere. Absent: with no modifier. */
  readonly mod?: true
}

export const ACTIONS = [
  { name: 'show-overview', label: 'Show the Overview', key: '0', scope: 'window' },
  { name: 'show-tasks', label: 'Show the Tasks page', key: '1', scope: 'window' },
  // The keys of the two tabs the Overview took over (ts-0543-rt), which hands still know.
  { name: 'show-runs', label: 'Show the runs, on the Overview', key: '2', scope: 'window' },
  { name: 'show-waiting', label: 'Show what waits for you, on the Overview', key: '3', scope: 'window' },
  { name: 'show-planning', label: 'Show Planning', key: '4', scope: 'window' },
  { name: 'show-comms', label: 'Show Comms', key: '5', scope: 'window' },
  { name: 'show-events', label: 'Show Events', key: '6', scope: 'window' },
  { name: 'filter-search', label: 'Search the board', key: '/', scope: 'window' },
  { name: 'card-down', label: 'Go to the card below', key: 'ArrowDown', scope: 'tasks' },
  { name: 'card-up', label: 'Go to the card above', key: 'ArrowUp', scope: 'tasks' },
  { name: 'card-right', label: 'Go to the next column', key: 'ArrowRight', scope: 'tasks' },
  { name: 'card-left', label: 'Go to the previous column', key: 'ArrowLeft', scope: 'tasks' },
  { name: 'card-open', label: 'Select the card', key: 'Enter', scope: 'tasks' },
  { name: 'drawer-close', label: 'Close the task drawer', key: 'Escape', scope: 'drawer' },
  { name: 'drawer-back', label: 'Go back through the task drawer', key: '[', scope: 'drawer', mod: true },
  { name: 'drawer-wider', label: 'Make the task drawer wider', key: 'ArrowLeft', scope: 'drawer-edge' },
  { name: 'drawer-narrower', label: 'Make the task drawer narrower', key: 'ArrowRight', scope: 'drawer-edge' },
  { name: 'open-palette', label: 'Open the command palette', key: 'k', scope: 'window', mod: true },
] as const satisfies readonly NamedAction[]

const SHOW = 'show-'

export type ActionName = (typeof ACTIONS)[number]['name']

/** The action a key does in a scope, or null. `mod` says the key is pressed with the modifier of `NamedAction`. */
export function actionForKey(key: string, scope: ActionScope, mod = false): ActionName | null {
  const found = ACTIONS.find(
    (action: NamedAction) =>
      action.scope === scope &&
      (action.key === key || (mod && action.key.length === 1 && action.key.toLowerCase() === key.toLowerCase())) &&
      (action.mod ?? false) === mod,
  )
  return found?.name ?? null
}

/** Whether the window runs on macOS, where the modifier is the command key. */
export function onMac(): boolean {
  return typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)
}

/** The keys of an event the modifier is read from. */
export interface ModifierKeys {
  readonly metaKey: boolean
  readonly ctrlKey: boolean
  readonly altKey: boolean
  readonly shiftKey: boolean
}

/** Whether the event has the modifier of an action: the command key on macOS, Ctrl elsewhere, and no other. */
export function hasModifier(event: ModifierKeys, mac = onMac()): boolean {
  if (event.altKey || event.shiftKey) return false
  return mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
}

/** The key of an action in words, with its modifier: ⌘[ on macOS, Ctrl+[ elsewhere. */
export function keyWords(name: ActionName, mac = onMac()): string {
  const action: NamedAction = ACTIONS.find((each) => each.name === name)!
  return action.mod === true ? `${mac ? '⌘' : 'Ctrl+'}${action.key}` : action.key
}

/** The key of an action, as the interface shows it. */
export function keyOf(name: ActionName): string {
  return ACTIONS.find((action) => action.name === name)!.key
}

/** The tab an action shows, or null for an action that shows none. */
export function tabOfAction(name: ActionName | null): TabId | null {
  if (name === 'show-runs' || name === 'show-waiting') return 'overview'
  return name !== null && name.startsWith(SHOW) ? (name.slice(SHOW.length) as TabId) : null
}
