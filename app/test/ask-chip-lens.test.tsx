import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { AskChip } from '../src/ask/AskChip.tsx'
import { SnapshotForm } from '../src/ask/SnapshotForm.tsx'
import { shownChip } from '../src/ask/chip.ts'
import { suggestedSnapshotName } from '../src/tasks/snapshots.ts'
import { type UiStore, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import type { Chip, Lens } from '../src/ui/state.ts'
import { LARDER_EPIC, LARDER_GROUPS, LARDER_TASKS, larder } from './support/larder.ts'

// The chip of a lens and its controls (ts-0204-ea; 0.11, Chips; notes 49, 50, 51 and 53 of the board mock): Save
// snapshot, Keep, Clear the marks and Close the lens, as the mock draws them, and the chip of a snapshot opened again.
// Two of the spike's "lens on the Tasks page" tests (sp-0009-bb, `test/agent-ui.test.tsx`) are ported here and in
// `browser/fake-lens.spec.ts`, where a click is possible: every group and its reason on the chip, and Save snapshot.

const noop = () => {}
const AT = '2026-11-25T10:15:00Z'
const GROUPS = [
  { name: 'Data file', ids: [larder(11), larder(12)], reason: 'both change saving' },
  { name: 'Quantities', ids: [larder(1), larder(2)], reason: 'both parse amounts' },
]

function chipOf(name: string, args: unknown, caller = 'ask-1'): { store: UiStore; chip: Chip } {
  const store = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
  store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\n' })
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
  const ask = (id: string) => (id === 'ask-1' ? { agent: 'claude-haiku', model: 'haiku' } : null)
  answerToolCall(store, { caller, message }, { tasks: LARDER_TASKS, at: AT, ask })
  return { store, chip: store.get().chips.at(-1)! }
}

interface Over {
  undo?: boolean
  saved?: string | null
  names?: readonly string[]
}

function drawn(chip: Chip, over: Over = {}) {
  return renderToString(
    <AskChip
      chip={chip}
      run={null}
      undo={over.undo ?? true}
      saved={over.saved ?? null}
      count={null}
      base={undefined}
      views={[]}
      snapshots={over.names ?? []}
      onUndo={noop}
      onSave={async () => {}}
      onSaveSnapshot={async () => {}}
      onKeep={noop}
      onClose={noop}
    />,
  )
}

const lensChip = () => chipOf('show_groups', { surface: 'tasks', title: 'Same-file groups', groups: GROUPS }).chip

const buttonClass = (html: string, label: string) =>
  new RegExp(`<button[^>]*class="([^"]*)"[^>]*>${label}</button>`).exec(html)?.[1]

describe('the statement of a lens', () => {
  const area = (name: string) => ({
    name,
    ids: (LARDER_GROUPS[name] ?? []).map(larder),
    reason: `they share ${name}`,
  })
  const groups = Object.keys(LARDER_GROUPS).map(area)

  test('counts the groups and the tasks in them, and the tasks left out, as note 50 words it', () => {
    const { chip } = chipOf('show_groups', { surface: 'tasks', title: 'Groups', groups })
    expect(chip.statement).toBe('4 groups, 10 tasks; 2 not grouped')
  })

  test('is the same whether the rest is dimmed or hidden, since the lens shows which', () => {
    const { chip } = chipOf('show_groups', { surface: 'tasks', title: 'Groups', groups, rest: 'hide' })
    expect(chip.statement).toBe('4 groups, 10 tasks; 2 not grouped')
  })

  test('says one group and one task in the singular, and none left out as 0 not grouped', () => {
    const one = chipOf('show_groups', { surface: 'tasks', title: 'g', groups: [area('quantities')] }).chip
    expect(one.statement).toBe('1 group, 2 tasks; 10 not grouped')
    const all = [{ name: 'all', ids: LARDER_TASKS.map((each) => each.key), reason: 'r' }]
    expect(chipOf('show_groups', { surface: 'tasks', title: 'g', groups: all }).chip.statement).toBe(
      '1 group, 12 tasks; 0 not grouped',
    )
  })

  test('counts the tasks left out over the view, as the lens\'s Not grouped column does', () => {
    const store = createUiStore()
    const view = LARDER_TASKS.slice(0, 4)
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS, view) })
    const args = { surface: 'tasks', title: 'g', groups: [{ name: 'g', ids: [view[0]!.key, view[1]!.key], reason: 'r' }] }
    const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'show_groups', arguments: args } }
    answerToolCall(store, { caller: 'external', message }, { tasks: LARDER_TASKS, at: AT })
    expect(store.get().chips.at(-1)?.statement).toBe('1 group, 2 tasks; 2 not grouped')
  })
})

describe('Close the lens', () => {
  test('is a button, in the style of the chip\'s other buttons', () => {
    const html = drawn(lensChip())
    expect(html).toMatch(/<button[^>]*>Close the lens<\/button>/)
    expect(buttonClass(html, 'Close the lens')).toBe(buttonClass(html, 'Undo the view'))
  })

  test('and Clear the marks, which ends the same way, is drawn as the same button', () => {
    const { chip } = chipOf('highlight', { surface: 'tasks', ids: [larder(1)] })
    const html = drawn(chip)
    expect(buttonClass(html, 'Clear the marks')).toBe(buttonClass(html, 'Undo the view'))
  })
})

describe('the chip of a view, once it is saved', () => {
  test('still offers Undo, beside the name it was saved as', () => {
    const { chip } = chipOf('set_view', { surface: 'tasks', title: 'x', filter: { epic: [LARDER_EPIC] } })
    const html = drawn(chip, { saved: 'Ready tasks' })
    expect(html).toContain('>Undo the view<')
    expect(html).toContain('Saved as a view: Ready tasks')
    expect(html).not.toContain('Undo ended')
  })
})

describe('the chip of a lens', () => {
  test('offers Save snapshot and Close the lens, and never Save as a view or Keep', () => {
    const html = drawn(lensChip())
    expect(html).toContain('Save snapshot…')
    expect(html).toContain('Close the lens')
    expect(html).toContain('>Undo the view<')
    expect(html).not.toContain('Save as a view')
    expect(html).not.toContain('>Keep the view<')
    expect(html).not.toContain('Clear the marks')
  })

  test('says what name it was saved under, and then offers no second save', () => {
    const html = drawn(lensChip(), { saved: 'Pantry groups' })
    expect(html).toContain('Saved as a snapshot: Pantry groups')
    expect(html).not.toContain('Save snapshot…')
  })

  test('names every group with its reason, as text, marked as the agent\'s (S6: on the board and in the chip)', () => {
    const html = drawn(lensChip())
    for (const group of GROUPS) {
      expect(html).toContain(group.name)
      expect(html).toContain(group.reason)
    }
    expect(html).toContain('The agent&#x27;s words, unverified')
  })

  test('the groups and reasons are text, never markup', () => {
    const { chip } = chipOf('show_groups', {
      surface: 'tasks',
      title: 't',
      groups: [{ name: '<i>g</i>', ids: [larder(1)], reason: '<script>1</script>' }],
    })
    const html = drawn(chip)
    expect(html).not.toContain('<i>g</i>')
    expect(html).not.toContain('<script>')
    expect(html).toContain('&lt;script&gt;1&lt;/script&gt;')
  })
})

describe('the other chips', () => {
  test('a view chip offers Save as a view and Keep, and no Save snapshot or Close the lens', () => {
    const { chip } = chipOf('set_view', { surface: 'tasks', title: 'x', filter: { epic: [LARDER_EPIC] } })
    const html = drawn(chip)
    expect(html).toContain('Save as a view…')
    expect(html).toContain('>Keep the view<')
    expect(html).not.toContain('Save snapshot')
    expect(html).not.toContain('Close the lens')
  })

  test('a chip of marked tasks offers Clear the marks, and nothing to save', () => {
    const { chip } = chipOf('highlight', { surface: 'tasks', ids: [larder(1)] })
    const html = drawn(chip)
    expect(html).toContain('Clear the marks')
    expect(html).not.toContain('Save snapshot')
    expect(html).not.toContain('Save as a view')
    expect(html).not.toContain('>Keep the view<')
  })
})

describe('the chip of a snapshot opened again', () => {
  const lens: Lens = {
    title: 'Same-file groups',
    groups: GROUPS,
    rest: 'dim',
    source: { kind: 'agent', agent: 'claude-haiku', model: 'haiku' },
    at: AT,
  }
  const opened = () => {
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
    store.dispatch({ type: 'user/snapshot_opened', name: 'Pantry groups', lens, savedAt: '2026-11-25T11:30:00Z' })
    return shownChip(store.get())!
  }

  test('has the word Snapshot, the name, when it was saved, and that it does not follow the tasks', () => {
    const html = drawn(opened(), { undo: false })
    expect(html).toContain('>Snapshot<')
    expect(html).toContain('Snapshot “Pantry groups”, saved at')
    expect(html).toContain(
      'It does not follow the tasks: each card sits where the agent put it and shows its state now.',
    )
  })

  test('offers Close the lens only: no Undo, no Undo ended, no second Save snapshot, no flag about reads', () => {
    const html = drawn(opened(), { undo: false })
    expect(html).toContain('Close the lens')
    expect(html).not.toContain('>Undo the view<')
    expect(html).not.toContain('Undo ended')
    expect(html).not.toContain('Save snapshot')
    expect(html).not.toContain('role="note"')
  })

  test('says who made the lens and when, and still marks the agent\'s words', () => {
    const html = drawn(opened(), { undo: false })
    expect(html).toContain('claude-haiku (haiku)')
    expect(html).toContain('made at')
    expect(html).toContain('The agent&#x27;s words, unverified')
    expect(html).toContain('both parse amounts')
  })
})

describe('the Save snapshot form', () => {
  const lens = lensChip().lens!
  const form = (names: readonly string[] = [], title = 'Same-file groups') =>
    renderToString(<SnapshotForm lens={lens} title={title} names={names} onSave={async () => {}} />)

  test('has the mock\'s words: a Name with the title, what a snapshot keeps, and that it is never a view', () => {
    const html = form()
    expect(html).toContain('>Name<')
    expect(html).toContain('value="Same-file groups"')
    expect(html).toContain('A snapshot keeps these 2 groups and the agent&#x27;s reasons as they are now.')
    expect(html).toContain('a task that changes stays where the agent put it')
    expect(html).toContain('It is yours only, kept in this board&#x27;s data folder, and it is never a view.')
    expect(html).toContain('It lists in the view menu.')
    expect(html).toContain('>Save snapshot<')
  })

  test('a name already a snapshot of yours says it will be replaced', () => {
    const html = form(['Same-file groups'])
    expect(html).toContain('Same-file groups is already your snapshot. Replace it with this lens.')
    expect(html).toContain('>Replace Same-file groups<')
  })

  test('a title that is not a file name is made one in the box, so Save works at once', () => {
    expect(suggestedSnapshotName('Which tasks touch src/parse/?')).toBe('Which tasks touch src-parse-?')
    expect(suggestedSnapshotName('..hidden')).toBe('hidden')
    expect(suggestedSnapshotName('x'.repeat(100))).toHaveLength(64)
    expect(suggestedSnapshotName('')).toBe('Lens')
    expect(form([], 'a/b').includes('value="a-b"')).toBe(true)
  })

  test('a name that is not a file name is refused in plain words where it is typed, and Save is off', () => {
    const html = renderToString(<SnapshotForm lens={lens} title="x" names={[]} initial="a/b" onSave={async () => {}} />)
    expect(html).toContain('has a `/`')
    expect(html).toMatch(/<button[^>]*disabled=""[^>]*>Save snapshot<\/button>/)
  })
})
