import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { AskBox } from '../src/ask/AskBox.tsx'
import { AskButton } from '../src/ask/AskButton.tsx'
import { AskChip } from '../src/ask/AskChip.tsx'
import { DescribeBox } from '../src/ask/DescribeBox.tsx'
import { initialAsk } from '../src/ask/model.ts'
import { LitLine } from '../src/epics/LitLine.tsx'
import { ViewPickerBody } from '../src/field/ViewPicker.tsx'
import type { SnapshotEntry } from '../src/field/snapshots.ts'
import { type UiStore, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import type { Chip } from '../src/ui/state.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'
import { type MiniEl, parse } from './support/mini-dom.ts'

// Every button names a verb and a noun (ts-0307-pf; note 103 of the board mock): "Copy the command", not "Copy".
// Cancel, Close and Retry are the exceptions, since the dialog or the failed step is the noun. A one-word noun that
// names a choice or a heading that folds is kept too (a layout, Settings, a part of a drawer). A button named by data
// (a card, an epic, a path step, a file) is not an app word. This draws what a render shows and reads each button's
// accessible name, which is its `aria-label` or its text. What a click does is in the specs of each part, and the
// whole Field is read in `browser/fake-field.spec.ts`.

const noop = () => {}
const AT = '2026-11-25T10:15:00Z'
const EXEMPT = ['Cancel', 'Close', 'Retry']

const walk = (el: MiniEl): MiniEl[] => [el, ...el.nodes.flatMap((node) => (typeof node === 'string' ? [] : walk(node)))]
const textOf = (el: MiniEl): string =>
  el.nodes.map((node) => (typeof node === 'string' ? node : textOf(node))).join('')

/** The accessible name of each button in the markup, in order. */
function buttons(html: string): string[] {
  return walk(parse(html))
    .filter((el) => el.tag === 'button')
    .map((el) => (el.attrs['aria-label'] ?? textOf(el)).trim().replace(/\s+/g, ' '))
}

/** The names that are one word and not an exception: the ones that are wrong. */
const oneWord = (html: string) => buttons(html).filter((name) => !name.includes(' ') && !EXEMPT.includes(name))

function chipOf(name: string, args: unknown): Chip {
  const store: UiStore = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
  store.dispatch({ type: 'user/field_scoped', scope: 'b-larder\n' })
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
  const ask = (id: string) => (id === 'ask-1' ? { agent: 'claude-haiku', model: 'haiku' } : null)
  answerToolCall(store, { caller: 'ask-1', message }, { tasks: LARDER_TASKS, at: AT, ask })
  return store.get().chips.at(-1)!
}

const chipHtml = (chip: Chip) =>
  renderToString(
    <AskChip
      chip={chip}
      run={null}
      undo
      saved={null}
      count={null}
      base={undefined}
      views={[]}
      snapshots={[]}
      onUndo={noop}
      onSave={async () => {}}
      onSaveSnapshot={async () => {}}
      onKeep={noop}
      onClose={noop}
    />,
  )

describe('the buttons of the ask', () => {
  test('the Ask button says Ask an agent', () => {
    const html = renderToString(
      <AskButton state={initialAsk()} onOpen={noop} onClose={noop} onAsk={noop} onCancel={noop} onOpenAgents={noop} />,
    )
    expect(buttons(html)).toEqual(['Ask an agent'])
  })

  test('the box has Ask the agent and Try an example', () => {
    const html = renderToString(
      <AskBox state={initialAsk()} onAsk={noop} onCancel={noop} onOpenAgents={noop} now={0} />,
    )
    expect(buttons(html)).toEqual(['Ask the agent', 'Try an example'])
  })

  test('the Describe box has Show the tasks and Try an example', () => {
    const html = renderToString(<DescribeBox state={initialAsk()} onDescribe={noop} onCancel={noop} />)
    expect(buttons(html)).toEqual(['Show the tasks', 'Try an example'])
  })

  test('a view chip has Undo the view, Save as a view… and Keep the view', () => {
    const chip = chipOf('set_view', { surface: 'field', title: 'x', filter: { epic: [LARDER_EPIC] } })
    expect(buttons(chipHtml(chip))).toEqual(['Undo the view', 'Save as a view…', 'Keep the view'])
  })

  test('a lens chip has Undo the view, Save snapshot… and Close the lens', () => {
    const groups = [{ name: 'Data file', ids: [larder(11), larder(12)], reason: 'both change saving' }]
    const chip = chipOf('show_groups', { surface: 'field', title: 't', groups })
    expect(buttons(chipHtml(chip))).toEqual(['Undo the view', 'Save snapshot…', 'Close the lens'])
  })

  test('a chip of marked tasks has Undo the view and Clear the marks', () => {
    const chip = chipOf('highlight', { surface: 'field', ids: [larder(1)] })
    expect(buttons(chipHtml(chip))).toEqual(['Undo the view', 'Clear the marks'])
  })

  test('none of them is one word', () => {
    const chip = chipOf('set_view', { surface: 'field', title: 'x', filter: { epic: [LARDER_EPIC] } })
    expect(oneWord(chipHtml(chip))).toEqual([])
  })
})

describe('the buttons of the epics and the snapshots', () => {
  test('the lit line has Open the epic and Clear the epic', () => {
    const html = renderToString(
      <LitLine title="The Field" words="5 cards lit" drawerOpen={false} onOpen={noop} onClear={noop} />,
    )
    expect(buttons(html)).toEqual(['Open the epic', 'Clear the epic'])
  })

  test('a snapshot of the view menu is deleted by a button that names it', () => {
    const entry: SnapshotEntry = {
      name: 'Related code',
      saved_at_ms: Date.parse('2026-11-28T10:44:00Z'),
      source: { kind: 'external' },
      groups: 1,
      tasks: 1,
    }
    const html = renderToString(
      <ViewPickerBody
        boardName="Larder"
        views={[]}
        view={null}
        onChoose={noop}
        snapshots={[entry]}
        onOpenSnapshot={noop}
        onDeleteSnapshot={async () => {}}
      />,
    )
    expect(buttons(html)).toContain('Delete the snapshot Related code')
    expect(oneWord(html)).toEqual([])
  })
})
