import { chain } from './frontmatter-edit.ts'
import { stateOf } from './item.ts'
import { CLEARS, expectedAfter, fieldEdits, movedBy, quoted, WAITING, WAITING_BY } from './move-fields.ts'
import { article, onlyKeys } from './op-util.ts'
import type { OpSpec } from './op-util.ts'
import { noteProblem } from './person-ops.ts'

/**
 * The op `wait` (0.10, Task flow, "Waiting on"): an item in active or review says who it waits on and the one action
 * that ends the wait. It writes `waiting`, `clears` and `waiting_by`, replacing an earlier pair. A move takes the pair
 * away again (`waitCleared` in `move-fields.ts`). A person or a run's agent may make it.
 */
export const WAIT = 'wait'

/** The three who an item may wait on. */
export const WAITING_WORDS: readonly string[] = ['person', 'agent', 'external']

const waitingProblem = (value: unknown): string | null =>
  typeof value === 'string' && WAITING_WORDS.includes(value)
    ? null
    : `waiting must be one of ${WAITING_WORDS.join(', ')}`

export const WAIT_OP: OpSpec = {
  check: (args) =>
    waitingProblem(args.waiting) ?? noteProblem(CLEARS, args.clears) ?? onlyKeys(args, [WAITING, CLEARS]),
  prepare: (found, _scan, args, frontmatter, context) => {
    const { id, kind, status, fields } = found.item
    if (kind !== 'task' && kind !== 'epic') {
      return { kind: 'refuse', message: `${id} is ${article(kind)}; wait is for a task or an epic` }
    }
    const category = stateOf(kind, status).category
    if (category !== 'active' && category !== 'review') {
      return { kind: 'refuse', message: `${id} is ${category}; wait is for an item in active or review` }
    }
    const written = [
      quoted(WAITING, args.waiting as string),
      quoted(CLEARS, args.clears as string),
      quoted(WAITING_BY, movedBy(context)),
    ]
    if (written.every((field) => fields[field.key] === field.value)) return { kind: 'nothing' }
    return {
      kind: 'edit',
      edit: (text) => chain(text, ...fieldEdits(written, [])),
      expected: expectedAfter(frontmatter, status, written, []),
    }
  },
}
