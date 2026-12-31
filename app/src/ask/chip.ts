// What the chip on the Tasks page says (ts-0203-xn; 0.11, Chips and "A lens made from task text alone"; notes 49, 50
// and 53 of the board mock): the word of its kind, who made it and when, the flag about reads, and the view that Save
// as View writes. Plain functions over data, so each rule is tested with no page.
import type { ViewEntry } from '../tasks/types.ts'
import { type Save, celOf } from '../filters/model.ts'
import { clockWords, countOf } from '../lib/format.ts'
import type { ViewInput } from '../owner/generated.ts'
import type { ActionSource, Chip, UiState } from '../ui/state.ts'
import type { AskRun } from './model.ts'

/** The tools whose chip the Tasks page shows: a view, a lens (its board is ts-0204-ea's) and marked tasks. */
const TASKS_TOOLS = ['set_view', 'show_groups', 'highlight'] as const

/** The chip the Tasks page shows: the latest change to its view that is not undone. A taken-back change shows no chip. */
export function shownChip(state: UiState): Chip | null {
  const found = state.chips.filter(
    (chip) =>
      !chip.undone &&
      chip.dismissed !== true &&
      (chip.surface === undefined || chip.surface === 'tasks') &&
      (TASKS_TOOLS as readonly string[]).includes(chip.tool),
  )
  return found.at(-1) ?? null
}

/** The chip Tracks shows: the latest Tracks or Queue change that is not undone or dismissed. */
export function shownTracksChip(state: UiState): Chip | null {
  const found = state.chips.filter(
    (chip) =>
      !chip.undone &&
      chip.dismissed !== true &&
      (chip.surface === 'tracks' || chip.surface === 'queue') &&
      (TASKS_TOOLS as readonly string[]).includes(chip.tool),
  )
  return found.at(-1) ?? null
}

/** The word on the chip's badge. */
export function chipWord(chip: Chip): string {
  if (chip.snapshot !== undefined) return 'Snapshot'
  return { set_view: 'View', show_groups: 'Lens', highlight: 'Marked', query: '', open: '' }[chip.tool]
}

/**
 * What the ask looked at, in the words of the chip's last line: the files it read and the searches it made, each said
 * only when there were some. An external client's reads are not visible.
 */
export function readsWords(run: AskRun | null): string {
  if (run === null) return 'its reads are not visible'
  const said = [
    run.reads === 0 ? null : `${countOf(run.reads, 'file')} read`,
    run.searches === 0 ? null : countOf(run.searches, 'search', 'searches'),
  ].filter((part) => part !== null)
  return said.length === 0 ? 'no files read' : said.join(', ')
}

/**
 * The flag of note 50: a lens made with no read says so, and a lens of a client whose reads Collide cannot see says
 * that. It informs and blocks nothing. It waits for the end of the ask, since a read may still come before it.
 */
export type Flag = 'no-read' | 'not-visible'

export function flagOf(chip: Chip, run: AskRun | null): Flag | null {
  if (chip.tool !== 'show_groups' || chip.snapshot !== undefined) return null
  if (run === null) return 'not-visible'
  return run.endedAt !== null && run.reads === 0 && run.searches === 0 ? 'no-read' : null
}

export const FLAG_WORDS: Readonly<Record<Flag, { readonly bold: string; readonly rest: string }>> = {
  'no-read': { bold: 'No files were read in this ask.', rest: ' These groups come from task text alone.' },
  'not-visible': { bold: "This client's reads are not visible to Collide.", rest: '' },
}

/** The time of a change, as the chip says it: hours and minutes on a 24-hour clock. */
export function timeWords(at: string): string {
  const time = Date.parse(at)
  return Number.isNaN(time) ? at : clockWords(time)
}

/** Who made a change or a lens: the agent and model, or an external client. */
export function sourceWords(source: ActionSource): string {
  return source.kind === 'external' ? 'external client' : `${source.agent} (${source.model})`
}

export const byWords = (chip: Chip): string => sourceWords(chip.source)

/**
 * The words of why the ask chip's change cannot be saved over this view, or null. The chip writes a `where` from the
 * view's own, so a built-in view, which has none, and one that names tasks or walks to a goal are refused. (The filter
 * bar's Save copies those views in whole: `saveOf` in `../filters/model.ts`.)
 */
function cannotSave(base: ViewEntry | undefined): string | null {
  if (base?.source.type === 'builtin') {
    return `${base.view.name} is a built-in view, a rule no file can say. Start from All tasks instead.`
  }
  if ((base?.view.include?.length ?? 0) > 0 || (base?.view.closure ?? null) !== null) {
    return 'This view names tasks or walks to a goal, which a filter in a file would not reach.'
  }
  return null
}

/**
 * The view that Save as View writes for a `set_view` chip: the view's `where` with the chip's filter and-ed in, as the
 * filter bar writes it, and the chip's grouping and sort as `layout.groupBy` and `layout.sort`. It is the view the
 * change made, so a later edit of the filter is not in it. A built-in view or one that names tasks cannot be a base.
 */
export function savedViewOf(chip: Chip, base: ViewEntry | undefined, name: string): Save {
  const title = name.trim()
  if (title === '') return { why: 'Give the view a name.' }
  if (chip.tool !== 'set_view' || chip.view === undefined) {
    return { why: 'Only a change of the view can be saved as one.' }
  }
  const why = cannotSave(base)
  if (why !== null) return { why }
  const { filter, sort, groupBy } = chip.view
  const where = celOf(filter, base?.view.where)
  const nothing = groupBy === null || groupBy === 'auto'
  if (where === null && sort === null && nothing) return { why: 'This change sets nothing a view could keep.' }
  const view = base?.view
  const saved: { -readonly [K in keyof ViewInput]: ViewInput[K] } = { name: title }
  if (where !== null) saved.where = where
  if ((view?.exclude?.length ?? 0) > 0) saved.exclude = view!.exclude
  // Auto is a view with no `groupBy`, so over a view that groups, the copy drops it and keeps the rest of the layout.
  const { groupBy: own, ...rest } = view?.layout ?? {}
  const kept = groupBy === 'auto' ? undefined : (groupBy ?? own)
  const layout = { ...rest, ...(kept == null ? {} : { groupBy: kept }), ...(sort === null ? {} : { sort }) }
  if (Object.keys(layout).length > 0) saved.layout = layout
  return { view: saved }
}

/** The `layout.groupBy` the view saved from this chip will have, for the dialog to say, or null when it has none. */
export function keptColumnsOfChip(chip: Chip, base: ViewEntry | undefined): string | null {
  const groupBy = chip.view?.groupBy ?? null
  if (groupBy === 'auto') return null
  return groupBy ?? base?.view.layout?.groupBy ?? null
}
