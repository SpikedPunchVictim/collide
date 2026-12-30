// What the drawer shows of a task, as plain functions over what `task.list` and `task.get` gave (ts-0184-hv; 0.11,
// Task drawer; notes 6, 7, 8 and 18 of the board mock). Nothing here reads the owner or the page, so each rule is
// tested alone.
import { movedOf, notCarriedOf, waitOf, WAIT_WORDS } from '../tasks/flow.ts'
import { CATEGORIES, capital, categoryOf, sourceOf, tailOf } from '../tasks/model.ts'
import type { Category, TasksData, SourceDecl, Task } from '../tasks/types.ts'
import { countOf, countWords, datesIn, dayWords } from '../lib/format.ts'
import { decisionsOf, isDecisionLink } from './decisions.ts'
import type { BoardNote, Got, GotLink } from './types.ts'

/** The parts of the drawer, in the order they are drawn. */
export type PartId =
  | 'description'
  | 'decisions'
  | 'questions'
  | 'waits'
  | 'unblocks'
  | 'carries'
  | 'carried-by'
  | 'folded-into'
  | 'absorbed'
  | 'supersedes'
  | 'superseded-by'
  | 'links'
  | 'part-of'
  | 'checklist'
  | 'claims'
  | 'coverage'
  | 'changes'
  | 'fields'
  | 'copies'
  | 'details'

export interface Part {
  readonly id: PartId
  /** The words on its bar. */
  readonly title: string
  /** A few quiet words beside the title, such as "2 of 3 open", or none. */
  readonly note?: string | null
}

export interface DrawerInput {
  /** The task as the board lists it: the listing has no body, and a collided key has no other. */
  readonly shown: Task
  readonly got: Got
  readonly data: TasksData
  readonly board: BoardNote | null
  /** The clock, in milliseconds, that the dates of the card are said against. */
  readonly now: number
}

/** The task as `task.get` gave it, or as the board lists it when the daemon names no task for an ambiguous key. */
const taskOf = ({ shown, got }: DrawerInput): Task => got.task ?? shown

const sourceDeclOf = (data: TasksData, task: Task): SourceDecl | undefined =>
  data.sources.find((each) => each.name === sourceOf(task.key))

/** What the source calls a task's state, in words: "being worked on" for the category `active`. */
export const categoryWords = (category: Category): string => categoryOf(category).sub

/** The line under the title: where a change is made. A source in the repo is a file, and any other is its own. */
export function readOnlyLine(task: Task, data: TasksData): string {
  const source = sourceDeclOf(data, task)
  if (source?.scope === 'ref') return 'Read only. Edit the file, or ask an agent; the board follows it.'
  return `Read only. Change it in ${source?.name ?? sourceOf(task.key)}.`
}

export interface BlockingLinks {
  /** The tasks this one waits on. */
  readonly waits: readonly GotLink[]
  /** The tasks that wait on this one. */
  readonly unblocks: readonly GotLink[]
}

/**
 * The links that block, or null for a source with none, which has no Waits on and no Unblocks. A link blocks when its
 * type says so; a source that declares no link types blocks by `blocked-by`, as the Tasks page's cards read it.
 */
export function blockingLinks(got: Got, source: SourceDecl | undefined): BlockingLinks | null {
  const types = got.link_types ?? []
  const declared = types.some((each) => each.blocking)
  if (!declared && source?.blocking_links !== true) return null
  const blocks = (link: GotLink) => {
    const type = types.find((each) => each.name === link.type)
    return type === undefined ? link.type === 'blocked-by' : type.blocking
  }
  const blocking = got.links.filter(blocks)
  return {
    waits: blocking.filter((link) => link.dir === 'out'),
    unblocks: blocking.filter((link) => link.dir === 'in'),
  }
}

/** What a link names: the other task's title, or the end of its key when the board has no such task. */
export const linkWords = (link: GotLink): string => link.title ?? tailOf(link.key)

export interface PartOf {
  /** The epic, from the task's `part-of` link, as the epic's own title or key. */
  readonly epic: string | null
  readonly collections: readonly string[]
  /** The names of the views that hold the task. */
  readonly views: readonly string[]
}

export function partOf(input: DrawerInput): PartOf {
  const link = input.got.links.find((each) => each.type === 'part-of' && each.dir === 'out')
  return {
    epic: link === undefined ? null : linkWords(link),
    collections: taskOf(input).collections,
    views: input.got.views ?? [],
  }
}

export interface FieldRow {
  readonly id: string
  readonly label: string
  /** The value in words, or null for a field with none (a missing value or an empty one). */
  readonly value: string | null
}

/** A field's label: the one its source declares, else its id in words (`story_points` is "Story points"). */
const labelOf = (id: string, declared?: string | null) =>
  declared !== undefined && declared !== null && declared !== '' ? declared : capital(id.replace(/[_-]/g, ' '))

/** A value as the source gave it: text as it is, anything else as JSON. */
function valueWords(value: unknown): string | null {
  if (value === undefined || value === null || value === '') return null
  return typeof value === 'string' ? value : JSON.stringify(value)
}

export function fieldRows(task: Task, source: SourceDecl): FieldRow[] {
  return source.fields.map((tasksPage) => ({
    id: tasksPage.id,
    label: labelOf(tasksPage.id, tasksPage.label),
    value: valueWords(task.fields[tasksPage.id]),
  }))
}

export type CopyNote = 'shown' | 'differs' | 'same'

export interface CopyRow {
  readonly id: string
  /** Where the copy is: the run whose workspace it is, else its checkout's own name. */
  readonly label: string
  readonly where: string
  readonly status: string
  readonly category: Category
  /** How the copy compares with the one the board shows. Never set for a collided id, which is another task. */
  readonly note: CopyNote | null
  /** For a copy of a collided id that is another task: its title and path. */
  readonly other: { readonly title: string | null; readonly path: string } | null
}

/** The daemon names no task for a collided key: it lists the copies, which are different tasks. */
export const isCollided = (got: Got): boolean => got.task === undefined || got.task === null

const baseName = (path: string) => path.split(/[\\/]/).filter((part) => part !== '').pop() ?? path

/** One row for each copy of the project that has the task: the shown copy, then how each other compares with it. */
export function copyRows({ shown, got, data }: DrawerInput): CopyRow[] {
  const runs = new Map(
    (data.divergence.find((each) => each.key === shown.key)?.copies ?? []).map((copy) => [copy.checkout, copy.run]),
  )
  const collided = isCollided(got)
  const isShownCopy = (copy: Got['copies'][number]) =>
    copy.checkout === shown.checkout && (copy.path ?? '') === (shown.path ?? '')
  const at = got.copies.findIndex(isShownCopy)
  const first = Math.max(at, 0)
  const base = got.copies[first]
  return got.copies.map((copy, index): CopyRow => {
    const run = runs.get(copy.checkout)
    const isShown = index === first
    const other = collided && !isShown
    const same = base !== undefined && copy.state.status === base.state.status && copy.version === base.version
    return {
      id: `${copy.checkout}|${copy.path ?? ''}`,
      label: run === undefined || run === null ? baseName(copy.checkout) : `Run ${run}`,
      where: copy.checkout,
      status: copy.state.status,
      category: copy.state.category,
      note: collided ? (isShown ? 'shown' : null) : noteOf(isShown, same),
      other: other
        ? {
            title: data.tasks.find((each) => each.key === shown.key && each.path === copy.path)?.title ?? null,
            path: copy.path ?? '',
          }
        : null,
    }
  })
}

const noteOf = (isShown: boolean, same: boolean): CopyNote => (isShown ? 'shown' : same ? 'same' : 'differs')

export interface Detail {
  readonly name: string
  readonly value: string
  readonly mono?: boolean
}

export interface Details {
  readonly rows: readonly Detail[]
  /** The task as the source gave it, as JSON. */
  readonly raw: string
}

export function detailsOf(input: DrawerInput): Details {
  const task = taskOf(input)
  const source = sourceDeclOf(input.data, task)
  const rows: Detail[] = [
    { name: 'Source', value: `${source?.name ?? sourceOf(task.key)} · ${source?.pack ?? 'built in'}` },
  ]
  if (task.path !== undefined && task.path !== null) rows.push({ name: 'File', value: task.path, mono: true })
  rows.push({
    name: 'Copies',
    value:
      source?.scope === 'ref'
        ? 'one per checkout: it lives in the repo'
        : 'one for every checkout: it lives outside the repo',
  })
  const { board } = input
  if (board !== null) {
    rows.push({ name: 'Board', value: board.line === null ? board.name : `${board.name} · line ${board.line}` })
  }
  const raw = {
    key: task.key,
    status: task.state.status,
    category: task.state.category,
    title: task.title,
    owners: task.owners,
    labels: task.labels,
    links: task.links,
    fields: task.fields,
  }
  return { rows, raw: JSON.stringify(raw, null, 2) }
}

export interface LinkRow {
  readonly link: GotLink
  /** What the link is to this task: its type going out, the type's `inverse` coming in. */
  readonly label: string
}

/**
 * The links the Waits on and Unblocks parts do not show, both ways, outgoing first: a link of any other type, named by
 * its type going out and by the type's `inverse` coming in (`implemented by`, `included in`). An incoming link of a
 * type with no inverse is "<type> (incoming)", as `collide task` prints it. An outgoing `part-of` is left out, since
 * Part of names it, and so are the links the task flow's own parts show (`flowLinks`) and the questions Decisions
 * lists.
 */
export function linkRows(got: Got, source?: SourceDecl): LinkRow[] {
  const types = got.link_types ?? []
  const held = blockingLinks(got, source)
  const blocking = new Set([...(held?.waits ?? []), ...(held?.unblocks ?? [])])
  const rows = got.links
    .filter((link) => !blocking.has(link) && !(link.type === 'part-of' && link.dir === 'out') && !isFlowLink(link) &&
        !isDecisionLink(link))
    .map((link) => {
      const inverse = types.find((each) => each.name === link.type)?.inverse
      const incoming = inverse === undefined || inverse === null ? `${link.type} (incoming)` : inverse
      return { link, label: link.dir === 'out' ? link.type : incoming }
    })
  return [...rows.filter((row) => row.link.dir === 'out'), ...rows.filter((row) => row.link.dir === 'in')]
}

export interface ChecklistRow {
  readonly id: string
  readonly state: string
  readonly checked: boolean
  /** Who marked it and when, what it rests on, or why it is suggested or not applicable. */
  readonly note: string
}

/** The checklist of a task, item by item, as it is written. Nothing here marks an item. */
export function checklistRows(task: Task, now: number): ChecklistRow[] {
  return (task.checklist?.items ?? []).map((item) => {
    const date = item.date === undefined || item.date === null || item.date === '' ? null : dayWords(item.date, now)
    const who = [item.by, date].filter((each) => each !== null && each !== undefined && each !== '')
    const marked = who.length === 0 ? '' : `by ${who.join(', ')}`
    const evidence = item.evidence ?? ''
    const reason = item.reason ?? ''
    const note = [marked, evidence].filter((each) => each !== '').join(' · ')
    return { id: item.id, state: item.state, checked: item.state === 'done', note: note === '' ? reason : note }
  })
}

export interface ClaimRow {
  readonly id: string
  readonly words: string
}

/** A spike's claims: the label, whether the result hangs on it, and whether it can be checked. */
export function claimRows(task: Task): ClaimRow[] {
  return (task.claims ?? []).map((claim) => ({
    id: claim.id,
    words: [
      claim.label,
      claim.loadBearing ? 'load-bearing' : '',
      claim.verifiable === true ? 'verifiable' : claim.verifiable === false ? 'not verifiable' : '',
    ]
      .filter((each) => each !== '')
      .join(' · '),
  }))
}

/** What a proposal's features and included tasks leave uncovered, as lines; one line when both are covered. */
export function coverageLines(task: Task): string[] {
  const { coverage } = task
  if (coverage === undefined || coverage === null) return []
  const lines = [
    ...coverage.featuresWithoutTask.map((id) => `${id} has no task`),
    ...coverage.tasksWithoutFeature.map((id) => `${id} has no feature`),
  ]
  return lines.length === 0 ? ['Every feature has a task, and every included task has a feature'] : lines
}

export interface FlowPiece {
  readonly text: string
  /** The key of the task this text names: it opens that task. */
  readonly open?: string
  readonly em?: boolean
}

/** One callout above the parts: what a task's own flow fields say. */
export interface FlowCallout {
  readonly id: 'wait' | 'not-carried' | 'moved'
  readonly tone: 'info' | 'warning'
  /** The bold words that open it. */
  readonly head: string
  readonly body: readonly FlowPiece[]
  /** A quiet line under it, or null. */
  readonly note: string | null
}

/** The task flow's links, each as the part that shows it: the type and the end it is read from. */
const FLOW_LINKS: readonly { readonly id: PartId; readonly type: string; readonly dir: 'out' | 'in' }[] = [
  { id: 'carries', type: 'carries', dir: 'out' },
  { id: 'carried-by', type: 'carries', dir: 'in' },
  { id: 'folded-into', type: 'folded-into', dir: 'out' },
  { id: 'absorbed', type: 'folded-into', dir: 'in' },
  { id: 'supersedes', type: 'supersedes', dir: 'out' },
  { id: 'superseded-by', type: 'supersedes', dir: 'in' },
]

const isFlowLink = (link: GotLink): boolean =>
  FLOW_LINKS.some((each) => each.type === link.type && each.dir === link.dir)

/** A task that still has work in it: a link's category says so, as `task.get` gives it. */
const isOpenLink = (link: GotLink): boolean =>
  !link.missing && link.category !== 'done' && link.category !== 'dropped'

export interface FlowLinks extends Part {
  readonly links: readonly GotLink[]
}

/**
 * The parts for the links of the task flow (Carries, Carried by, Folded into, Absorbed, Supersedes, Superseded by),
 * each with the links it shows, and only those that have one. Its title is the type going out and the type's `inverse`
 * coming in, as `linkRows` names them. Carries says how many of the tasks it carries are still open.
 */
export function flowLinks(got: Got): FlowLinks[] {
  if (isCollided(got)) return []
  const types = got.link_types ?? []
  return FLOW_LINKS.flatMap((each) => {
    const links = got.links.filter((link) => link.type === each.type && link.dir === each.dir)
    if (links.length === 0) return []
    const inverse = types.find((type) => type.name === each.type)?.inverse
    const name = each.dir === 'out' ? each.type.replace(/-/g, ' ') : (inverse ?? `${each.type} (incoming)`)
    const open = links.filter(isOpenLink).length
    const note = each.id === 'carries' ? `${countWords(open)} of ${countWords(links.length)} open` : null
    return [{ id: each.id, title: capital(name), note, links }]
  })
}

/** The words of the plan pack's ids, found in a reason: an id of a task on the board opens that task. */
function piecesOf(reason: string, task: Task, data: TasksData): FlowPiece[] {
  const source = sourceDeclOf(data, task)
  const pattern = source?.id_pattern
  if (pattern === undefined || pattern === null || pattern === '') return [{ text: reason }]
  let ids: RegExp
  try {
    ids = new RegExp(`(?<![\\w/.#-])(${pattern.replace(/^\^/, '').replace(/\$$/, '')})(?![\\w-])`, 'g')
  } catch {
    return [{ text: reason }]
  }
  const pieces: FlowPiece[] = []
  let from = 0
  for (const found of reason.matchAll(ids)) {
    const key = `${sourceOf(task.key)}:${found[1]}`
    if (!data.tasks.some((each) => each.key === key)) continue
    if (found.index > from) pieces.push({ text: reason.slice(from, found.index) })
    pieces.push({ text: found[1]!, open: key })
    from = found.index + found[1]!.length
  }
  return from < reason.length ? [...pieces, { text: reason.slice(from) }] : pieces
}

const NOT_CARRIED_WORDS: readonly FlowPiece[] = [
  { text: 'The task stays done, and nothing is refused. To keep them, file each as a task that this one carries.' },
  { text: ' If they are left out on purpose, name the heading ' },
  { text: 'Not done, by design', em: true },
  { text: '.' },
]

/**
 * What the task's own flow fields say, above its parts, in this order: the wait of a task in review, work a done task
 * leaves out that no task carries, and the reason a task moved (notes 89 to 96). Each is drawn only when the fields say
 * it. The wait is a warning when it is on a person and info when it is on anyone else.
 */
export function flowOf(input: DrawerInput): FlowCallout[] {
  const task = taskOf(input)
  const out: FlowCallout[] = []
  const wait = waitOf(task)
  if (wait !== null) {
    const clears = 'It clears when the task leaves review.'
    out.push({
      id: 'wait',
      tone: wait.waiting === 'person' ? 'warning' : 'info',
      head: `${WAIT_WORDS[wait.waiting]}:`,
      body: [{ text: wait.clears }],
      note: wait.by === null ? clears : `Set by ${datesIn(wait.by, input.now)}. ${clears}`,
    })
  }
  const left = notCarriedOf(task)
  if (left > 0) {
    out.push({
      id: 'not-carried',
      tone: 'warning',
      head: `Done, with ${countOf(left, 'item')} under Not done that no task carries.`,
      body: NOT_CARRIED_WORDS,
      note: null,
    })
  }
  const moved = movedOf(task)
  const from = CATEGORIES.find((each) => each.id === moved?.from)
  if (moved !== null && from !== undefined) {
    const head =
      moved.from === 'done' && task.state.category !== 'done'
        ? 'Reopened from Done'
        : `${task.state.category === 'dropped' ? 'Dropped' : 'Moved'} from ${from.word}`
    const when = moved.at === null ? '' : `, ${dayWords(moved.at, input.now)}`
    const who = moved.by === null ? null : `By ${datesIn(moved.by, input.now)}${when}.`
    out.push({
      id: 'moved',
      tone: 'info',
      head: `${head}:`,
      body: piecesOf(moved.reason, task, input.data),
      note: who,
    })
  }
  return out
}

/** The parts that have something to say about the task, in order. Details for engineers is always there. */
export function partsOf(input: DrawerInput): Part[] {
  const { got, data } = input
  const task = taskOf(input)
  const source = sourceDeclOf(data, task)
  const parts: Part[] = []
  const body = got.task?.body
  if (body !== undefined && body !== null && body.trim() !== '') {
    parts.push({ id: 'description', title: 'Description' })
  }
  // The questions linked to the task. Their answers are not read here, only counted.
  const decisions = decisionsOf(got, data, null, input.now)
  if (decisions.rows.length > 0) {
    const note = decisions.open > 0 ? `${countWords(decisions.open)} open` : null
    parts.push({ id: 'decisions', title: 'Decisions', note })
  }
  // Questions runs asked about this task (0.8; ts-0391-ep). Permission prompts are never listed here.
  const runQuestions = (got.questions ?? []).filter((q) => q.kind === 'ask_human' || q.kind === 'human_phase' || q.kind === 'follow_up')
  if (runQuestions.length > 0) {
    const open = runQuestions.filter((q) => q.answer == null).length
    const note = open > 0 ? `${countWords(open)} open` : null
    parts.push({ id: 'questions', title: 'Questions and answers', note })
  }
  // A collided key has no links to read: the daemon names no task for it.
  if (!isCollided(got) && blockingLinks(got, source) !== null) {
    parts.push({ id: 'waits', title: 'Waits on' }, { id: 'unblocks', title: 'Unblocks' })
  }
  parts.push(...flowLinks(got).map(({ id, title, note }) => ({ id, title, note })))
  if (!isCollided(got) && linkRows(got, source).length > 0) parts.push({ id: 'links', title: 'Links' })
  const part = partOf(input)
  if (part.epic !== null || part.collections.length > 0 || part.views.length > 0) {
    parts.push({ id: 'part-of', title: 'Part of' })
  }
  // The planning parts are read only, and a task with none of them has none of these.
  if (checklistRows(task, input.now).length > 0) {
    parts.push({ id: 'checklist', title: `Checklist · ${task.checklist?.template ?? ''}` })
  }
  if (claimRows(task).length > 0) parts.push({ id: 'claims', title: 'Claims' })
  if (coverageLines(task).length > 0) parts.push({ id: 'coverage', title: 'Coverage' })
  // A collided key names no task for `task.changes` to ask about, as it names none for the links above.
  if (!isCollided(got)) parts.push({ id: 'changes', title: 'Changes' })
  if (source !== undefined && source.fields.length > 0) {
    parts.push({ id: 'fields', title: `Fields from ${source.name}` })
  }
  if (source?.scope === 'ref') parts.push({ id: 'copies', title: 'In each copy of the project' })
  parts.push({ id: 'details', title: 'Ids, paths and raw data' })
  return parts
}
