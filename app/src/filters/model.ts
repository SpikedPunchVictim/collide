// The filter bar's rules (ts-0190-tz; Stage 6a, Filter bar; 0.11, Filter bar to view): what a person has chosen,
// the CEL that is, the groups the tasks offer and their counts, and the view that Save as a view writes. Plain
// functions over data, so each rule is tested with no page. The bar is a form for the `filter` of `task.list`: the
// board is the view asked for, narrowed by this expression.
import type { ViewInput } from '../owner/generated.ts'
import { CATEGORIES, shownName, sourceOf } from '../field/model.ts'
import { countOf, countWords } from '../lib/format.ts'
import type { ColumnsChoice, GroupBy } from '../ui/state.ts'
import type { Category, Collection, Task, ViewEntry } from '../field/types.ts'

/** What the person has chosen. A group with nothing in it is no choice; the groups are and-ed, the values or-ed. */
export interface Filters {
  /** Collection ids, as `plan:ep-...`: the Epic box. */
  readonly epics: readonly string[]
  readonly categories: readonly Category[]
  readonly sources: readonly string[]
  readonly labels: readonly string[]
  /** The source's own status names, as `ready` or `in_review`. A view or an agent sets them; the bar shows them. */
  readonly statuses: readonly string[]
  /** Task keys: only these tasks show. A view or an agent sets them; the bar only shows them. */
  readonly ids: readonly string[]
  /** Searched for in the title and the key. */
  readonly text: string
}

export const NO_FILTERS: Filters = {
  epics: [],
  categories: [],
  sources: [],
  labels: [],
  statuses: [],
  ids: [],
  text: '',
}

/** What joins one term to the next in the expression: a line each, so Advanced reads as the mock's does. */
const AND = '\n  && '

export const isFiltering = (filters: Filters) => celOf(filters) !== null

/**
 * How many choices are made: each value of a group is one, the tasks named by key are one, and a search with some text
 * in it is one.
 */
export function filterCount(filters: Filters): number {
  const chips = filters.epics.length + filters.categories.length + filters.sources.length + filters.labels.length
  const named = filters.statuses.length + (filters.ids.length === 0 ? 0 : 1)
  return chips + named + (filters.text.trim() === '' ? 0 : 1)
}

/** What the heading says of a saved view: its name as shown, and how many filters are on top of it, if any. */
export function headingOf(view: string, filters: Filters): string {
  const count = filterCount(filters)
  const name = shownName(view)
  return count === 0 ? name : `${name} + ${countOf(count, 'filter')}`
}

/** A value in or out of a group, the others keeping their order. */
export function toggle<T>(chosen: readonly T[], value: T): T[] {
  return chosen.includes(value) ? chosen.filter((each) => each !== value) : [...chosen, value]
}

/** A CEL string. JSON's quoting is CEL's: `"` and `\` are escaped, so any text stays one string. */
const quoted = (text: string) => JSON.stringify(text)

/** The text as a pattern that matches only itself. */
const literal = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

const anyOf = (terms: readonly string[]) => (terms.length === 1 ? terms[0]! : `(${terms.join(' || ')})`)

/**
 * The expression the choices write, or null for none. `where` is the view's own and goes first, in brackets. The
 * groups come in the order of the bar: Epic, where it stands, its status, where it comes from, labels, the tasks
 * named, then the search.
 */
export function celOf(filters: Filters, where?: string | null): string | null {
  const terms: string[] = []
  if (where !== undefined && where !== null && where.trim() !== '') terms.push(`(${where})`)
  if (filters.epics.length > 0) terms.push(anyOf(filters.epics.map((id) => `${quoted(id)} in collections`)))
  if (filters.categories.length > 0) terms.push(`category in [${filters.categories.map(quoted).join(', ')}]`)
  if (filters.statuses.length > 0) terms.push(`status in [${filters.statuses.map(quoted).join(', ')}]`)
  if (filters.sources.length > 0) terms.push(`source in [${filters.sources.map(quoted).join(', ')}]`)
  if (filters.labels.length > 0) terms.push(anyOf(filters.labels.map((label) => `${quoted(label)} in labels`)))
  if (filters.ids.length > 0) terms.push(`key in [${filters.ids.map(quoted).join(', ')}]`)
  const text = filters.text.trim()
  if (text !== '') {
    // The strings extension is not on, so `matches` with the case flag stands for a lower-cased `contains`.
    const pattern = quoted(`(?i)${literal(text)}`)
    terms.push(`(title.matches(${pattern}) || key.matches(${pattern}))`)
  }
  return terms.length === 0 ? null : terms.join(AND)
}

export interface CategoryGroup {
  readonly id: Category
  readonly word: string
  readonly count: number
}

/** What the view's tasks offer to choose between, with how many tasks each choice would keep. */
export interface Groups {
  /** All six, in their order, even those with no task. */
  readonly categories: readonly CategoryGroup[]
  /** The epics the tasks are in. None unless there are two or more to choose between. */
  readonly epics: readonly { readonly id: string; readonly title: string; readonly count: number }[]
  /** None unless the tasks come from more than one source. */
  readonly sources: readonly { readonly name: string; readonly count: number }[]
  /** None unless a task carries a label. */
  readonly labels: readonly { readonly label: string; readonly count: number }[]
}

function tally(keys: readonly (readonly string[])[]): Map<string, number> {
  const counts = new Map<string, number>()
  for (const each of keys) for (const key of new Set(each)) counts.set(key, (counts.get(key) ?? 0) + 1)
  return counts
}

/** The groups of the tasks the view holds before any choice, so a count never shrinks as the bar is used. */
export function groupsOf(tasks: readonly Task[], collections: readonly Collection[]): Groups {
  // A key listed at two places is one task.
  const distinct = [...new Map(tasks.map((task) => [task.key, task])).values()]
  const byCategory = tally(distinct.map((task) => [task.state.category]))
  const byEpic = tally(distinct.map((task) => task.collections))
  const bySource = tally(distinct.map((task) => [sourceOf(task.key)]))
  const byLabel = tally(distinct.map((task) => task.labels))
  const epics = collections
    .filter((each) => byEpic.has(each.id))
    .map((each) => ({ id: each.id, title: each.title, count: byEpic.get(each.id)! }))
  return {
    categories: CATEGORIES.map((each) => ({ id: each.id, word: each.word, count: byCategory.get(each.id) ?? 0 })),
    epics: epics.length >= 2 ? epics : [],
    sources: bySource.size >= 2 ? [...bySource].map(([name, count]) => ({ name, count })) : [],
    labels: [...byLabel].sort(([a], [b]) => a.localeCompare(b)).map(([label, count]) => ({ label, count })),
  }
}

const titleOf = (id: string, collections: readonly Collection[]) =>
  collections.find((each) => each.id === id)?.title ?? id

/** What the Epic box says it holds: Any, the one epic by its title, or how many. */
export function epicWords(filters: Filters, collections: readonly Collection[]): string {
  if (filters.epics.length === 0) return 'Any'
  if (filters.epics.length === 1) return titleOf(filters.epics[0]!, collections)
  return countOf(filters.epics.length, 'epic')
}

/** A count of tasks: `1 task`, `1,204 tasks`. */
export const taskCountWords = (n: number) => countOf(n, 'task')

/** What the bar says of a choice: `Showing 12 of 1,204 tasks`, the tasks shown of those in the view. */
export const showingWords = (shown: number, inView: number) =>
  `Showing ${countWords(shown)} of ${taskCountWords(inView)}`

/** What the status chip says: `Status: ready, in review`. */
export const statusWords = (filters: Filters) => `Status: ${filters.statuses.join(', ')}`

/** What the chip of named tasks says: `Only these 4 tasks`. */
export const idsWords = (filters: Filters) =>
  `Only these ${countOf(filters.ids.length, 'task')}`

/** One line for each group in force, for the folded bar. */
export function summaryOf(filters: Filters, collections: readonly Collection[]): string[] {
  const lines: string[] = []
  if (filters.epics.length > 0) lines.push(`Epic: ${epicWords(filters, collections)}`)
  if (filters.categories.length > 0) {
    const words = CATEGORIES.filter((each) => filters.categories.includes(each.id)).map((each) => each.word)
    lines.push(`Where it stands: ${words.join(', ')}`)
  }
  if (filters.statuses.length > 0) lines.push(statusWords(filters))
  if (filters.sources.length > 0) lines.push(`Comes from: ${filters.sources.join(', ')}`)
  if (filters.labels.length > 0) lines.push(`Labels: ${filters.labels.join(', ')}`)
  if (filters.ids.length > 0) lines.push(idsWords(filters))
  if (filters.text.trim() !== '') lines.push(`Search: "${filters.text.trim()}"`)
  return lines
}

/** A view to write, or the words of why none can be. */
export type Save = { readonly view: ViewInput } | { readonly why: string }

/** What the save box does with the name typed: save a new view, replace one of the person's own, or refuse. */
export type SaveBox =
  | { readonly kind: 'free' }
  | { readonly kind: 'replace'; readonly name: string }
  | { readonly kind: 'refused'; readonly why: string }

/**
 * What saving under `typed` does. A name that a view of the person's own has, exactly, is a replace. A name that
 * differs from one only in case is refused, as the daemon refuses it: the two would be one file. Any other name is
 * free here: a built-in's, a pack's and the rest are for the daemon to refuse or take.
 */
export function saveBoxOf(views: readonly ViewEntry[], typed: string): SaveBox {
  const name = typed.trim()
  const own = views.filter((each) => each.source.type === 'personal').map((each) => each.view.name)
  if (own.includes(name)) return { kind: 'replace', name }
  const near = own.find((each) => each.toLowerCase() === name.toLowerCase())
  if (near === undefined) return { kind: 'free' }
  return {
    kind: 'refused',
    why:
      `"${name}" differs from your view "${near}" only in case, so the two would be one file. ` +
      `Type "${near}" to replace it, or use another name.`,
  }
}

/** Whether a view has a key that picks tasks. A view with none of them has no members. */
const picks = (view: ViewEntry['view']) =>
  (view.where ?? '').trim() !== '' || (view.include?.length ?? 0) > 0 || view.closure != null || view.over != null

/**
 * The expression a base's own `filter` and the choices make together: the base's goes first, in brackets. With no
 * choice, the base's own as it is; with neither, null.
 */
const filterOf = (filters: Filters, own: string | null | undefined): string | null => {
  const chosen = celOf(filters)
  const base = own === undefined || own === null || own.trim() === '' ? null : own
  if (chosen === null) return base
  return base === null ? chosen : [`(${base})`, chosen].join(AND)
}

/**
 * The view that lists what the board shows (Stage 6d, note 98). Over the whole board the choices are the `where`.
 * Over a view the rules are copied in, so a later change to that view leaves the saved one as it was, and the choices
 * are its `filter`, which cuts what the rules pick. A built-in view has no rules to copy: the saved view is `over` its
 * name. `name`, `queue` and `description` are the base's own and are not copied.
 */
export function saveOf(
  base: ViewEntry | undefined,
  filters: Filters,
  name: string,
  columns?: ColumnsChoice | null,
): Save {
  const title = name.trim()
  if (title === '') return { why: 'Give the view a name.' }
  if (!canSaveOf(base, filters, columns)) return { why: 'Choose something to filter by first.' }
  const view = base?.view
  if (base === undefined || view === undefined) {
    // With no filter, the pick is all there is: every task, grouped as picked.
    const where = celOf(filters) ?? 'true'
    return { view: { name: title, where, ...(isMode(columns) ? { layout: { groupBy: columns } } : {}) } }
  }
  const saved: { -readonly [K in keyof ViewInput]: ViewInput[K] } = { name: title }
  if (base.source.type === 'builtin') saved.over = view.name
  else {
    // A base with no key that picks tasks lists nothing; the copy says `true`, so that it shows what the dialog says.
    if ((view.where ?? '').trim() !== '') saved.where = view.where!.trim()
    else if (!picks(view)) saved.where = 'true'
    if (view.over != null) saved.over = view.over
    if ((view.include?.length ?? 0) > 0) saved.include = view.include
    if ((view.exclude?.length ?? 0) > 0) saved.exclude = view.exclude
    if (view.closure != null) saved.closure = view.closure
    if (view.layout != null) saved.layout = view.layout
    if (view.workflow != null) saved.workflow = view.workflow
    if (view.profile != null) saved.profile = view.profile
  }
  const filter = filterOf(filters, base.source.type === 'builtin' ? null : view.filter)
  if (filter !== null) saved.filter = filter
  if (columns === 'auto') {
    // Auto is what a view with no `groupBy` draws, so the copy keeps the rest of its layout and drops the grouping.
    const { groupBy: _dropped, ...rest } = saved.layout ?? {}
    if (Object.keys(rest).length > 0) saved.layout = rest
    else delete saved.layout
  } else if (isMode(columns)) saved.layout = { ...saved.layout, groupBy: columns }
  return { view: saved }
}

const isMode = (columns: ColumnsChoice | null | undefined): columns is GroupBy =>
  columns !== undefined && columns !== null && columns !== 'auto'

/**
 * The `layout.groupBy` the saved view will have, for the dialog to say: the mode picked, nothing for Auto, and with no
 * pick the one the base view already has. A built-in view has none to keep.
 */
export function keptColumnsOf(base: ViewEntry | undefined, columns?: ColumnsChoice | null): string | null {
  if (isMode(columns)) return columns
  if (columns === 'auto' || base === undefined || base.source.type === 'builtin') return null
  return base.view.layout?.groupBy ?? null
}

/**
 * Whether Save as a view has something to save (ts-0314-ez): a choice in the filter bar, or a Columns pick that differs
 * from the `layout.groupBy` the open view has of its own. A mode differs from the view's own mode and from Auto; Auto
 * differs from a view that names a mode. No pick, or the view's own, is no change.
 */
export function canSaveOf(base: ViewEntry | undefined, filters: Filters, columns?: ColumnsChoice | null): boolean {
  if (isFiltering(filters)) return true
  if (columns === undefined || columns === null) return false
  const own = base?.view.layout?.groupBy ?? null
  return (columns === 'auto' ? null : columns) !== own
}

/** What the Save dialog says of the view it starts from: whose it is, and the text of the keys it will write. */
export interface SaveFrom {
  /** The base view's name as shown (`shownName`): words only, never written to a file. */
  readonly name: string
  /** "the plan pack's view", "your view", "this board's view" or "Collide's own view". */
  readonly whose: string
  readonly builtin: boolean
  /** The rules copied in, as the file writes them. */
  readonly rules: string
  /** The `filter` line, as the file writes it, or null when there is none to write (a pick with no filter). */
  readonly filter: string | null
}

/** A YAML string in single quotes, where a quote is doubled. */
const yamlQuoted = (text: string) => `'${text.replace(/'/g, "''")}'`

function whoseOf(base: ViewEntry): string {
  switch (base.source.type) {
    case 'builtin':
      return "Collide's own view"
    case 'pack':
      return `the ${base.source.pack.split('/').pop()} pack's view`
    case 'personal':
      return 'your view'
    default:
      return "this board's view"
  }
}

/** The dialog's account of the saved view, or null over the whole board, where the choices are all there is. */
export function saveFromOf(base: ViewEntry | undefined, filters: Filters): SaveFrom | null {
  if (base === undefined) return null
  const view = base.view
  const builtin = base.source.type === 'builtin'
  const lines: string[] = []
  if (builtin) lines.push(`over: ${view.name}`)
  else {
    if ((view.where ?? '').trim() !== '') lines.push(`where: ${yamlQuoted(view.where!.trim())}`)
    else if (!picks(view)) lines.push('where: true')
    if (view.over != null) lines.push(`over: ${view.over}`)
    if ((view.include?.length ?? 0) > 0) lines.push(`include: [${view.include!.join(', ')}]`)
    if ((view.exclude?.length ?? 0) > 0) lines.push(`exclude: [${view.exclude!.join(', ')}]`)
    if (view.closure != null) lines.push(`closure: { goal: ${view.closure.goal}, follow: ${view.closure.follow} }`)
  }
  const filter = filterOf(filters, builtin ? null : view.filter)
  return {
    name: shownName(view.name),
    whose: whoseOf(base),
    builtin,
    rules: lines.join('\n'),
    filter: filter === null ? null : `filter: ${yamlQuoted(filter)}`,
  }
}

/**
 * The name the Save box starts with (note 98): the words searched for, else the base view's own name and "filtered",
 * else "My view" over the whole board. A pack's view is named by its title, as a saved name has no `/`. A pick of the
 * columns with no filter is "columns", not "filtered".
 */
export function defaultNameOf(from: SaveFrom | null, filters: Filters): string {
  const text = filters.text.trim()
  if (text !== '') return `Search: ${text}`
  if (from === null) return 'My view'
  return `${from.name}, ${isFiltering(filters) ? 'filtered' : 'columns'}`
}
