// A task's decisions: the questions linked to it, as plain functions over what `task.get` and the board's listing gave
// (ts-0282-ba; note 91 of the board mock; 0.10, Task flow). A question is linked to a task by `raised-by` (the run
// that filed it) or `informs`. Its options and `recommended` are fields the board already holds; its answer is the
// `## Decision` text of its body, which the page reads with one `task.bodies`. Nothing here calls the owner or draws.
import { sourceOf, tailOf } from '../field/model.ts'
import type { FieldData, Task } from '../field/types.ts'
import { dayWords } from '../lib/format.ts'
import type { Got, GotLink } from './types.ts'

/** The most ids one `task.bodies` takes (`TASK_BODIES_MAX` of the daemon). */
export const TASK_BODIES_MAX = 20

/** What the bodies read gave, by task key. A key with no entry has not been read yet. */
export type Bodies = ReadonlyMap<string, string | null>

/** Another question a decision names, with whether the board holds it, which is whether its id can open it. */
export interface Ref {
  readonly key: string
  readonly id: string
  readonly openable: boolean
}

/** What a question was answered with, or that the answer is not there to show. */
export type Answer =
  | { readonly kind: 'chose'; readonly text: string; readonly recommended: boolean }
  | { readonly kind: 'words'; readonly text: string }
  | { readonly kind: 'reading' }
  | { readonly kind: 'none' }

export interface DecisionRow {
  readonly key: string
  /** The end of the key, which is what a person calls the question. */
  readonly id: string
  /** Whether the link reaches a task, so the id can open it. */
  readonly openable: boolean
  readonly title: string
  /** How the question is linked to the task, in words. */
  readonly how: string
  readonly state: 'open' | 'answered' | 'dropped'
  /** The options with the recommended one first. Empty for a question the board does not hold. */
  readonly options: readonly string[]
  readonly recommended: string | null
  /** For an answered question: the day, or who settled it when no day was written. Null for the others. */
  readonly settled: string | null
  /** For an answered question. Null for the others. */
  readonly answer: Answer | null
  /** The question that replaces this one. */
  readonly supersededBy: Ref | null
  /** The question this one replaces. */
  readonly replaces: Ref | null
}

export interface DecisionList {
  readonly rows: readonly DecisionRow[]
  /** How many questions are open. */
  readonly open: number
  /** How many answered questions past the first `TASK_BODIES_MAX` are left out. */
  readonly hidden: number
  /** The keys whose bodies hold the answers of the rows shown, newest first. */
  readonly bodyKeys: readonly string[]
}

const QUESTION_LINKS: readonly string[] = ['raised-by', 'informs']

/** A question linked to the task: an incoming `raised-by` or `informs` link from a question. */
export const isDecisionLink = (link: GotLink): boolean =>
  link.dir === 'in' && link.kind === 'question' && QUESTION_LINKS.includes(link.type)

const text = (value: unknown): string | null => (typeof value === 'string' && value !== '' ? value : null)

/** The number in an id (`qu-0012-aa` is 12), which rises with time. 0 for an id with none. */
const numberOf = (key: string): number => Number(/^[a-z]+-(\d+)/.exec(tailOf(key))?.[1] ?? 0)

/**
 * What the `## Decision` section of a question's body holds, as `resolve` writes it: the lines under the heading up to
 * the next heading, trimmed. Null for a body with no such section, or an empty one.
 */
export function decisionText(body: string | null | undefined): string | null {
  if (body === null || body === undefined) return null
  const lines = body.split(/\r?\n/)
  const at = lines.findIndex((line) => /^## Decision[ \t]*$/.test(line))
  if (at < 0) return null
  let end = at + 1
  while (end < lines.length && !/^#{1,2}[ \t]/.test(lines[end]!)) end++
  const held = lines.slice(at + 1, end).join('\n').trim()
  return held === '' ? null : held
}

/** The options of a question, as the pack writes them: a list of text. Anything else is no options. */
function optionsOf(task: Task | undefined): string[] {
  const options = task?.fields.options
  return Array.isArray(options) ? options.filter((each): each is string => typeof each === 'string') : []
}

/** How a question was settled: the day of `human:<day>` in day words, else the item that settled it. */
function settledOf(task: Task | undefined, now: number): string | null {
  const by = text(task?.fields.resolved_by)
  if (by === null) return null
  const day = /^human:(\d{4}-\d{2}-\d{2})$/.exec(by)
  return day === null ? `settled by ${by}` : dayWords(day[1]!, now)
}

function howOf(link: GotLink, task: Task | undefined): string {
  if (link.type === 'informs') return 'informs this task'
  const run = text(task?.fields.run)
  return run === null ? 'raised by a run' : `raised by run ${run}`
}

function answerOf(row: DecisionRow, bodies: Bodies | null, key: string): Answer {
  if (bodies === null || !bodies.has(key)) return { kind: 'reading' }
  const said = decisionText(bodies.get(key))
  if (said === null) return { kind: 'none' }
  if (!row.options.includes(said)) return { kind: 'words', text: said }
  return { kind: 'chose', text: said, recommended: said === row.recommended }
}

/**
 * The decisions of a task: its linked questions, newest first by the number in the id (the pack's numbers rise with
 * time, and a question has no date of its own), with the first `TASK_BODIES_MAX` answered ones read and the rest left
 * out. `bodies` is what the page read for `bodyKeys`, or null before it has.
 */
export function decisionsOf(got: Got, data: FieldData, bodies: Bodies | null, now: number): DecisionList {
  const none = { rows: [], open: 0, hidden: 0, bodyKeys: [] }
  if (got.task === undefined || got.task === null) return none
  const held = new Map<string, Task>()
  for (const each of [...data.tasks, ...data.corpus]) held.set(each.key, each)
  const refOf = (to: string, from: string): Ref => {
    const key = to.includes(':') ? to : `${sourceOf(from)}:${to}`
    return { key, id: tailOf(key), openable: held.has(key) }
  }
  const linked = new Map<string, GotLink>()
  for (const link of got.links.filter(isDecisionLink)) {
    // A question linked both ways is one decision, said by the run that raised it.
    if (!linked.has(link.key) || link.type === 'raised-by') linked.set(link.key, link)
  }
  const all = [...linked.values()]
    .sort((a, b) => numberOf(b.key) - numberOf(a.key) || (a.key < b.key ? 1 : -1))
    .map((link): DecisionRow => {
      const task = held.get(link.key)
      const category = task?.state.category ?? link.category
      const options = optionsOf(task)
      const recommended = text(task?.fields.recommended)
      const replaced = task?.links.find((each) => each.type === 'supersedes')?.to
      const by = text(task?.fields.superseded_by)
      const state = category === 'done' ? 'answered' : category === 'dropped' ? 'dropped' : 'open'
      return {
        key: link.key,
        id: tailOf(link.key),
        openable: !link.missing,
        title: task?.title ?? link.title ?? tailOf(link.key),
        how: howOf(link, task),
        state,
        options:
          recommended !== null && options.includes(recommended)
            ? [recommended, ...options.filter((each) => each !== recommended)]
            : options,
        recommended: recommended !== null && options.includes(recommended) ? recommended : null,
        settled: state === 'answered' ? settledOf(task, now) : null,
        answer: null,
        supersededBy: by === null ? null : refOf(by, link.key),
        replaces: replaced === undefined ? null : refOf(replaced, link.key),
      }
    })
  const answered = all.filter((row) => row.state === 'answered')
  const left = new Set(answered.slice(TASK_BODIES_MAX).map((row) => row.key))
  const rows = all
    .filter((row) => !left.has(row.key))
    .map((row) => (row.state === 'answered' ? { ...row, answer: answerOf(row, bodies, row.key) } : row))
  return {
    rows,
    open: rows.filter((row) => row.state === 'open').length,
    hidden: left.size,
    bodyKeys: answered.slice(0, TASK_BODIES_MAX).map((row) => row.key),
  }
}
