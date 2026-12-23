import { describe, expect, test } from 'vitest'
import {
  FLAG_WORDS,
  byWords,
  chipWord,
  flagOf,
  keptColumnsOfChip,
  readsWords,
  savedViewOf,
  shownChip,
} from '../src/ask/chip.ts'
import { type AskAction, askReducer, initialAsk } from '../src/ask/model.ts'
import { sortOfField } from '../src/tasks/TasksPage.tsx'
import type { TasksState } from '../src/tasks/useTasks.ts'
import type { ViewEntry } from '../src/tasks/types.ts'
import { NO_FILTERS, celOf } from '../src/filters/model.ts'
import type { TaskOutput } from '../src/owner/generated.ts'
import { type UiStore, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'

// What the chip on the Tasks page says (ts-0203-xn; 0.11, Chips; notes 49, 50 and 53). The S6 prototype's test "Save as
// view keeps the view the change made, even after later edits, and the saved view reopens" (sp-0009-bb,
// `test/agent.test.ts`) is ported here, over the window's real reducer.

const AT = '2026-11-25T10:15:00Z'
const AGENT = { kind: 'agent', agent: 'claude-haiku', model: 'haiku' } as const

function window(tasks: readonly TaskOutput[] = LARDER_TASKS): UiStore {
  const store = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(tasks) })
  store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\n' })
  return store
}

/** The agent's call, or an external client's, applied to the window. */
function call(store: UiStore, name: string, args: unknown, caller = 'ask-1') {
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
  const ask = (id: string) => (id === 'ask-1' ? { agent: AGENT.agent, model: AGENT.model } : null)
  const reply = answerToolCall(store, { caller, message }, { tasks: LARDER_TASKS, at: AT, ask })
  expect(reply.isError, reply.content[0]?.text).toBe(false)
  return store.get().chips.at(-1)!
}

const GROUPS = [{ name: 'Data file', ids: [larder(11), larder(12)], reason: 'both change saving' }]

/** The ask as the state holds it, with `events` made of it, the way a stream of that ask would. */
function askAfter(...actions: AskAction[]) {
  const start: AskAction = {
    type: 'ask/started',
    id: 'ask-1',
    request: 'group these',
    agentId: AGENT.agent,
    model: AGENT.model,
    agent: 'claude-haiku (Claude Code, haiku)',
    at: 1_000,
  }
  return [start, ...actions].reduce(askReducer, initialAsk())
}
const tool = (kind: 'read' | 'search' | 'other', name: string): AskAction => ({
  type: 'ask/event',
  id: 'ask-1',
  event: { type: 'tool_call', id: name, kind, tool: name, input: { file_path: 'core/src/ask.rs' } },
  at: 2_000,
})
const END: AskAction = {
  type: 'ask/ended',
  id: 'ask-1',
  outcome: { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' },
  at: 6_000,
}

describe('the chip the Tasks page shows', () => {
  test('is the latest change of the view that is not undone', () => {
    const store = window()
    expect(shownChip(store.get())).toBeNull()
    call(store, 'set_view', { surface: 'tasks', title: 'One', filter: { status: ['ready'] } })
    const second = call(store, 'highlight', { surface: 'tasks', ids: [larder(1)] })
    expect(shownChip(store.get())?.id).toBe(second.id)
    store.dispatch({ type: 'user/undo' })
    expect(shownChip(store.get())?.tool).toBe('set_view')
  })

  test('is not the chip of an open, which changes no view', () => {
    const store = window()
    call(store, 'open', { surface: 'queue' })
    expect(shownChip(store.get())).toBeNull()
  })

  test('names its kind, and who made it', () => {
    const store = window()
    const view = call(store, 'set_view', { surface: 'tasks', title: 'x', filter: { status: ['ready'] } })
    expect(chipWord(view)).toBe('View')
    expect(chipWord(call(store, 'show_groups', { surface: 'tasks', title: 'g', groups: GROUPS }))).toBe('Lens')
    const marked = call(store, 'highlight', { surface: 'tasks', ids: [larder(1)] })
    expect(chipWord(marked)).toBe('Marked')
    expect(byWords(marked)).toBe('claude-haiku (haiku)')
    const theirs = call(store, 'highlight', { surface: 'tasks', ids: [larder(2)] }, 'external')
    expect(byWords(theirs)).toBe('external client')
  })
})

describe('the flag "No files were read in this ask" (note 50)', () => {
  const lens = () => call(window(), 'show_groups', { surface: 'tasks', title: 'g', groups: GROUPS })

  test('shows for a show_groups ask that ended with no read', () => {
    const run = askAfter(END).runs[0]!
    expect(flagOf(lens(), run)).toBe('no-read')
    expect(FLAG_WORDS['no-read'].bold + FLAG_WORDS['no-read'].rest).toBe(
      'No files were read in this ask. These groups come from task text alone.',
    )
  })

  test('waits for the end of the ask, since a read may still come', () => {
    expect(flagOf(lens(), askAfter().runs[0]!)).toBeNull()
  })

  test.each([
    ['a Read', tool('read', 'Read')],
    ['a Grep', tool('search', 'Grep')],
    ['a Glob', tool('search', 'Glob')],
    ['an ACP read', tool('read', 'read_file')],
    ['an ACP search', tool('search', 'search')],
  ])('does not show after %s', (_name, read) => {
    const run = askAfter(read, END).runs[0]!
    expect(run.reads + run.searches).toBe(1)
    expect(flagOf(lens(), run)).toBeNull()
  })

  test('does not show after an ACP read that has a title and no input, as the daemon sends it (ts-0208-dx)', () => {
    const read: AskAction = {
      type: 'ask/event',
      id: 'ask-1',
      event: { type: 'tool_call', id: 'call-read-1', kind: 'read', tool: 'Read notes.txt' },
      at: 2_000,
    }
    const run = askAfter(read, END).runs[0]!
    expect(run.reads).toBe(1)
    expect(run.lines[0]?.text).toBe('Read notes.txt')
    expect(flagOf(lens(), run)).toBeNull()
  })

  test('shows after a call of another kind, which is no read', () => {
    expect(flagOf(lens(), askAfter(tool('other', 'Bash'), END).runs[0]!)).toBe('no-read')
  })

  test('is not on a view or on marked tasks, which need no read', () => {
    const store = window()
    const view = call(store, 'set_view', { surface: 'tasks', title: 'v', filter: { status: ['ready'] } })
    const marked = call(store, 'highlight', { surface: 'tasks', ids: [larder(1)] })
    const run = askAfter(END).runs[0]!
    expect(flagOf(view, run)).toBeNull()
    expect(flagOf(marked, run)).toBeNull()
  })

  test('for an external client says its reads are not visible, and says it in the chip line too', () => {
    const external = call(window(), 'show_groups', { surface: 'tasks', title: 'g', groups: GROUPS }, 'external')
    expect(flagOf(external, null)).toBe('not-visible')
    expect(FLAG_WORDS['not-visible'].bold).toBe("This client's reads are not visible to Collide.")
    expect(readsWords(null)).toBe('its reads are not visible')
  })

  describe('in the line of the chip', () => {
    const words = (...actions: AskAction[]) => readsWords(askAfter(...actions, END).runs[0]!)

    test('says no files read when the ask neither read nor searched', () => {
      expect(words()).toBe('no files read')
    })

    test('counts reads alone', () => {
      expect(words(tool('read', 'Read'))).toBe('1 file read')
      expect(words(tool('read', 'Read'), tool('read', 'Read'))).toBe('2 files read')
    })

    test('counts searches alone, and a glob and a grep are not a file read', () => {
      expect(words(tool('search', 'Glob'))).toBe('1 search')
      expect(words(tool('search', 'Glob'), tool('search', 'Grep'))).toBe('2 searches')
    })

    test('counts both', () => {
      expect(words(tool('read', 'Read'), tool('search', 'Grep'), tool('search', 'Glob'))).toBe(
        '1 file read, 2 searches',
      )
      expect(words(tool('read', 'Read'), tool('read', 'Read'), tool('search', 'Grep'))).toBe(
        '2 files read, 1 search',
      )
    })

    test('counts an ACP read and an ACP search as the same two things', () => {
      expect(words(tool('read', 'read_file'), tool('search', 'search'))).toBe('1 file read, 1 search')
    })
  })
})

describe('Save as View', () => {
  const entry = (view: ViewEntry['view'], source: ViewEntry['source'] = { type: 'personal' }): ViewEntry =>
    ({ view, source }) as ViewEntry

  test('writes the chip filter as the CEL the filter bar writes, with the grouping and sort in layout', () => {
    const store = window()
    const chip = call(store, 'set_view', {
      surface: 'tasks',
      title: 'Larder newest first',
      filter: { epic: [LARDER_EPIC] },
      sort: { by: 'id', dir: 'desc' },
      group_by: 'status',
    })
    const saved = savedViewOf(chip, undefined, '  Larder newest first ')
    expect(saved).toEqual({
      view: {
        name: 'Larder newest first',
        where: celOf({ ...NO_FILTERS, epics: [LARDER_EPIC] }),
        layout: { groupBy: 'status', sort: { by: 'id', dir: 'desc' } },
      },
    })
  })

  test('keeps the view the change made, even after later edits (S6)', () => {
    const store = window()
    const chip = call(store, 'set_view', {
      surface: 'tasks',
      title: 'x',
      filter: { epic: [LARDER_EPIC] },
      sort: { by: 'id', dir: 'desc' },
    })
    // The person narrows the filter after the ask; the chip's view is what the ask made.
    store.dispatch({
      type: 'user/filter_set',
      surface: 'tasks',
      filter: { ...store.get().screen.tasks.filter, labels: ['ui'] },
    })
    const saved = savedViewOf(chip, undefined, 'Larder newest first')
    expect('view' in saved && saved.view.where).toBe(celOf({ ...NO_FILTERS, epics: [LARDER_EPIC] }))
    expect('view' in saved && saved.view.where).not.toContain('labels')
  })

  test('the saved view reopens the same Tasks page: its layout is the grouping and the sort the Tasks page draws', () => {
    const store = window()
    const chip = call(store, 'set_view', {
      surface: 'tasks',
      title: 'x',
      sort: { by: 'title', dir: 'asc' },
      group_by: 'category',
    })
    const saved = savedViewOf(chip, undefined, 'By title')
    const view = 'view' in saved ? saved.view : null
    expect(view).not.toBeNull()
    const tasksPage = { views: [entry(view!)], view: 'By title', groupBy: null, sort: null } as unknown as TasksState
    expect(sortOfField(tasksPage)).toEqual({ by: 'title', dir: 'asc' })
    expect(view!.layout?.groupBy).toBe('category')
  })

  test('an agent sort wins over the sort the selected view has', () => {
    const own = entry({ name: 'v', layout: { sort: { by: 'id', dir: 'asc' } } })
    const tasksPage = { views: [own], view: 'v', sort: { by: 'title', dir: 'desc' } } as unknown as TasksState
    expect(sortOfField(tasksPage)).toEqual({ by: 'title', dir: 'desc' })
  })

  test('and-s the chip filter into the view the change was made on, and keeps its exclude and layout', () => {
    const store = window()
    const sort = { by: 'id', dir: 'asc' }
    const chip = call(store, 'set_view', { surface: 'tasks', title: 'x', filter: { status: ['ready'] }, sort })
    const layout = { default: 'board', groupBy: 'status' } as const
    const base = entry({ name: 'Mine', where: 'category == "ready"', exclude: [larder(1)], layout })
    const saved = savedViewOf(chip, base, 'Mine ready')
    expect(saved).toEqual({
      view: {
        name: 'Mine ready',
        where: celOf({ ...NO_FILTERS, statuses: ['ready'] }, 'category == "ready"'),
        exclude: [larder(1)],
        layout: { default: 'board', groupBy: 'status', sort: { by: 'id', dir: 'asc' } },
      },
    })
  })

  test("keeps a mode the person picked in the Columns menu, and writes nothing for Auto (ts-0304-xv)", () => {
    const store = window()
    store.dispatch({ type: 'user/columns_set', groupBy: 'label' })
    const picked = call(store, 'set_view', { surface: 'tasks', title: 'x', filter: { status: ['ready'] } })
    const saved = savedViewOf(picked, undefined, 'By label')
    expect('view' in saved && saved.view.layout).toEqual({ groupBy: 'label' })
    const second = window()
    second.dispatch({ type: 'user/columns_set', groupBy: 'auto' })
    const auto = call(second, 'set_view', { surface: 'tasks', title: 'y', filter: { status: ['ready'] } })
    const unsaved = savedViewOf(auto, undefined, 'Auto')
    expect('view' in unsaved && unsaved.view).not.toHaveProperty('layout')
    const base = entry({ name: 'Mine', where: 'true', layout: { default: 'board', groupBy: 'status' } })
    const over = savedViewOf(auto, base, 'Mine auto')
    expect('view' in over && over.view.layout).toEqual({ default: 'board' })
    // The dialog says the same line the view will have.
    expect(keptColumnsOfChip(picked, undefined)).toBe('label')
    expect(keptColumnsOfChip(auto, base)).toBeNull()
    expect(keptColumnsOfChip({ ...picked, view: { ...picked.view!, groupBy: null } }, base)).toBe('status')
  })

  test('is refused with the words of why: no name, a built-in base, not a view, nothing to keep', () => {
    const store = window()
    const chip = call(store, 'set_view', { surface: 'tasks', title: 'x', filter: { status: ['ready'] } })
    expect(savedViewOf(chip, undefined, '   ')).toEqual({ why: 'Give the view a name.' })
    const builtin = entry({ name: 'Active' }, { type: 'builtin' } as ViewEntry['source'])
    expect(savedViewOf(chip, builtin, 'n')).toMatchObject({ why: expect.stringContaining('built-in view') })
    const lens = call(store, 'show_groups', { surface: 'tasks', title: 'g', groups: GROUPS })
    expect(savedViewOf(lens, undefined, 'n')).toEqual({ why: 'Only a change of the view can be saved as one.' })
    const empty = { ...chip, view: { filter: NO_FILTERS, sort: null, groupBy: null } }
    expect(savedViewOf(empty, undefined, 'n')).toEqual({ why: 'This change sets nothing a view could keep.' })
  })
})
