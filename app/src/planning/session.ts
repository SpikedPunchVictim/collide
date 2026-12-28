// What Plan… asks for (ts-0433-fz): a new plan for an epic, or the session of a proposal the board already holds.
import { tailOf } from '../tasks/model.ts'
import type { Task } from '../tasks/types.ts'

export type PlanTarget =
  | { readonly kind: 'proposal'; readonly key: string; readonly agent?: string }
  /** A new draft proposal in the epic's private folder. `words` is the person's own, or empty. */
  | {
      readonly kind: 'epic'
      readonly epic: string
      readonly title: string
      readonly words: string
      readonly agent?: string
    }

/** The longest title the planning pack takes is above this; the first line of the words is enough of a name. */
const TITLE_MAX = 80

export function planTitle(words: string, fallback: string): string {
  // eslint-disable-next-line no-control-regex
  const first = (words.trim().split('\n')[0] ?? '').replace(/[\u0000-\u001f\u007f]/g, ' ')
  return first.slice(0, TITLE_MAX).trim() || `Plan: ${fallback}`.slice(0, TITLE_MAX).trim()
}

/** Plan… on a task: its own session when it is a proposal, else a new plan in its epic. Null with no epic. */
export function planTargetOf(task: Task): PlanTarget | null {
  if (task.kind === 'proposal') return { kind: 'proposal', key: task.key }
  const epic = task.collections.find((id) => tailOf(id).startsWith('ep-'))
  if (epic === undefined) return null
  return { kind: 'epic', epic, title: task.title, words: `Plan around ${tailOf(task.key)}: ${task.title}` }
}
