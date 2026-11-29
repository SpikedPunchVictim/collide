// S6's 12-task epic (sp-0009-bb, `src/agentDemo.ts`), as the wire gives its tasks to the window. The same tasks are the
// board in `fixtures/larder-board/`, so the ids match: `larder(1)` is the key of the first task, `plan:ts-0001-qa`. All
// names are invented. Task texts never name a file path: the agent has to look.
import type { TaskOutput } from '../../src/owner/generated.ts'
import { FieldWorld, PLAN, task } from './field-world.ts'

export const LARDER_EPIC = 'plan:ep-001-lr'

const TITLES: ReadonlyArray<readonly [string, string]> = [
  ['Accept fractions in quantities', 'api'],
  ['Treat unit spellings as one unit', 'api'],
  ['Say what was wrong with a quantity', 'ui'],
  ['Warn earlier about expiry', 'cache'],
  ['Quiet hours for reminders', 'infra'],
  ['No reminders for items without an expiry date', 'api'],
  ['Show days left in the list', 'ui'],
  ['Low-stock report shows the shelf', 'docs'],
  ['Quote commas in the CSV export', 'api'],
  ['Round report totals', 'ui'],
  ['Keep a backup before upgrading the data file', 'infra'],
  ['Do not corrupt the data file on a crash', 'infra'],
]

const SUFFIX = 'abcdefghijkl'

/** The key of the nth task of the epic, from 1: `plan:ts-0001-qa`. */
export const larder = (n: number): string => `plan:ts-${String(n).padStart(4, '0')}-q${SUFFIX[n - 1]}`

/** The twelve tasks, all ready, in the epic `plan:ep-001-lr`. Their labels are the area a task is in. */
export const LARDER_TASKS: readonly TaskOutput[] = TITLES.map(([title, label], index) =>
  task(larder(index + 1), title, 'ready', 'ready', { collections: [LARDER_EPIC], labels: [label] }),
)

/** The epic as the plan source lists it: an item of kind `epic` whose key is the id of the collection it makes. */
export const LARDER_EPIC_ITEM: TaskOutput = task(LARDER_EPIC, 'Larder: kitchen stock tracker', 'ready', 'ready', {
  kind: 'epic',
})

/** The listing the fixture board gives: the epic item first, then its twelve tasks, and the epic as a collection. */
export function larderWorld(): FieldWorld {
  const world = new FieldWorld()
  world.sources = [PLAN]
  world.listing = [LARDER_EPIC_ITEM, ...LARDER_TASKS]
  world.collections = [{ id: LARDER_EPIC, title: LARDER_EPIC_ITEM.title, groups: [] }]
  return world
}

/**
 * The grouping the fixture was designed to have, by task number. The ambiguous tasks touch two areas on purpose:
 * placing either one in either of its areas, or leaving it out, is acceptable.
 */
export const LARDER_GROUPS: Readonly<Record<string, readonly number[]>> = {
  quantities: [1, 2],
  expiry: [4, 5, 6],
  reports: [8, 9, 10],
  datafile: [11, 12],
}
export const LARDER_AMBIGUOUS: Readonly<Record<number, readonly string[]>> = {
  3: ['quantities', 'messages'],
  7: ['expiry', 'list command'],
}
