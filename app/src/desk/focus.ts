// Pure focus-on-feature state for the Desk (ts-0498-hb): shows only a feature's tasks with an optional reason per
// task, lets the person add or remove a task, return to the whole board, or undo the last change.

export interface FocusEntry {
  readonly key: string
  readonly reason: string
}

export interface FocusState {
  readonly label: string | null
  readonly entries: readonly FocusEntry[]
  readonly previous: { readonly label: string | null; readonly entries: readonly FocusEntry[] } | null
}

export const WHOLE_BOARD: FocusState = {
  label: null,
  entries: [],
  previous: null,
}

export function applyFocus(current: FocusState, label: string, entries: readonly FocusEntry[]): FocusState {
  return {
    label,
    entries,
    previous: { label: current.label, entries: current.entries },
  }
}

/** What the Desk asked for: its tasks in place of any focus, or the whole board when it names none. */
export function applyDeskFocus(
  current: FocusState,
  asked: { readonly label: string; readonly entries: readonly FocusEntry[] },
): FocusState {
  return asked.entries.length === 0 ? clearFocus(current) : applyFocus(current, asked.label, asked.entries)
}

export function removeFocusTask(current: FocusState, key: string): FocusState {
  const next = current.entries.filter((e) => e.key !== key)
  if (next.length === current.entries.length) return current
  return {
    label: next.length === 0 ? null : current.label,
    entries: next,
    previous: { label: current.label, entries: current.entries },
  }
}

export function addFocusTask(current: FocusState, entry: FocusEntry): FocusState {
  if (current.entries.some((e) => e.key === entry.key)) return current
  return {
    label: current.label ?? 'Focused tasks',
    entries: [...current.entries, entry],
    previous: { label: current.label, entries: current.entries },
  }
}

export function clearFocus(current: FocusState): FocusState {
  if (current.label === null && current.entries.length === 0) return current
  return {
    label: null,
    entries: [],
    previous: { label: current.label, entries: current.entries },
  }
}

export function undoFocus(current: FocusState): FocusState {
  if (current.previous === null) return current
  return {
    label: current.previous.label,
    entries: current.previous.entries,
    previous: null,
  }
}
