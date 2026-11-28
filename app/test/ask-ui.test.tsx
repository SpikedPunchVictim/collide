import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { AskBox, EXAMPLES } from '../src/ask/AskBox.tsx'
import { AskButton } from '../src/ask/AskButton.tsx'
import { AskChip } from '../src/ask/AskChip.tsx'
import { type AskAction, type AskState, askReducer, initialAsk } from '../src/ask/model.ts'
import { type UiStore, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import type { Chip } from '../src/ui/state.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'

// The ask box and the chip, drawn (ts-0203-xn; 0.11, The ask box and Chips; notes 47, 49, 50, 52 and 53). Clicks
// and the popover need Chrome: `browser/fake-ask.spec.ts` drives them over a fake owner. The S6 prototype's "agent
// chips" tests (sp-0009-bb, `test/agent-ui.test.tsx`) are ported here and there: a Field sort in place of S6's Tracks
// sort.

const noop = () => {}
const AT = '2026-11-25T10:15:00Z'
const AGENT_LABEL = 'claude-haiku (Claude Code, haiku)'

const START: AskAction = {
  type: 'ask/started',
  id: 'ask-1',
  request: 'show the larder',
  agentId: 'claude-haiku',
  model: 'haiku',
  agent: AGENT_LABEL,
  at: 1_000,
}
const go = (...actions: AskAction[]): AskState => actions.reduce(askReducer, initialAsk())
const failed = (type: 'cancelled' | 'lost' = 'cancelled'): AskAction => ({
  type: 'ask/ended',
  id: 'ask-1',
  outcome: { end: { type }, cost: { type: 'not_reported' }, quality: 'unreported' },
  at: 5_000,
})
const said = (text: string): AskAction => ({
  type: 'ask/event',
  id: 'ask-1',
  event: { type: 'message', text },
  at: 2_000,
})
const FINISHED = { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' } as const
const answered = (text: string, chip: string | null): AskAction => ({
  type: 'ask/answered',
  id: 'ask-1',
  text,
  chip,
  at: 3_400,
})

const box = (state: AskState) => renderToString(<AskBox state={state} onAsk={noop} onCancel={noop} />)

describe('the box', () => {
  test('names the agent the settings pick, says what it can do, and has no picker', () => {
    const html = box({ ...go(START, failed()), agent: AGENT_LABEL })
    expect(html).toContain(AGENT_LABEL)
    expect(html).toContain('It can read and search this board&#x27;s folder; it cannot write or run commands.')
    expect(html).toContain('each ask starts fresh')
    expect(html).not.toContain('<select')
    expect(html).not.toContain('role="combobox"')
  })

  test('offers the examples as buttons, and an input for the request', () => {
    const html = box(initialAsk())
    expect(html).toContain('aria-label="Ask an agent"')
    expect(html).toContain('placeholder="Ask for groups, marks or a view of this board"')
    for (const example of EXAMPLES) expect(html).toContain(example.replace("'", '&#x27;'))
    expect(html).toContain('Describe what to show, on the Field, only writes filters.')
  })

  test('while an ask runs: one line for each call, the agent named as working, Cancel, and no input', () => {
    const calls = [answered('query tasks: 12 rows', null), answered('show_groups: 4 groups, 11 tasks', 'chip-1')]
    const html = box(go(START, ...calls))
    expect(html).toContain('aria-label="What the agent did"')
    expect(html).toContain('query tasks: 12 rows')
    expect(html).toContain('show_groups: 4 groups, 11 tasks')
    expect(html).toContain('2.4 s')
    expect(html).toContain('claude-haiku is working')
    expect(html).toContain('>Cancel<')
    expect(html).toMatch(/<input[^>]*disabled/)
    expect(html).not.toContain('Try')
  })

  test('after a failure: its text with the box open, the agent words marked unverified, and the examples again', () => {
    const state = go(
      START,
      answered('query tasks: 12 rows', null),
      said('There is nothing to show on the board for this.'),
      { type: 'ask/ended', id: 'ask-1', outcome: FINISHED, at: 5_000 },
    )
    const html = box(state)
    expect(html).toContain('role="status"')
    expect(html).toContain('the agent finished without changing the screen (1 tool call, none changed anything)')
    expect(html).toContain('The agent&#x27;s words, unverified')
    expect(html).toContain('There is nothing to show on the board for this.')
    expect(html).toContain('Try')
    expect(html).not.toContain('keeps its chip')
  })

  test('a failure after a change says that the change keeps its chip and its Undo', () => {
    const html = box(go(START, answered('set_view: field x', 'chip-1'), failed()))
    expect(html).toContain('cancelled')
    expect(html).toContain('The change it made before this keeps its chip and its Undo.')
  })

  test('a refusal before launch shows its text and none of an earlier ask', () => {
    const earlier = go(START, answered('set_view: field x', 'chip-1'), said('Old words.'), {
      type: 'ask/ended',
      id: 'ask-1',
      outcome: FINISHED,
      at: 4_000,
    })
    const text = 'claude was not found on PATH'
    const html = box(askReducer(earlier, { type: 'ask/refused', request: 'again', text }))
    expect(html).toContain('claude was not found on PATH')
    expect(html).not.toContain('Old words.')
    expect(html).not.toContain('keeps its chip')
    expect(html).toContain('value="again"')
  })

  test('the agent words are text: markup and markdown in them are not drawn', () => {
    const words = '<script>alert(1)</script> **bold** [link](http://example.invalid) <img src=x>'
    const html = box(go(START, said(words), failed()))
    expect(html).not.toContain('<script>')
    expect(html).not.toContain('<img')
    expect(html).toContain('&lt;script&gt;alert(1)&lt;/script&gt; **bold** [link](http://example.invalid)')
    expect(html).toContain('&lt;img src=x&gt;')
    expect(html).not.toContain('<strong>')
    expect(html).not.toContain('href="http://example.invalid')
  })
})

describe('the button', () => {
  const button = (state: AskState) =>
    renderToString(<AskButton state={state} onOpen={noop} onClose={noop} onAsk={noop} onCancel={noop} />)

  test('says Ask, and Asking… with a live dot while an ask runs', () => {
    expect(button(initialAsk())).toContain('>Ask<')
    const running = button(go(START))
    expect(running).toContain('Asking…')
    expect(running).not.toContain('>Ask<')
  })

  test('has a red dot when the last ask failed while the box was shut, and not otherwise', () => {
    const dot = 'title="The last ask failed"'
    expect(button(go(START, failed()))).toContain(dot)
    expect(button(go({ type: 'ask/opened' }, START, failed()))).not.toContain(dot)
    expect(button(initialAsk())).not.toContain(dot)
  })
})

// A window and the chip a call leaves in it.
function chipOf(name: string, args: unknown, caller = 'ask-1'): { store: UiStore; chip: Chip } {
  const store = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
  store.dispatch({ type: 'user/field_scoped', scope: 'b-larder\n' })
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
  const ask = (id: string) => (id === 'ask-1' ? { agent: 'claude-haiku', model: 'haiku' } : null)
  answerToolCall(store, { caller, message }, { tasks: LARDER_TASKS, at: AT, ask })
  return { store, chip: store.get().chips.at(-1)! }
}

const GROUPS = [{ name: 'Data file', ids: [larder(11), larder(12)], reason: 'both change saving' }]

interface Over {
  undo?: boolean
  saved?: string | null
  count?: string | null
}

function drawn(chip: Chip, run: ReturnType<typeof go>['runs'][number] | null, over: Over = {}) {
  return renderToString(
    <AskChip
      chip={chip}
      run={run}
      undo={over.undo ?? true}
      saved={over.saved ?? null}
      count={over.count ?? null}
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
}

describe('the chip', () => {
  const ranState = (...extra: AskAction[]) =>
    go(START, answered('x', 'chip-1'), said('Grouped by the code they touch.'), ...extra, {
      type: 'ask/ended',
      id: 'ask-1',
      outcome: {
        end: { type: 'finished' },
        cost: { type: 'reported', cost: { amount: 0.006, currency: 'USD' } },
        quality: 'exact',
      },
      at: 22_400,
    })

  test('a Field sort shows a chip with its expression and the statement of what changed, and Undo (S6)', () => {
    const { chip } = chipOf('set_view', {
      surface: 'field',
      title: 'Longest names first',
      filter: { epic: [LARDER_EPIC] },
      sort: { by: 'title', dir: 'desc' },
    })
    const html = drawn(chip, ranState().runs[0]!, { count: '12 of 12 tasks' })
    expect(html).toContain('aria-label="What the ask changed"')
    expect(html).toContain('>View<')
    expect(html).toContain(chip.statement.replace(/"/g, '&quot;'))
    expect(html).toContain('12 of 12 tasks')
    expect(html).toContain('&quot;plan:ep-001-lr&quot; in collections')
    expect(html).toContain('>Undo<')
  })

  test('puts the agent title and words after Collide statement, marked unverified, with who and cost', () => {
    const { chip } = chipOf('show_groups', { surface: 'field', title: 'Same-file groups', groups: GROUPS })
    const run = { ...ranState().runs[0]!, reads: 2 }
    const html = drawn(chip, run)
    expect(html.indexOf(chip.statement)).toBeLessThan(html.indexOf('Same-file groups'))
    expect(html).toContain('The agent&#x27;s words, unverified')
    expect(html).toContain('<b>Same-file groups</b>')
    expect(html).toContain('Grouped by the code they touch.')
    expect(html).toContain('claude-haiku (haiku)')
    expect(html).toContain('“show the larder”')
    expect(html).toContain('21.4 s')
    expect(html).toContain('$0.006')
    expect(html).toContain('2 files read')
  })

  test('the title and the reason are the agent words as text, never markup', () => {
    const { chip } = chipOf('show_groups', {
      surface: 'field',
      title: '<b>bold</b> **x**',
      groups: [{ name: 'g', ids: [larder(1)], reason: '<script>1</script>' }],
    })
    const html = drawn(chip, ranState().runs[0]!)
    expect(html).toContain('&lt;b&gt;bold&lt;/b&gt; **x**')
    expect(html).not.toContain('<b>bold</b>')
    expect(html).not.toContain('<script>')
  })

  test('says Undo ended when a person changed the view, and the chip stays', () => {
    const { chip } = chipOf('set_view', { surface: 'field', title: 'x', filter: { status: ['ready'] } })
    const html = drawn(chip, ranState().runs[0]!, { undo: false })
    expect(html).not.toContain('>Undo<')
    expect(html).toContain('Undo ended: you changed the view')
  })

  test('a view chip offers Save as a view, and then says the name it was saved as', () => {
    const { chip } = chipOf('set_view', { surface: 'field', title: 'x', filter: { status: ['ready'] } })
    expect(drawn(chip, ranState().runs[0]!)).toContain('Save as a view…')
    const saved = drawn(chip, ranState().runs[0]!, { saved: 'Ready tasks' })
    expect(saved).toContain('Saved as a view: Ready tasks')
    expect(saved).not.toContain('Save as a view…')
  })

  test('a lens and marked tasks have no Save as a view', () => {
    const lens = chipOf('show_groups', { surface: 'field', title: 'g', groups: GROUPS }).chip
    const marked = chipOf('highlight', { surface: 'field', ids: [larder(1)] }).chip
    expect(drawn(lens, ranState().runs[0]!)).not.toContain('Save as a view')
    expect(drawn(marked, ranState().runs[0]!)).not.toContain('Save as a view')
  })

  test('marked tasks say that nothing is hidden, with the Marked badge', () => {
    const { chip } = chipOf('highlight', { surface: 'field', ids: [larder(1), larder(2)], title: 'Start here' })
    const html = drawn(chip, ranState().runs[0]!)
    expect(html).toContain('>Marked<')
    expect(html).toContain('nothing is hidden')
  })

  test('a lens made with no read carries the flag in amber, and one made after a read does not', () => {
    const { chip } = chipOf('show_groups', { surface: 'field', title: 'g', groups: GROUPS })
    const none = drawn(chip, ranState().runs[0]!)
    expect(none).toContain('No files were read in this ask.')
    expect(none).toContain('These groups come from task text alone.')
    expect(none).toContain('role="note"')
    expect(none).toContain('border-waiting')
    const read = drawn(chip, { ...ranState().runs[0]!, reads: 1 })
    expect(read).not.toContain('No files were read in this ask.')
  })

  test('a chip of an external client says its reads are not visible, and names no ask', () => {
    const { chip } = chipOf('show_groups', { surface: 'field', title: 'Theirs', groups: GROUPS }, 'external')
    const html = drawn(chip, null)
    expect(html).toContain('external client')
    expect(html).toContain("This client&#x27;s reads are not visible to Collide.")
    expect(html).toContain('its reads are not visible')
    expect(html).not.toContain('“')
  })
})
