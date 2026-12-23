// The lens as the Tasks page draws it (ts-0204-ea; 0.11, A view and a lens are two things; note 48 of the board mock):
// one column for each group, and the tasks the agent left out. A lens is a judgement at a moment, so it names task keys
// and holds no task: each card shows its task as the board has it now, in the group the agent put it in. Plain
// functions over data, so a test needs no page.
import { sourceWords, timeWords } from '../ask/chip.ts'
import type { Lens } from '../ui/index.ts'
import { type Card, cardOf, indexOf } from './model.ts'
import type { TasksData, Task } from './types.ts'

export interface LensColumn {
  readonly name: string
  /** The agent's reason, as text. */
  readonly reason: string
  /** The keys the agent put in the group, which Select group selects. */
  readonly ids: readonly string[]
  /** The cards of the group's tasks that are on the board. */
  readonly cards: readonly Card[]
  /** How many of the group's keys the board no longer has. */
  readonly gone: number
}

export interface LensBoard {
  readonly groups: readonly LensColumn[]
  /** The tasks of the view that no group names, or null when the lens hides them (`rest: hide`). */
  readonly rest: { readonly cards: readonly Card[] } | null
}

/**
 * The lens drawn over what the board holds. A group's tasks are looked up by key in the whole board, so a task that
 * changed, or left the view, is still in its group. The tasks left out are those of the view the groups do not name.
 */
export function lensBoardOf(lens: Lens, data: TasksData): LensBoard {
  const everyTask = data.corpus.length > 0 ? data.corpus : data.tasks
  const index = indexOf(everyTask)
  const byKey = new Map<string, Task[]>()
  for (const task of everyTask) byKey.set(task.key, [...(byKey.get(task.key) ?? []), task])
  const card = (task: Task) => cardOf(task, data, 'category', index)
  const groups = lens.groups.map((group): LensColumn => {
    const tasks = group.ids.flatMap((id) => byKey.get(id) ?? [])
    const gone = group.ids.filter((id) => !byKey.has(id)).length
    return { name: group.name, reason: group.reason, ids: group.ids, cards: tasks.map(card), gone }
  })
  if (lens.rest === 'hide') return { groups, rest: null }
  const named = new Set(lens.groups.flatMap((group) => group.ids))
  return { groups, rest: { cards: data.inView.filter((task) => !named.has(task.key)).map(card) } }
}

/** What the board says of the lens: who made it, when, and that it does not follow the tasks. */
export function lensStamp(lens: Lens): string {
  return (
    `Lens made by ${sourceWords(lens.source)} at ${timeWords(lens.at)}. ` +
    'It does not follow the tasks: each card sits where the agent put it and shows its state now.'
  )
}
