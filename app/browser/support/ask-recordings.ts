// What fake Claude plays for an ask on S6's fixture board (`fixtures/larder-board/`), by name: the recordings of a
// look (`scripts/look.ts`, `--recording`). Each one waits for the request on stdin first, as a real ask does, calls the
// UI tools of the endpoint and ends with its words. They write no file. The ids are the board's own task keys:
// `plan:ts-0001-qa` is the first task of the epic.

type Step = Record<string, unknown>

const LETTERS = 'abcdefghijkl'

/** The key of the nth task of the larder epic, from 1. */
const larder = (n: number): string => `plan:ts-${String(n).padStart(4, '0')}-q${LETTERS[n - 1]}`

const keys = (...numbers: number[]): string[] => numbers.map(larder)

const lines = (steps: readonly Step[]): string =>
  `${[{ wait_eof: true }, ...steps].map((step) => JSON.stringify(step)).join('\n')}\n`

const QUERY: Step = { tools_call: { name: 'query', arguments: { subject: 'tasks' } } }

const LENS: Step = {
  tools_call: {
    name: 'show_groups',
    arguments: {
      surface: 'field',
      title: 'Related code',
      groups: [
        { name: 'Quantities', ids: keys(1, 2), reason: 'both change how a quantity is read' },
        { name: 'Expiry', ids: keys(4, 5, 6), reason: 'all three change when a reminder is sent' },
        { name: 'Reports', ids: keys(8, 9, 10), reason: 'all three change what a report prints' },
        { name: 'Data file', ids: keys(11, 12), reason: 'both change how the data file is written' },
      ],
      rest: 'dim',
    },
  },
}

const FILTER: Step = {
  tools_call: {
    name: 'set_view',
    arguments: {
      surface: 'field',
      title: 'Tasks that mention expiry',
      filter: { text: 'expiry' },
      sort: { by: 'title', dir: 'asc' },
    },
  },
}

const ASKED_FOR_GROUPS: Step = {
  tools_call: {
    name: 'show_groups',
    arguments: {
      surface: 'field',
      title: 'Related',
      groups: [{ name: 'Expiry', ids: keys(4, 5), reason: 'both change reminders' }],
    },
  },
}

/** What fake Claude says to a request a view cannot express, after one call a Describe ask refuses. */
const CANNOT = 'A view cannot compare with the rest of the corpus. The nearest is the tasks that mention expiry.'

/** The recordings of a look, by the name `--recording` takes. */
export const RECORDINGS: Readonly<Record<string, string>> = {
  lens: lines([
    { init: true },
    QUERY,
    LENS,
    { assistant: 'Showing four groups of related tasks.' },
    { result: { text: 'Showing four groups of related tasks.' } },
  ]),
  // For Describe what to show: it asks for groups, which that box refuses, then sets the nearest view.
  describe: lines([
    { init: true },
    QUERY,
    ASKED_FOR_GROUPS,
    FILTER,
    { assistant: CANNOT },
    { result: { text: CANNOT } },
  ]),
  filter: lines([
    { init: true },
    QUERY,
    FILTER,
    { assistant: 'Showing the tasks that mention expiry, by title.' },
    { result: { text: 'Showing the tasks that mention expiry, by title.' } },
  ]),
}

/** The task keys a recording names, for a test that checks them against the board. */
export function keysNamedBy(recording: string): string[] {
  return [...new Set(recording.match(/plan:ts-\d{4}-q[a-z]/g) ?? [])]
}
