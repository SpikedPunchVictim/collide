// The Tasks page's columns and cards, as plain functions over what `task.list` gave (ts-0181-ft; 0.10, statuses as
// data; 0.11, the Tasks page; notes 3 to 7 of the board mock). Nothing here reads the owner or the page, so each rule
// is tested alone.
import { epicsOf } from '../epics/model.ts'
import { countOf, countWords } from '../lib/format.ts'
import { foldedIntoOf, notCarriedOf, openCarriesOf, reopenedOf, supersededByOf, waitOf, WAIT_WORDS } from './flow.ts'
import type { ColumnsChoice } from '../ui/state.ts'
import { untrustWhy } from './trust.ts'
import type {
  Category,
  Collision,
  Divergence,
  DivergentCopy,
  TasksData,
  SourceDecl,
  StaleSource,
  Task,
  ViewReport,
} from './types.ts'

/**
 * What a column is made from: the declared statuses of a source, the six categories, or the epics, labels or sources
 * of the tasks the view holds (ts-0303-hd).
 */
export type GroupMode = 'status' | 'category' | 'epic' | 'label' | 'source'

/** Every mode, in the order a view is offered them. */
export const GROUP_MODES: readonly GroupMode[] = ['status', 'category', 'epic', 'label', 'source']

/** What the Columns menu calls each mode and says under it (note 102). The one place these words are written. */
export const GROUP_WORDS: Record<GroupMode, { readonly word: string; readonly sub: string }> = {
  status: { word: 'Status', sub: "the source's own states" },
  category: { word: 'Stage of work', sub: 'Backlog to Done' },
  epic: { word: 'Epic', sub: 'one column for each epic' },
  label: { word: 'Label', sub: 'one column for each label' },
  source: { word: 'Source', sub: 'one column for each place tasks come from' },
}

export interface Column {
  /** The status name or the category, which a card's own is compared with. */
  readonly key: string
  readonly label: string
  /** The stage a status or category column counts as. An epic, label or source column has none. */
  readonly category?: Category
  /** The line under the label: what the category means, what the status counts as, or what the group holds. */
  readonly sub: string
  /** The status is one its source declared but board.yaml does not map: its tasks count as backlog (ts-0300-rw). */
  readonly unmapped?: boolean
}

export interface Chip {
  readonly id:
    | 'status'
    | 'also'
    | 'also-under'
    | 'wait'
    | 'carries'
    | 'not-carried'
    | 'reopened'
    | 'folded'
    | 'superseded'
    | 'waits'
    | 'unblocks'
    | 'divergence'
    | 'collision'
    | 'untrusted'
  readonly text: string
  /** The category a status chip is coloured by. */
  readonly category?: Category
  /** What the chip says in full, for its title, when its text is clipped or leaves out what a person would ask. */
  readonly title?: string
  /** A wait chip: the words before what clears it. What clears it is `clip`, and is what the card's width cuts. */
  readonly lead?: string
  readonly clip?: string
  /** A wait chip: the person is the one it waits on, so it is drawn as a thing that needs them (note 89). */
  readonly person?: boolean
}

export interface Card {
  /** One for each place a key is at, since a collided key is listed at each of its paths. */
  readonly id: string
  readonly key: string
  readonly title: string
  readonly shortId: string
  readonly stage: string | null
  readonly category: Category
  readonly chips: readonly Chip[]
  /** A second label draws the card again: this is that copy, not the one at the task's home. */
  readonly copy: boolean
  /** Where the card is drawn: the id, and the column too, since a copy shares the id of its home. */
  readonly slot: string
}

export interface Lane {
  readonly column: Column
  readonly cards: readonly Card[]
}

/** The six categories of 0.10, in their order, with the words the mock gives them (`CATS`). */
export const CATEGORIES: readonly { readonly id: Category; readonly word: string; readonly sub: string }[] = [
  { id: 'backlog', word: 'Backlog', sub: 'not ready to start' },
  { id: 'ready', word: 'Ready', sub: 'can start' },
  { id: 'active', word: 'Active', sub: 'being worked on' },
  { id: 'review', word: 'In review', sub: 'waiting on a review' },
  { id: 'done', word: 'Done', sub: 'finished' },
  { id: 'dropped', word: 'Dropped', sub: 'not doing it' },
]

export const categoryOf = (id: Category) => CATEGORIES.find((each) => each.id === id)!

export const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

/** A status name as a header shows it: `in_review` is "In review". A hyphen stays, as in "On-hold". */
export const wordsOf = (name: string) => capital(name.replaceAll('_', ' '))

/**
 * A view's name as the menu titles it: a pack's view is `collide/plan/waiting-on-me`, shown as "Waiting on me". Only
 * the last part of the name is used, and a hyphen or an underscore is a space.
 */
export const viewTitle = (name: string) => capital(name.slice(name.lastIndexOf('/') + 1).replace(/[-_]/g, ' '))

/** How a view's name is shown: a pack's view (its name has a `/`) by its title (`viewTitle`), any other as named. */
export const shownName = (name: string) => (name.includes('/') ? viewTitle(name) : name)

/** The source of a key: `plan:ts-0001-aa` is `plan`. */
export const sourceOf = (key: string) => (key.includes(':') ? key.slice(0, key.indexOf(':')) : '')

/**
 * The github source could not sign in and says so quietly: the board's folder has only its `origin` on GitHub, so
 * nothing asked for it. The empty board names it; no Queue item does (the host raises none).
 */
export const githubSignedOutQuietly = (stale: readonly StaleSource[]) =>
  stale.some((each) => each.source === 'github' && each.quiet === true && each.cause === 'auth')

/** The part of a key after its source: `plan:ts-0001-aa` is `ts-0001-aa`. */
export const tailOf = (key: string) => (key.includes(':') ? key.slice(key.indexOf(':') + 1) : key)

const isOpen = (task: Task) => task.state.category !== 'done' && task.state.category !== 'dropped'

/**
 * How the shown tasks are grouped: by what a view's `layout.groupBy` or the agent asks for, when the view's tasks can
 * fill two or more columns of it (`offeredModes`); else by status when the shown tasks come from one source, and by
 * category otherwise (0.10, revision 23). A mode that cannot be offered is drawn as Auto, with no error.
 */
export function groupMode(data: TasksData, groupBy?: string | null): GroupMode {
  if (groupBy === 'status' || groupBy === 'category') return groupBy
  if (groupBy === 'epic' || groupBy === 'label' || groupBy === 'source') {
    if (builtColumnsOf(data, groupBy).length > 1) return groupBy
  }
  return autoMode(data)
}

/** What Auto draws: the source's own states when the shown tasks come from one source, else stage of work. */
export function autoMode(data: TasksData): 'status' | 'category' {
  return new Set(data.tasks.map((task) => sourceOf(task.key))).size <= 1 ? 'status' : 'category'
}

/**
 * What the Columns menu shows as chosen: the mode asked for when the view's tasks can fill it, else Auto. A mode that
 * cannot be offered, a word that is no mode, and nothing at all are Auto (note 102).
 */
export function chosenColumns(data: TasksData, groupBy?: string | null): ColumnsChoice {
  return (offeredModes(data) as readonly string[]).includes(groupBy ?? '') ? (groupBy as GroupMode) : 'auto'
}

/** The modes the view's tasks (before the filter bar) can fill with two or more columns. Status and category always. */
export function offeredModes(data: TasksData): readonly GroupMode[] {
  return GROUP_MODES.filter((mode) => mode === 'status' || mode === 'category' || builtColumnsOf(data, mode).length > 1)
}

/** The epic a task is drawn under: the first of its collections that the strip lists, and nothing when it has none. */
const epicOf = (task: Task, epics: ReadonlySet<string>) => task.collections.find((id) => epics.has(id)) ?? ''

const labelsOf = (task: Task) => [...new Set(task.labels)]

/** The column keys a task is drawn in, for a mode that groups by what the task names. A label gives one for each. */
function keysOf(task: Task, mode: 'epic' | 'label' | 'source', epics: ReadonlySet<string>): string[] {
  if (mode === 'epic') return [`epic:${epicOf(task, epics)}`]
  if (mode === 'source') return [`source:${sourceOf(task.key)}`]
  const labels = labelsOf(task)
  return labels.length > 0 ? labels.map((label) => `label:${label}`) : ['label:']
}

/**
 * The columns of an epic, label or source mode, from the tasks the view holds before the filter bar, so a filter
 * empties a column and never takes it away. Epics come in the order of the epics strip, labels sorted, sources as the
 * board declares them; then the tasks that are in none, as one more column.
 */
export function builtColumnsOf(data: TasksData, mode: 'epic' | 'label' | 'source'): Column[] {
  const epicCards = epicsOf(data)
  const epics = new Set(epicCards.map((card) => card.id))
  const held = new Map<string, Task[]>()
  for (const task of data.inView) {
    for (const key of keysOf(task, mode, epics)) held.set(key, [...(held.get(key) ?? []), task])
  }
  const open = (key: string) => (held.get(key) ?? []).filter(isOpen).length
  const columns: Column[] = []
  const none = { epic: 'No epic', label: 'No label', source: '' }[mode]
  if (mode === 'epic') {
    for (const card of epicCards) {
      const tasks = held.get(`epic:${card.id}`) ?? []
      const done = tasks.filter((task) => !isOpen(task)).length
      const sub = `${countWords(done)} of ${countWords(tasks.length)} done`
      columns.push({ key: `epic:${card.id}`, label: card.title, sub })
    }
  } else if (mode === 'label') {
    const names = [...held.keys()].filter((key) => key !== 'label:').sort((a, b) => a.localeCompare(b))
    for (const key of names) {
      columns.push({ key, label: key.slice('label:'.length), sub: `${countWords(open(key))} open` })
    }
  } else {
    const used = data.inView.map((task) => sourceOf(task.key))
    const names = [...new Set([...data.sources.map((source) => source.name), ...used])]
    for (const name of names.filter((each) => held.has(`source:${each}`))) {
      columns.push({ key: `source:${name}`, label: name, sub: `${countWords(open(`source:${name}`))} open` })
    }
  }
  if (mode === 'epic' && held.has('epic:')) columns.push({ key: 'epic:', label: none, sub: 'in no epic' })
  if (mode === 'label' && held.has('label:')) columns.push({ key: 'label:', label: none, sub: 'carry no label' })
  return columns
}

/**
 * The columns of status and category mode. By category they are the six, whatever is shown. By status they are the
 * declared statuses of the sources shown, in the order declared, then any status a task has that its source did not
 * declare. With nothing shown they are the first source's.
 */
export function columnsOf(
  mode: 'status' | 'category',
  tasks: readonly Task[],
  sources: readonly SourceDecl[],
): Column[] {
  if (mode === 'category') {
    return CATEGORIES.map((each) => ({ key: each.id, label: each.word, category: each.id, sub: each.sub }))
  }
  const shown = new Set(tasks.map((task) => sourceOf(task.key)))
  const declared = sources.filter((source) => shown.has(source.name))
  const used = declared.length > 0 ? declared : sources.slice(0, 1)
  const columns: Column[] = []
  for (const status of used.flatMap((source) => source.statuses)) {
    if (columns.some((column) => column.key === status.name)) continue
    const meaning = categoryOf(status.category)
    const counts = `counts as ${meaning.word.toLowerCase()}`
    const own = status.name === status.category ? meaning.sub : counts
    columns.push({
      key: status.name,
      label: wordsOf(status.name),
      category: status.category,
      sub: status.unmapped === true ? `not in board.yaml, ${counts}` : own,
      ...(status.unmapped === true ? { unmapped: true } : {}),
    })
  }
  if (used.length === 0) return columns
  for (const task of tasks) {
    const { status, category } = task.state
    if (columns.some((column) => column.key === status)) continue
    columns.push({
      key: status,
      label: wordsOf(status),
      category,
      sub: `counts as ${categoryOf(category).word.toLowerCase()}`,
    })
  }
  return columns
}

/**
 * A task's short id: what its source's `short_id_pattern` finds in the part of the key after the source, and that part
 * whole when the pattern finds nothing or is not a pattern. `plan:ts-0181-ft` is `0181-ft`; `eight:12` is `12`.
 */
export function shortIdOf(task: Task, sources: readonly SourceDecl[]): string {
  return shortIdOfKey(task.key, sources)
}

/** The short id of a key, which is all a link to a task gives of it. */
export function shortIdOfKey(key: string, sources: readonly SourceDecl[]): string {
  const tail = tailOf(key)
  const pattern = sources.find((source) => source.name === sourceOf(key))?.short_id_pattern
  if (pattern === undefined || pattern === '') return tail
  try {
    return new RegExp(pattern.replace(/^\^/, '').replace(/\$$/, '')).exec(tail)?.[0] ?? tail
  } catch {
    return tail
  }
}

/** A task's stage: the epic it is part of, as its source names it, and nothing when it is part of none. */
export function stageOf(task: Task): string | null {
  return task.links.find((link) => link.type === 'part-of')?.to ?? null
}

/** Where a copy is: the run whose workspace it is, else the name of its checkout. */
function whereOf(copy: DivergentCopy): string {
  if (copy.run !== undefined && copy.run !== null) return `Run ${copy.run}`
  return copy.checkout.split(/[\\/]/).filter((part) => part !== '').pop() ?? copy.checkout
}

/** The state of a copy and where it is: "Review in Run r-121" (note 6). */
export function copyWords(copy: DivergentCopy): string {
  return `${capital(copy.status)} in ${whereOf(copy)}`
}

/** The chip of a key whose copies differ: the one copy named, or how many differ. */
export function divergenceWords(entry: Divergence): string {
  const [only] = entry.copies
  if (entry.copies.length === 1 && only !== undefined) return copyWords(only)
  return `Differs in ${countOf(entry.copies.length, 'copy', 'copies')}`
}

/** The chip of an id that two tasks share (note 7). */
export function collisionWords(collision: Collision): string {
  return `Same id in ${countOf(collision.locations.length, 'copy', 'copies')}`
}

/** The tasks of the board by key, and by `source:alias`, which is how a link names a task by another of its names. */
export function indexOf(corpus: readonly Task[]): Map<string, Task> {
  const index = new Map<string, Task>()
  for (const task of corpus) {
    if (!index.has(task.key)) index.set(task.key, task)
  }
  for (const task of corpus) {
    for (const alias of task.aliases) {
      const key = `${sourceOf(task.key)}:${alias}`
      if (!index.has(key)) index.set(key, task)
    }
  }
  return index
}

/**
 * How many tasks this one waits on that are still open. A link counts when it says it blocks, or says nothing and is a
 * `blocked-by` of a source that has blocking links: the wire has the link types' own flags only on `task.get`.
 */
export function openBlockers(task: Task, sources: readonly SourceDecl[], index: Map<string, Task>): number {
  const source = sources.find((each) => each.name === sourceOf(task.key))
  const blocking = (type: string, flag: boolean | null | undefined) =>
    flag ?? (type === 'blocked-by' && (source?.blocking_links ?? true))
  const waiting = new Set<string>()
  for (const link of task.links) {
    if (!blocking(link.type, link.blocking)) continue
    const target = index.get(link.to.includes(':') ? link.to : `${sourceOf(task.key)}:${link.to}`)
    if (target !== undefined && isOpen(target)) waiting.add(target.key)
  }
  return waiting.size
}

/** How many open tasks must wait on a task for its card to say so (note 41). */
export const UNBLOCKS_MIN = 3

/**
 * How many open tasks wait on this one, directly or through others: core's count (`unblocks` on the listed task), shown
 * from `UNBLOCKS_MIN` up, for a task that is open, in a source that has blocking links.
 */
function unblocksOf(task: Task, sources: readonly SourceDecl[]): number {
  const source = sources.find((each) => each.name === sourceOf(task.key))
  if (!isOpen(task) || !(source?.blocking_links ?? true)) return 0
  const count = task.unblocks ?? 0
  return count >= UNBLOCKS_MIN ? count : 0
}

/** The id of a task's card: one for each place a key is at, since a collided key is listed at each of its paths. */
export const cardIdOf = (task: Task) => `${task.key}|${task.path ?? ''}`

/**
 * The chips of the task flow, in the order the card draws them: the wait, what a done task carries and leaves out,
 * a reopening, a fold and a supersede. A link names a task by a key or by the id its own source gives it, so an id
 * with no source is of the source the task is in.
 */
function flowChips(task: Task, sources: readonly SourceDecl[]): Chip[] {
  const chips: Chip[] = []
  const short = (to: string) => shortIdOfKey(to.includes(':') ? to : `${sourceOf(task.key)}:${to}`, sources)
  const wait = waitOf(task)
  if (wait !== null) {
    const lead = `${WAIT_WORDS[wait.waiting]}:`
    const text = `${lead} ${wait.clears}`
    chips.push({ id: 'wait', text, title: text, lead, clip: wait.clears, person: wait.waiting === 'person' })
  }
  const carries = openCarriesOf(task)
  if (carries > 0) {
    const title = 'Work this task carries is still open. It does not hold the task open.'
    chips.push({ id: 'carries', text: `Carries ${carries} open`, title })
  }
  const left = notCarriedOf(task)
  if (left > 0) {
    const title = `Its Not done heading lists ${countWords(left)}, and no task carries them`
    chips.push({ id: 'not-carried', text: `${countWords(left)} not done, not carried`, title })
  }
  const reopened = reopenedOf(task)
  if (reopened !== null) {
    chips.push({ id: 'reopened', text: 'Reopened', title: `Reopened: ${reopened.reason ?? 'no reason given'}` })
  }
  const folded = foldedIntoOf(task)
  if (folded !== null) chips.push({ id: 'folded', text: `Folded into ${short(folded)}` })
  const superseded = supersededByOf(task)
  if (superseded !== null) chips.push({ id: 'superseded', text: `Superseded by ${short(superseded)}` })
  return chips
}

/** The card of a task: its title, short id and stage, and the chips that say what a reader should know of it. */
export function cardOf(task: Task, data: TasksData, mode: GroupMode, index = indexOf(everyTaskOf(data))): Card {
  const chips: Chip[] = []
  const { status, category } = task.state
  if (mode !== 'status') chips.push({ id: 'status', text: status, category })
  chips.push(...flowChips(task, data.sources))
  const waits = openBlockers(task, data.sources, index)
  if (waits > 0) chips.push({ id: 'waits', text: `Waits on ${waits}` })
  const unblocks = unblocksOf(task, data.sources)
  if (unblocks > 0) chips.push({ id: 'unblocks', text: `Unblocks ${unblocks}` })
  const collided = data.collisions.find(
    (each) =>
      tailOf(task.key) === each.shortId &&
      (task.path == null || each.locations.some((place) => place.path === task.path)),
  )
  const differs = data.divergence.find((each) => each.key === task.key && each.copies.length > 0)
  // A collided id is never shown as a difference (note 7).
  if (differs !== undefined && collided === undefined) {
    chips.push({ id: 'divergence', text: divergenceWords(differs) })
  }
  if (collided !== undefined) chips.push({ id: 'collision', text: collisionWords(collided) })
  const untrusted = untrustWhy(task)
  if (untrusted !== null) chips.push({ id: 'untrusted', text: 'Untrusted', title: untrusted })
  return {
    id: cardIdOf(task),
    key: task.key,
    title: task.title,
    shortId: shortIdOf(task, data.sources),
    stage: stageOf(task),
    category,
    chips,
    copy: false,
    slot: cardIdOf(task),
  }
}

/** Every task of the board, which a card's blockers are looked up in: the shown ones when it was not read. */
const everyTaskOf = (data: TasksData) => (data.corpus.length > 0 ? data.corpus : data.tasks)

/** How the cards of a column are ordered: a key of 0.11's Tasks sorts, and a direction. */
export interface CardSort {
  readonly by: string
  readonly dir: 'asc' | 'desc'
}

/** What each Tasks sort key compares: the id, the title, the first epic, the labels and the status. */
const SORT_VALUES: Readonly<Record<string, (task: Task) => string>> = {
  id: (task) => tailOf(task.key),
  title: (task) => task.title,
  epic: (task) => task.collections[0] ?? '',
  labels: (task) => task.labels.join(', '),
  status: (task) => task.state.status,
}

/**
 * The tasks in the order a sort says, numbers inside text in their order (`ts-9` before `ts-10`). Tasks that compare
 * equal keep the order they were listed in. A key the Tasks page does not sort on leaves the order alone.
 */
export function sortedTasks(tasks: readonly Task[], sort: CardSort | null | undefined): readonly Task[] {
  const value = sort === null || sort === undefined ? undefined : SORT_VALUES[sort.by]
  if (sort === null || sort === undefined || value === undefined) return tasks
  const sign = sort.dir === 'desc' ? -1 : 1
  return [...tasks].sort((a, b) => sign * value(a).localeCompare(value(b), undefined, { numeric: true }))
}

/** The columns with their cards: each task in its status, category, epic or source column, or in each label's. */
export function lanesOf(
  data: TasksData,
  groupBy?: string | null,
  sort?: CardSort | null,
): { mode: GroupMode; lanes: Lane[]; extra: number } {
  const mode = groupMode(data, groupBy)
  const index = indexOf(everyTaskOf(data))
  const tasks = sortedTasks(data.tasks, sort)
  if (mode === 'status' || mode === 'category') {
    const cards = tasks.map((task): [string, Card] => [
      mode === 'category' ? task.state.category : task.state.status,
      cardOf(task, data, mode, index),
    ])
    const lanes = columnsOf(mode, data.tasks, data.sources).map((column) => ({
      column,
      cards: cards.filter(([key]) => key === column.key).map(([, card]) => card),
    }))
    return { mode, lanes, extra: 0 }
  }
  const epics = new Set(epicsOf(data).map((card) => card.id))
  const columns = builtColumnsOf(data, mode)
  const placed = new Map<string, Card[]>(columns.map((column) => [column.key, []]))
  let extra = 0
  for (const task of tasks) {
    const card = cardOf(task, data, mode, index)
    const keys = keysOf(task, mode, epics).filter((key) => placed.has(key))
    const [home, ...others] = mode === 'label' ? labelsOf(task) : []
    keys.forEach((key, at) => {
      const copy = at > 0
      const also = !copy && others.length > 0 ? { id: 'also' as const, text: `Also: ${others.join(', ')}` } : null
      const under = copy ? { id: 'also-under' as const, text: `Also under ${home}` } : null
      const [status, ...rest] = card.chips
      const extras = [also, under].filter((chip) => chip !== null)
      placed.get(key)!.push({ ...card, copy, slot: `${card.id}@${key}`, chips: [status!, ...extras, ...rest] })
      if (copy) extra += 1
    })
  }
  return { mode, lanes: columns.map((column) => ({ column, cards: placed.get(column.key)! })), extra }
}

/**
 * What a view says of itself, as short lines: nothing for a clean one. The mock has no words for this, so they follow
 * what `collide tasks --view` prints on standard error, in a person's terms.
 */
export function reportLines(report: ViewReport | null): string[] {
  if (report === null) return []
  if (report.error !== undefined && report.error !== null) return [`This view has an error: ${report.error}`]
  const lines: string[] = []
  if (report.cycle.length > 0) {
    const so = report.name === 'ready' ? ', so none of them is ready' : ''
    lines.push(`Tasks that wait on each other${so}: ${report.cycle.join(', ')}`)
  }
  const unknown = report.unknown_blockers ?? []
  for (const each of unknown.slice(0, 3)) {
    lines.push(`${each.from} waits on ${each.to}, which is not a task, so it is not ready`)
  }
  if (unknown.length > 3) {
    lines.push(`${countWords(unknown.length - 3)} more tasks wait on something that is not a task`)
  }
  if (report.unmatched_include.length > 0) {
    lines.push(`No task matches what the view includes: ${report.unmatched_include.join(', ')}`)
  }
  if (report.goal_unmatched !== undefined && report.goal_unmatched !== null) {
    lines.push(`The goal of the view, ${report.goal_unmatched}, matches no task`)
  }
  for (const [reason, count] of Object.entries(report.errors)) {
    lines.push(`${countOf(count, 'task')} could not be checked: ${reason}`)
  }
  if (report.over_task_budget > 0) {
    const over = report.over_task_budget
    lines.push(`${countOf(over, 'task')} ran out of steps while the view checked ${over === 1 ? 'it' : 'them'}`)
  }
  if (report.pass_budget_exhausted) {
    const left = report.not_reached > 0 ? `: ${countWords(report.not_reached)} not reached` : ''
    lines.push(`The view stopped before it had checked every task${left}`)
  }
  return lines
}
