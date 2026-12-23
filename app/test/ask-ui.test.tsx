import type { ReactElement, ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { AskBox, ConfinementWarning, EXAMPLES } from '../src/ask/AskBox.tsx'
import { AskButton } from '../src/ask/AskButton.tsx'
import { AskChip } from '../src/ask/AskChip.tsx'
import { type AskAction, type AskState, askReducer, initialAsk } from '../src/ask/model.ts'
import { type UiStore, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import type { Chip } from '../src/ui/state.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'

// The ask box and the chip, drawn (ts-0203-xn; 0.11, The ask box and Chips; notes 47, 49, 50, 52 and 53). Clicks
// and the popover need Chrome: `browser/fake-ask.spec.ts` drives them over a fake owner. The S6 prototype's "agent
// chips" tests (sp-0009-bb, `test/agent-ui.test.tsx`) are ported here and there: a Tasks sort in place of S6's Tracks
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

/** Sunday 29 November 2026, at noon. */
const NOW = new Date(2026, 10, 29, 12, 0).getTime()
const box = (state: AskState, onOpenAgents: () => void = noop) =>
  renderToString(<AskBox state={state} onAsk={noop} onCancel={noop} onOpenAgents={onOpenAgents} now={NOW} />)
/** An agent the box read as confined: the only one it says cannot write or run commands of. */
const CONFINED = { agent: 'claude-haiku', confinement: 'confined', acknowledgedOn: null } as const

describe('the box', () => {
  test('names the agent the settings pick, says what it can do, and has no picker', () => {
    const html = box({ ...go(START, failed()), agent: AGENT_LABEL, standing: CONFINED })
    expect(html).toContain(AGENT_LABEL)
    expect(html).toContain('It can read and search this board&#x27;s folder; it cannot write or run commands.')
    expect(html).toContain('each ask starts fresh')
    expect(html).not.toContain('<select')
    expect(html).not.toContain('role="combobox"')
  })

  test('offers a Try button with no example showing, and an input for the request', () => {
    const html = box(initialAsk())
    expect(html).toContain('aria-label="Ask an agent"')
    expect(html).toContain('placeholder="Ask for groups, marks or a view of this board"')
    expect(html).toContain('>Try an example<')
    // The examples are in the popover, which draws nothing until Try is pressed (`browser/fake-ask.spec.ts`).
    for (const example of EXAMPLES) expect(html).not.toContain(example.replace("'", '&#x27;'))
    expect(html).toContain('Describe what to show, on the Tasks page, only writes filters.')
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
    expect(html).not.toContain('>Try an example<')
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
    expect(html).toContain('>Try an example<')
    expect(html).not.toContain('keeps its chip')
  })

  test('a failure after a change says that the change keeps its chip and its Undo', () => {
    const html = box(go(START, answered('set_view: tasks x', 'chip-1'), failed()))
    expect(html).toContain('cancelled')
    expect(html).toContain('The change it made before this keeps its chip and its Undo.')
  })

  test('a refusal before launch shows its text and none of an earlier ask', () => {
    const earlier = go(START, answered('set_view: tasks x', 'chip-1'), said('Old words.'), {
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

  test('the agent words are markdown: a list, bold and code draw as such, and markup and links stay inert', () => {
    const words = '<script>alert(1)</script>\n\n**bold** [link](http://example.invalid) <img src=x>\n\n- one\n- `two`'
    const html = box(go(START, said(words), failed())).replaceAll('<!-- -->', '')
    expect(html).not.toContain('<script>')
    expect(html).not.toContain('<img')
    expect(html).toContain('&lt;script&gt;alert(1)&lt;/script&gt;')
    expect(html).toContain('&lt;img src=x&gt;')
    expect(html).toContain('<strong>bold</strong>')
    expect(html).toMatch(/<ul[^>]*>\s*<li[^>]*>one<\/li>\s*<li[^>]*><code[^>]*>two<\/code><\/li>/)
    expect(html).not.toContain('href="http://example.invalid')
    expect(html).not.toMatch(/<a[ >]/)
  })

  test('the badge comes before the words', () => {
    const html = box(go(START, said('Words **here**.'), failed()))
    expect(html.indexOf('The agent&#x27;s words, unverified')).toBeLessThan(html.indexOf('<strong>here</strong>'))
  })
})

describe('the standing warning while a withheld ask runs (ts-0210-mz)', () => {
  const WARNING = 'claude-haiku is not confined: its own settings let it write and run commands. You acknowledged this.'
  const withheld: AskAction = { type: 'ask/withheld', id: 'ask-1' }

  test('shows while the ask runs and takes the place of the claim that it cannot write', () => {
    const html = box({ ...go(START, withheld), agent: AGENT_LABEL })
    expect(html).toContain(WARNING)
    expect(html).not.toContain('it cannot write or run commands')
  })

  test('is not shown for an ask the daemon did not withhold', () => {
    const html = box({ ...go(START), agent: AGENT_LABEL, standing: CONFINED })
    expect(html).not.toContain('is not confined')
    expect(html).toContain('it cannot write or run commands')
  })

  test('is not shown once the ask has ended', () => {
    const html = box({ ...go(START, withheld, failed()), agent: AGENT_LABEL })
    expect(html).not.toContain('is not confined')
  })

  test('names the agent as plain text', () => {
    const hostile = go({ ...START, agentId: '<b>x</b>' }, withheld)
    const html = box({ ...hostile, agent: AGENT_LABEL })
    expect(html).toContain('&lt;b&gt;x&lt;/b&gt; is not confined')
  })
})

describe('the standing warning of an idle box (ts-0210-mz)', () => {
  const idle = (standing: AskState['standing']) => box({ ...go({ type: 'ask/opened' }), agent: AGENT_LABEL, standing })
  const SENTENCE = 'it cannot write or run commands'

  test('a red agent that was acknowledged is warned of, with the date, and the claim of confinement is dropped', () => {
    const html = idle({ agent: 'mine', confinement: 'red', acknowledgedOn: '2026-11-28' })
    expect(html).toContain(
      'mine is not confined: its own settings let it write and run commands. You acknowledged this Yesterday.',
    )
    expect(html).not.toContain(SENTENCE)
  })

  test('a red agent nobody acknowledged is warned of, and told to acknowledge it', () => {
    const html = idle({ agent: 'mine', confinement: 'red', acknowledgedOn: null })
    expect(html).toContain('mine is not confined: its own settings let it write and run commands.')
    expect(html).toContain('Acknowledge it in Agents before you ask.')
    expect(html).not.toContain(SENTENCE)
  })

  test('a confined agent keeps the sentence and has no warning', () => {
    const html = idle({ agent: 'mine', confinement: 'confined', acknowledgedOn: null })
    expect(html).toContain(SENTENCE)
    expect(html).not.toContain('is not confined')
  })

  test('an agent no test has looked at says its own settings decide, and claims nothing', () => {
    const html = idle({ agent: 'mine', confinement: 'unchecked', acknowledgedOn: null })
    expect(html).toContain('Its own settings decide what it can do without asking: Test shows it.')
    expect(html).not.toContain(SENTENCE)
    expect(html).not.toContain('is not confined')
  })

  test('an agent not read yet claims nothing either way', () => {
    expect(idle(null)).not.toContain(SENTENCE)
    expect(idle(null)).not.toContain('is not confined')
  })

  test('a usage that could not be read does not claim the agent is confined', () => {
    const html = idle({ agent: 'mine', confinement: 'unknown', acknowledgedOn: null })
    expect(html).toContain('Collide could not check whether mine is confined.')
    expect(html).not.toContain(SENTENCE)
  })

  test('during a withheld run warns with the date when it is known, and without it when it is not', () => {
    const withheld: AskAction = { type: 'ask/withheld', id: 'ask-1' }
    const known = { agent: 'claude-haiku', confinement: 'red', acknowledgedOn: '2026-11-28' } as const
    const during = go(START, withheld)
    expect(box({ ...during, agent: AGENT_LABEL, standing: known })).toContain('You acknowledged this Yesterday.')
    expect(box({ ...during, agent: AGENT_LABEL, standing: null })).toContain('You acknowledged this.')
    const other = { ...known, agent: 'other' }
    expect(box({ ...during, agent: AGENT_LABEL, standing: other })).toContain('You acknowledged this.')
  })

  test('a red agent is warned of once, not twice, while its ask runs', () => {
    const withheld: AskAction = { type: 'ask/withheld', id: 'ask-1' }
    const standing = { agent: 'claude-haiku', confinement: 'red', acknowledgedOn: '2026-11-28' } as const
    const html = box({ ...go(START, withheld), agent: AGENT_LABEL, standing })
    expect(html.match(/is not confined: its own settings/g)).toHaveLength(1)
  })

  test('names the agent as plain text', () => {
    const html = idle({ agent: '<b>x</b>', confinement: 'red', acknowledgedOn: null })
    expect(html).toContain('&lt;b&gt;x&lt;/b&gt; is not confined')
  })
})

describe('the button', () => {
  const button = (state: AskState) =>
    renderToString(
      <AskButton state={state} onOpen={noop} onClose={noop} onAsk={noop} onCancel={noop} onOpenAgents={noop} />,
    )

  test('says Ask, and Asking… with a live dot while an ask runs', () => {
    expect(button(initialAsk())).toContain('>Ask an agent<')
    const running = button(go(START))
    expect(running).toContain('Asking…')
    expect(running).not.toContain('>Ask an agent<')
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
  store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\n' })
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

/** The markup with the marks React puts between two texts taken out, so markup is matched as it reads. */
function drawn(chip: Chip, run: ReturnType<typeof go>['runs'][number] | null, over: Over = {}) {
  const html = renderToString(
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
  return html.replaceAll('<!-- -->', '')
}

/** What the agent wrote on the chip: from its badge to the line of who asked, which leaves the expression's `<pre>`. */
const agentPart = (html: string) =>
  html.slice(html.indexOf('The agent&#x27;s words'), html.indexOf('<div class="text-xs text-muted-foreground">'))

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

  test('a Tasks sort shows a chip with its expression and the statement of what changed, and Undo (S6)', () => {
    const { chip } = chipOf('set_view', {
      surface: 'tasks',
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
    expect(html).toContain('>Undo the view<')
  })

  test('puts the agent title and words after Collide statement, marked unverified, with who and cost', () => {
    const { chip } = chipOf('show_groups', { surface: 'tasks', title: 'Same-file groups', groups: GROUPS })
    const run = { ...ranState().runs[0]!, reads: 2 }
    const html = drawn(chip, run)
    expect(html.indexOf(chip.statement)).toBeLessThan(html.indexOf('Same-file groups'))
    expect(html).toContain('The agent&#x27;s words, unverified')
    expect(html).toMatch(/<b><span[^>]*>Same-file groups<\/span><\/b>/)
    expect(html).toContain('Grouped by the code they touch.')
    expect(html).toContain('claude-haiku (haiku)')
    expect(html).toContain('“show the larder”')
    expect(html).toContain('21.4 s')
    expect(html).toContain('$0.006')
    expect(html).toContain('2 files read')
  })

  test('the title and the reason are the agent words: inline markdown draws, and markup stays text', () => {
    const { chip } = chipOf('show_groups', {
      surface: 'tasks',
      title: '<b>bold</b> **x**',
      groups: [{ name: 'g', ids: [larder(1)], reason: '<script>1</script>' }],
    })
    const html = drawn(chip, ranState().runs[0]!)
    expect(html).toContain('&lt;b&gt;bold&lt;/b&gt; <strong>x</strong>')
    expect(html).not.toContain('<b>bold</b>')
    expect(html).not.toContain('<script>')
  })

  test('the title, the reason and a group show bold and code inline, and never break onto a block', () => {
    const view = chipOf('set_view', {
      surface: 'tasks',
      title: 'Same **file** in `parse.rs`',
      reason: 'because *both* use `save`',
      filter: { status: ['ready'] },
    }).chip
    const html = drawn(view, { ...ranState().runs[0]!, words: '' })
    expect(html).toMatch(/<b><span[^>]*>Same <strong>file<\/strong> in <code[^>]*>parse.rs<\/code><\/span><\/b>/)
    expect(html).toMatch(/<em>both<\/em> use <code[^>]*>save<\/code>/)
    const lens = chipOf('show_groups', {
      surface: 'tasks',
      title: 'x',
      groups: [{ name: '**Data** `file`', ids: [larder(1)], reason: 'see `a.rs` and **b**' }],
    }).chip
    const lensHtml = drawn(lens, { ...ranState().runs[0]!, words: '' })
    expect(lensHtml).toMatch(/<li><b><span[^>]*><strong>Data<\/strong> <code[^>]*>file<\/code><\/span><\/b>/)
    expect(lensHtml).toMatch(/see <code[^>]*>a.rs<\/code> and <strong>b<\/strong>/)
    expect(agentPart(html) + agentPart(lensHtml)).not.toMatch(/<p[ >]|<h4|<pre/)
  })

  test('a heading or a list mark in the title, the reason or a group stays one line of text', () => {
    const view = chipOf('set_view', {
      surface: 'tasks',
      title: '# Big title',
      reason: '- an item',
      filter: { status: ['ready'] },
    }).chip
    const html = drawn(view, { ...ranState().runs[0]!, words: '' })
    expect(html).toContain('Big title')
    expect(html).toContain('an item')
    expect(agentPart(html)).not.toMatch(/<h[1-6]|<ul|<ol|<li|<p[ >]|<pre/)
    const lens = chipOf('show_groups', {
      surface: 'tasks',
      title: 'x',
      groups: [{ name: '## Name', ids: [larder(1)], reason: '1. first' }],
    }).chip
    const lensHtml = drawn(lens, { ...ranState().runs[0]!, words: '' })
    expect(lensHtml).toContain('Name')
    expect(lensHtml).toContain('first')
    expect(agentPart(lensHtml)).not.toMatch(/<h[1-6]|<ol|<p[ >]|<pre/)
    expect(lensHtml.match(/<li/g)).toHaveLength(1)
  })

  test('the closing words draw as a list, code and bold, and raw markup in them shows as text', () => {
    const { chip } = chipOf('show_groups', { surface: 'tasks', title: 'Same-file groups', groups: GROUPS })
    const run = { ...ranState().runs[0]!, words: 'Found **two** groups:\n\n- `a.rs`\n- <b>b</b>' }
    const html = drawn(chip, run).replaceAll('<!-- -->', '')
    expect(html).toContain('<strong>two</strong>')
    expect(html).toMatch(/<ul[^>]*>\s*<li[^>]*><code[^>]*>a.rs<\/code><\/li>\s*<li[^>]*>&lt;b&gt;b&lt;\/b&gt;<\/li>/)
    expect(html).not.toContain('<b>b</b>')
  })

  test('says Undo ended when a person changed the view, and the chip stays', () => {
    const { chip } = chipOf('set_view', { surface: 'tasks', title: 'x', filter: { status: ['ready'] } })
    const html = drawn(chip, ranState().runs[0]!, { undo: false })
    expect(html).not.toContain('>Undo the view<')
    expect(html).toContain('Undo ended: you changed the view')
  })

  test('a view chip offers Save as a view, and then says the name it was saved as', () => {
    const { chip } = chipOf('set_view', { surface: 'tasks', title: 'x', filter: { status: ['ready'] } })
    expect(drawn(chip, ranState().runs[0]!)).toContain('Save as a view…')
    const saved = drawn(chip, ranState().runs[0]!, { saved: 'Ready tasks' })
    expect(saved).toContain('Saved as a view: Ready tasks')
    expect(saved).not.toContain('Save as a view…')
  })

  test('a lens and marked tasks have no Save as a view', () => {
    const lens = chipOf('show_groups', { surface: 'tasks', title: 'g', groups: GROUPS }).chip
    const marked = chipOf('highlight', { surface: 'tasks', ids: [larder(1)] }).chip
    expect(drawn(lens, ranState().runs[0]!)).not.toContain('Save as a view')
    expect(drawn(marked, ranState().runs[0]!)).not.toContain('Save as a view')
  })

  test('marked tasks say that nothing is hidden, with the Marked badge', () => {
    const { chip } = chipOf('highlight', { surface: 'tasks', ids: [larder(1), larder(2)], title: 'Start here' })
    const html = drawn(chip, ranState().runs[0]!)
    expect(html).toContain('>Marked<')
    expect(html).toContain('nothing is hidden')
  })

  test('a lens made with no read carries the flag in amber, and one made after a read does not', () => {
    const { chip } = chipOf('show_groups', { surface: 'tasks', title: 'g', groups: GROUPS })
    const none = drawn(chip, ranState().runs[0]!)
    expect(none).toContain('No files were read in this ask.')
    expect(none).toContain('These groups come from task text alone.')
    expect(none).toContain('role="note"')
    expect(none).toContain('data-tone="warning"')
    expect(none).toContain('border-warning-edge')
    const read = drawn(chip, { ...ranState().runs[0]!, reads: 1 })
    expect(read).not.toContain('No files were read in this ask.')
  })

  test('a chip of an external client says its reads are not visible, and names no ask', () => {
    const { chip } = chipOf('show_groups', { surface: 'tasks', title: 'Theirs', groups: GROUPS }, 'external')
    const html = drawn(chip, null)
    expect(html).toContain('external client')
    expect(html).toContain("This client&#x27;s reads are not visible to Collide.")
    expect(html).toContain('its reads are not visible')
    expect(html).not.toContain('“')
  })
})

describe('the button that opens the agents beside the warning (ts-0286-mn)', () => {
  const BUTTON = />Open the agents…<\/button>/
  const withheld: AskAction = { type: 'ask/withheld', id: 'ask-1' }
  const idle = (standing: AskState['standing']) => box({ ...go({ type: 'ask/opened' }), agent: AGENT_LABEL, standing })

  test('is drawn with the refusal of a red agent nobody acknowledged', () => {
    expect(idle({ agent: 'mine', confinement: 'red', acknowledgedOn: null })).toMatch(BUTTON)
  })

  test('is drawn with the standing warning of an acknowledged red agent', () => {
    expect(idle({ agent: 'mine', confinement: 'red', acknowledgedOn: '2026-11-28' })).toMatch(BUTTON)
  })

  test('is drawn with the standing warning while a withheld ask runs', () => {
    expect(box({ ...go(START, withheld), agent: AGENT_LABEL })).toMatch(BUTTON)
  })

  test('is not drawn for a confined agent, an unchecked one, or one not read yet', () => {
    expect(idle({ agent: 'mine', confinement: 'confined', acknowledgedOn: null })).not.toMatch(BUTTON)
    expect(idle({ agent: 'mine', confinement: 'unchecked', acknowledgedOn: null })).not.toMatch(BUTTON)
    expect(idle(null)).not.toMatch(BUTTON)
  })

  test('is not drawn beside the words that Collide could not check, which the Agents page cannot fix', () => {
    const html = idle({ agent: 'mine', confinement: 'unknown', acknowledgedOn: null })
    expect(html).toContain('Collide could not check whether mine is confined.')
    expect(html).not.toMatch(BUTTON)
  })

  test('is not drawn once the withheld ask has ended', () => {
    expect(box({ ...go(START, withheld, failed()), agent: AGENT_LABEL })).not.toMatch(BUTTON)
  })

  test('is a button inside the warning, which the box names for what it says', () => {
    const html = idle({ agent: 'mine', confinement: 'red', acknowledgedOn: null })
    expect(html).toMatch(
      /<div[^>]*aria-label="Whether this agent is confined"[^>]*>.*<button[^>]*>Open the agents…<\/button>/,
    )
  })

  type Clickable = ReactElement<{ children?: ReactNode; onClick?: () => void }>
  const find = (node: ReactNode, label: string): Clickable | null => {
    if (node === null || typeof node !== 'object') return null
    if (Array.isArray(node)) return node.map((each) => find(each, label)).find((hit) => hit !== null) ?? null
    const element = node as Clickable
    if (element.props.children === label && typeof element.props.onClick === 'function') return element
    return find(element.props.children, label)
  }

  test('calls onOpenAgents once when it is clicked', () => {
    let opened = 0
    const warning = ConfinementWarning({ words: 'mine is not confined.', onOpenAgents: () => (opened += 1) })
    find(warning, 'Open the agents…')?.props.onClick?.()
    expect(opened).toBe(1)
  })
})
