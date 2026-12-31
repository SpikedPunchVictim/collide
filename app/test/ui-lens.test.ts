import { describe, expect, test } from 'vitest'
import { shownChip } from '../src/ask/chip.ts'
import {
  type ActionSource,
  type Lens,
  type UiAction,
  type UiState,
  applyAction,
  canUndo,
  initialState,
} from '../src/ui/index.ts'

// The lens and its snapshot in the window's state (ts-0204-ea; 0.11, A view and a lens are two things). The reducer is
// plain functions over plain data, so these tests need no browser. Two of them are ports of the spike's "lens" tests
// (`test/agent.test.ts` of sp-0009-bb-interface-prototype): the Save snapshot half, and "selectIds adds a group to the
// selection and does not launch anything". Saving the file is the daemon's: `tasks-snapshots.test.tsx` and
// `host/tests/` have that.

const agent: ActionSource = { kind: 'agent', agent: 'claude', model: 'haiku' }
const at = '2026-11-15T10:00:00Z'
const corpus = {
  tasks: ['T-09-001', 'T-09-002', 'T-09-011', 'T-09-012', 'T-09-004'],
  inView: ['T-09-001', 'T-09-002', 'T-09-011', 'T-09-012', 'T-09-004'],
  runs: [],
  runTasks: [],
  phases: [],
  queueItems: [],
  features: [],
  epics: [],
  statuses: [],
  labels: [],
  sources: [],
}
const groups = [
  { name: 'Quantities', ids: ['T-09-001', 'T-09-002'], reason: 'both parse amounts' },
  { name: 'Data file', ids: ['T-09-011', 'T-09-012'], reason: 'both change saving' },
]

const call = (type: 'agent/show_groups' | 'agent/set_view' | 'agent/highlight', input: unknown): UiAction => ({
  type,
  source: agent,
  at,
  input,
})

function applied(state: UiState, action: UiAction): UiState {
  const result = applyAction(state, action)
  expect(result.ok, JSON.stringify(result)).toBe(true)
  return result.state
}

const loaded = () => applied(initialState(), { type: 'user/corpus_loaded', corpus })
const lensed = () =>
  applied(loaded(), call('agent/show_groups', { surface: 'tasks', title: 'Related code', groups, rest: 'dim' }))

const snapshotLens: Lens = {
  title: 'Related code',
  groups,
  rest: 'dim',
  source: agent,
  at,
}

describe('the lens and its chip', () => {
  test('the chip of a lens holds the lens it made, with its groups, reasons and stamp', () => {
    const state = lensed()
    const chip = state.chips[0]!
    expect(chip.lens?.groups.map((group) => group.reason)).toEqual(['both parse amounts', 'both change saving'])
    expect(chip.lens).toEqual(state.screen.lens.tasks)
    expect(chip.lens?.at).toBe(at)
    expect(chip.lens?.source).toEqual(agent)
  })

  test('a later change of the view leaves the lens on the chip that made it', () => {
    const sorted = call('agent/set_view', { surface: 'tasks', title: 't', sort: { by: 'id', dir: 'asc' } })
    const state = applied(lensed(), sorted)
    expect(state.chips[0]!.lens?.title).toBe('Related code')
    expect(state.chips[1]!.lens).toBeUndefined()
  })

  test('a chip that changed the view or marked tasks holds no lens', () => {
    const state = applied(loaded(), call('agent/highlight', { surface: 'tasks', ids: ['T-09-004'] }))
    expect(state.chips[0]!.lens).toBeUndefined()
  })

  test('Undo of a lens removes the lens, and a lens stays where the agent put it when the corpus changes', () => {
    const made = lensed()
    const changed = applied(made, {
      type: 'user/corpus_loaded',
      corpus: { ...corpus, tasks: corpus.tasks.filter((id) => id !== 'T-09-011') },
    })
    expect(changed.screen.lens.tasks?.groups[1]?.ids).toEqual(['T-09-011', 'T-09-012'])
    expect(applied(changed, { type: 'user/undo' }).screen.lens.tasks).toBeNull()
  })
})

describe('a snapshot opened again (port of the spike: the Save snapshot half)', () => {
  test('after the lens is cleared, opening the snapshot draws the same lens, marked with its name', () => {
    let state = lensed()
    state = applied(state, { type: 'user/lens_cleared', surface: 'tasks' })
    expect(state.screen.lens.tasks).toBeNull()

    state = applied(state, {
      type: 'user/snapshot_opened',
      name: 'Related code, Nov 14',
      lens: snapshotLens,
      savedAt: '2026-11-15T11:00:00Z',
    })

    expect(state.screen.lens.tasks).toEqual(snapshotLens)
    const chip = shownChip(state)!
    expect(chip.snapshot).toEqual({ name: 'Related code, Nov 14', savedAt: '2026-11-15T11:00:00Z' })
    expect(chip.lens).toEqual(snapshotLens)
    expect(chip.title).toBe('Related code')
    expect(chip.source).toEqual(agent)
    expect(chip.at).toBe(at)
  })

  test('opening a snapshot is a person\'s act: it offers no Undo, and drops the marks and the Undo before', () => {
    let state = applied(loaded(), call('agent/highlight', { surface: 'tasks', ids: ['T-09-004'] }))
    expect(canUndo(state, state.chips[0]!.id)).toBe(true)

    state = applied(state, { type: 'user/snapshot_opened', name: 'n', lens: snapshotLens, savedAt: at })

    expect(state.undo).toBeNull()
    expect(state.screen.highlight.tasks).toBeNull()
    expect(state.screen.surface).toBe('tasks')
    expect(applied(state, { type: 'user/undo' }).screen.lens.tasks).toEqual(snapshotLens)
  })

  test('it shows the Tasks page even when another surface was shown', () => {
    const away = applied(loaded(), { type: 'user/surface_shown', surface: 'queue' })
    const state = applied(away, { type: 'user/snapshot_opened', name: 'n', lens: snapshotLens, savedAt: at })
    expect(state.screen.surface).toBe('tasks')
  })
})

describe('selecting a group (port of the spike: selectIds adds a group and launches nothing)', () => {
  test('ids_selected adds the group to the selection and changes nothing else', () => {
    const before = lensed()
    const state = applied(before, { type: 'user/ids_selected', ids: groups[0]!.ids })
    expect(state.selectedTasks).toEqual(['T-09-001', 'T-09-002'])
    expect({ ...state, selectedTasks: [] }).toEqual({ ...before, selectedTasks: [] })
    expect(state.screen).toBe(before.screen)
    expect(state.chips).toBe(before.chips)
    expect(state.undo).toBe(before.undo)
  })

  test('a second group adds to the first, and an id already selected is not added twice', () => {
    let state = applied(lensed(), { type: 'user/ids_selected', ids: groups[0]!.ids })
    state = applied(state, { type: 'user/ids_selected', ids: ['T-09-002', ...groups[1]!.ids] })
    expect(state.selectedTasks).toEqual(['T-09-001', 'T-09-002', 'T-09-011', 'T-09-012'])
  })

  test('an id the window does not have is not selected, and a call of none changes nothing', () => {
    const before = lensed()
    const result = applyAction(before, { type: 'user/ids_selected', ids: ['T-99-999'] })
    expect(result).toMatchObject({ ok: true, changed: false })
    expect(result.state).toBe(before)
    expect(applied(before, { type: 'user/ids_selected', ids: ['T-99-999', 'T-09-004'] }).selectedTasks).toEqual([
      'T-09-004',
    ])
  })

  test('ids_deselected takes a group out of the selection', () => {
    let state = applied(lensed(), { type: 'user/ids_selected', ids: [...groups[0]!.ids, ...groups[1]!.ids] })
    state = applied(state, { type: 'user/ids_deselected', ids: groups[0]!.ids })
    expect(state.selectedTasks).toEqual(['T-09-011', 'T-09-012'])
  })

  test('selecting keeps the Undo of the lens, as selecting a task does', () => {
    const state = applied(lensed(), { type: 'user/ids_selected', ids: groups[0]!.ids })
    expect(canUndo(state, state.chips[0]!.id)).toBe(true)
  })
})

describe('the controls of the chip', () => {
  test('Keep and Close dismiss the chip: none shows, and an older chip does not come back', () => {
    const sorted = call('agent/set_view', { surface: 'tasks', title: 'v', sort: { by: 'id', dir: 'asc' } })
    let state = applied(loaded(), sorted)
    state = applied(state, call('agent/show_groups', { surface: 'tasks', title: 'l', groups, rest: 'hide' }))
    expect(shownChip(state)?.tool).toBe('show_groups')

    state = applied(state, { type: 'user/chip_dismissed' })

    expect(shownChip(state)).toBeNull()
    expect(state.screen.lens.tasks).not.toBeNull()
    expect(state.undo).toBeNull()
  })

  test('a change after a dismissed chip shows its own chip', () => {
    let state = applied(lensed(), { type: 'user/chip_dismissed' })
    state = applied(state, call('agent/highlight', { surface: 'tasks', ids: ['T-09-004'] }))
    expect(shownChip(state)?.tool).toBe('highlight')
  })

  test('with no chip, dismissing changes nothing', () => {
    const before = loaded()
    expect(applyAction(before, { type: 'user/chip_dismissed' })).toMatchObject({ ok: true, changed: false })
  })

  test('highlight_cleared takes the marks off and ends the Undo, as clearing the lens does', () => {
    let state = applied(loaded(), call('agent/highlight', { surface: 'tasks', ids: ['T-09-004'] }))
    state = applied(state, { type: 'user/highlight_cleared', surface: 'tasks' })
    expect(state.screen.highlight.tasks).toBeNull()
    expect(state.undo).toBeNull()
    expect(applyAction(state, { type: 'user/highlight_cleared', surface: 'tasks' })).toMatchObject({ changed: false })
  })
})
