// A Field column as a list (ts-0309-ga; note 106 of the board mock, `s-states-column`): which of the four states it is
// in, and its words. Pure, so a test needs no browser.
//
// What the data can tell (the item's "what counts as denied"):
// - Loading: the board is still settling (a source has not answered its first listing) and the column has no card.
// - Error: the column's one source is stale (`stale_sources`) and not quiet. Its cards stay, as of the last read.
// - Empty: no card.
// - Denied: the app has no signal that tells one source "not trusted" from "failed" (`StaleSource.cause` has no such
//   word), and no button that opens a source's sign-in, so no column is drawn denied: a gap, not a guess. The state is
//   in the shared part (`components/list-state.tsx`), and its words are here for the day a signal is.
import { CATEGORIES, type Column, type Lane } from './model.ts'
import type { FieldData, StaleSource } from './types.ts'

export type ColumnListState =
  | { readonly kind: 'read' }
  | { readonly kind: 'loading' }
  | { readonly kind: 'empty'; readonly hint: string }
  | { readonly kind: 'error'; readonly source: string; readonly reason: string }

/** The column's words in each state (the mock's `COLUMN_WORDS`, round 16). */
export const COLUMN_WORDS = {
  loading: (label: string) => `Loading ${label}`,
  empty: 'Nothing here.',
  error: (source: string) => `${source} did not answer.`,
  errorWhy: 'Its tasks stay as of the last read.',
  deniedTitle: (source: string) => `${source} is not trusted`,
  deniedWhy: 'Its tasks are not read until you trust it.',
  deniedAction: 'Review and trust…',
} as const

/** The line under the column's name in each state that is not read. */
export const COLUMN_SUB = {
  loading: 'loading',
  empty: 'nothing in it',
  error: 'could not be read',
  denied: 'not trusted',
} as const

/** The count in the column's head: "…" while loading, "–" when it could not be read and holds no card. */
export function columnCount(state: ColumnListState, cards: number): string | null {
  if (state.kind === 'loading') return '…'
  if (state.kind === 'error' && cards === 0) return '–'
  return null
}

/** When a task fills a column of each category: the small line of its empty state. */
const CATEGORY_HINT: Readonly<Record<(typeof CATEGORIES)[number]['id'], string>> = {
  backlog: 'A task shows here when it is filed and not yet ready to start.',
  ready: 'A task shows here when it is ready to start.',
  active: 'A task shows here when work on it starts.',
  review: 'A task shows here when its work waits on a review.',
  done: 'A task shows here when it is finished.',
  dropped: 'A task shows here when it is dropped.',
}

/** The small line of an empty column, from what the column means. */
export function emptyHint(column: Column): string {
  if (column.category !== undefined) return CATEGORY_HINT[column.category]
  if (column.key.startsWith('epic:')) return 'A task shows here when it is in this epic.'
  if (column.key.startsWith('label:')) return 'A task shows here when it has this label.'
  if (column.key.startsWith('source:')) return 'A task shows here when it is in this source.'
  return 'A task shows here when it is in this group.'
}

/**
 * The one source a column belongs to, or null when it holds more than one: a source column, or any column of a board
 * with only one source.
 */
export function sourceOfColumn(column: Column, data: Pick<FieldData, 'sources'>): string | null {
  if (column.key.startsWith('source:')) return column.key.slice('source:'.length)
  return data.sources.length === 1 ? (data.sources[0]?.name ?? null) : null
}

/** A source's stale answer that the app shows: one that is not quiet. */
const loudStale = (stale: readonly StaleSource[], source: string) =>
  stale.find((each) => each.source === source && each.quiet !== true) ?? null

export function columnStateOf(lane: Lane, data: Pick<FieldData, 'sources' | 'staleSources' | 'settling'>): ColumnListState {
  const source = sourceOfColumn(lane.column, data)
  const stale = source === null ? null : loudStale(data.staleSources, source)
  if (source !== null && stale !== null) return { kind: 'error', source, reason: stale.reason }
  if (lane.cards.length > 0) return { kind: 'read' }
  if (data.settling) return { kind: 'loading' }
  return { kind: 'empty', hint: emptyHint(lane.column) }
}
