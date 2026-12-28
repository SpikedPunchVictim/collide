import { renderToString } from 'react-dom/server'
import { describe, expect, test , vi } from 'vitest'
import { AskBox } from '../src/ask/AskBox.tsx'
import { AskChip } from '../src/ask/AskChip.tsx'
import { DescribeBox, DESCRIBE_EXAMPLES } from '../src/ask/DescribeBox.tsx'
import { type AskAction, type AskState, askReducer, initialAsk } from '../src/ask/model.ts'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { setBarFolded } from '../src/filters/fold.ts'
import { type Filters, NO_FILTERS, celOf } from '../src/filters/model.ts'
import { answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import { LARDER_TASKS } from './support/larder.ts'
import { filtersWorld, onePlanSource } from './support/tasks-world.ts'

vi.mock('../src/tasks/FilterEpicsPills.tsx', () => import('./support/open-pills.tsx'))

// The Describe box and what it leaves in the filter bar, drawn (ts-0206-nf; 0.11, Filter bar; notes 16 and 54 of the
// board mock). A click and a reload need Chrome: `browser/bridge-describe.spec.ts` runs one Describe ask through a
// daemon and fake Claude.

const noop = () => {}
const AGENT_LABEL = 'claude-haiku (Claude Code, haiku)'
const WORDS = 'ready tasks about the parser'

const start = (kind: 'ask' | 'describe'): AskAction => ({
  type: 'ask/started',
  id: 'ask-1',
  request: WORDS,
  agentId: 'claude-haiku',
  model: 'haiku',
  agent: AGENT_LABEL,
  at: 1_000,
  kind,
})
const go = (...actions: AskAction[]): AskState => actions.reduce(askReducer, initialAsk())
const said = (text: string): AskAction => ({ type: 'ask/event', id: 'ask-1', event: { type: 'message', text }, at: 2_000 })
const FINISHED = { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' } as const
const end: AskAction = { type: 'ask/ended', id: 'ask-1', outcome: FINISHED, at: 5_000 }
const answered = (chip: string | null): AskAction => ({
  type: 'ask/answered',
  id: 'ask-1',
  text: 'a call',
  chip,
  at: 3_000,
})

const box = (state: AskState) => renderToString(<DescribeBox state={state} onDescribe={noop} onCancel={noop} />)

describe('the Describe box', () => {
  test('is a labelled input, a button, and a Try button with the examples behind it, before any ask', () => {
    const html = box(initialAsk())
    expect(html).toContain('>Describe what to show<')
    expect(html).toContain('placeholder="Describe what to show, in your words"')
    expect(html).toContain('>Show the tasks<')
    expect(html).toContain('>Try an example<')
    expect(html).toContain('aria-expanded="false"')
    // The examples are in the popover, which draws nothing until Try is pressed (`browser/fake-describe.spec.ts`).
    for (const example of DESCRIBE_EXAMPLES) expect(html).not.toContain(example)
  })

  test('while its ask runs: says who it asked, offers Cancel, and takes no new request', () => {
    const html = box(go(start('describe')))
    expect(html).toContain(`Asking ${AGENT_LABEL} to write this as a view…`)
    expect(html).toContain('>Cancel<')
    expect(html).toMatch(/<input[^>]*disabled/)
    expect(html).not.toContain('>Try an example<')
  })

  test('while an ask from the Ask box runs: takes no new request, and has no Cancel of its own', () => {
    const html = box(go(start('ask')))
    expect(html).toMatch(/<input[^>]*disabled/)
    expect(html).not.toContain('>Cancel<')
    expect(html).not.toContain('Asking')
  })

  test('after a miss: says it did not turn into a view, with the text of 0.11 and the agent words unverified', () => {
    const html = box(go(start('describe'), answered(null), said('A view sees each task, not its history.'), end))
    // 0.11's texts start in lower case, and some with a command's name, so they follow a colon, not a full stop.
    expect(html).toContain('That did not turn into a view:</b>')
    expect(html).toContain('the agent finished without changing the screen (1 tool call, none changed anything)')
    expect(html).toContain('The agent&#x27;s words, unverified')
    expect(html).toContain('A view sees each task, not its history.')
  })

  test('after a miss: the agent words are markdown, and raw markup in them shows as text (ts-0234-md)', () => {
    const words = 'A view cannot **compare**:\n\n- one\n- <b>two</b>'
    const html = box(go(start('describe'), answered(null), said(words), end)).replaceAll('<!-- -->', '')
    expect(html).toContain('<strong>compare</strong>')
    expect(html).toMatch(/<ul[^>]*>\s*<li[^>]*>one<\/li>\s*<li[^>]*>&lt;b&gt;two&lt;\/b&gt;<\/li>/)
    expect(html).not.toContain('<b>two</b>')
  })

  test('after a failure of the Ask box, shows nothing of it', () => {
    const html = box(go(start('ask'), answered(null), end))
    expect(html).not.toContain('That did not turn into a view')
    expect(html).not.toContain('finished without changing')
  })

  test('after an ask that set a view: no failure, and the examples are not offered again', () => {
    const html = box(go(start('describe'), answered('chip-1'), end))
    expect(html).not.toContain('That did not turn into a view')
    expect(html).not.toContain('>Try an example<')
  })
})

describe('the Ask box beside it', () => {
  const ask = (state: AskState) =>
    renderToString(<AskBox state={state} onAsk={noop} onCancel={noop} onOpenAgents={noop} />)

  test('does not show the failure of a Describe ask, which the filter bar shows', () => {
    const html = ask(go(start('describe'), answered(null), said('A view sees each task.'), end))
    expect(html).not.toContain('finished without changing')
    expect(html).not.toContain('A view sees each task.')
  })

  test('does not offer the words of a Describe ask as its own request', () => {
    expect(ask(go(start('describe'), end))).not.toContain(`value="${WORDS}"`)
    expect(ask(go(start('ask'), end))).toContain(`value="${WORDS}"`)
  })

  test('still shows the failure of an ask of its own', () => {
    const html = ask(go(start('ask'), answered(null), end))
    expect(html).toContain('finished without changing')
  })
})

const OWNER = onePlanSource().owner

const IDLE: TasksState = {
  views: [],
  view: null,
  select: noop,
  goal: null,
  chooseGoal: noop,
  filters: NO_FILTERS,
  setFilters: noop,
  shared: false,
  sharedRead: true,
  reload: noop,
  reloadViews: noop,
  saveView: () => Promise.resolve(),
  shareView: () => Promise.resolve(''),
  data: null,
  problem: null,
  flashed: new Set(),
  updatedAt: null,
}

async function bar(over: { filters?: Filters; folded?: boolean; describe?: boolean } = {}) {
  const world = filtersWorld()
  const filters = over.filters ?? NO_FILTERS
  const views = await loadViews(world.owner, 'b-alpha')
  const data = await loadTasks(world.owner, 'b-alpha', null, null, celOf(filters))
  const tasksPage: TasksState = { ...IDLE, views, filters, data }
  const store = memoryStore()
  if (over.folded === true) setBarFolded(store, 'b-alpha', true)
  const describe = over.describe === false ? undefined : <p data-testid="describe-slot">the box</p>
  return renderToString(
    <TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={store} describe={describe} />,
  )
}

describe('the filter bar with the box', () => {
  test('has the box in its body, above the chips', async () => {
    const html = await bar()
    const filters = html.slice(html.indexOf('aria-label="Filters"'))
    expect(filters).toContain('data-testid="describe-slot"')
    expect(filters.indexOf('data-testid="describe-slot"')).toBeLessThan(filters.indexOf('Where it stands'))
  })

  test('is not there with the bar folded', async () => {
    expect(await bar({ folded: true })).not.toContain('data-testid="describe-slot"')
  })

  test('is not there when the window gives none', async () => {
    expect(await bar({ describe: false })).not.toContain('data-testid="describe-slot"')
  })

  test('puts a status or named-tasks chip in a group "From your words", and not the chips the bar offers', async () => {
    const html = await bar({ filters: { ...NO_FILTERS, statuses: ['ready'], ids: ['plan:ts-0001-aa'] } })
    expect(html).toMatch(/role="group" aria-label="From your words"/)
    const group = html.slice(html.indexOf('aria-label="From your words"'))
    expect(group).toContain('aria-label="Status: ready. Remove this filter"')
    expect(group).toContain('aria-label="Only these 1 task. Remove this filter"')
    expect(html).toContain('aria-label="Where it stands"')
  })

  test('has no "From your words" group when no choice came from words', async () => {
    expect(await bar({ filters: { ...NO_FILTERS, categories: ['ready'] } })).not.toContain('From your words')
  })

  test('shows the expression of a described view under Advanced, and the count', async () => {
    const html = await bar({ filters: { ...NO_FILTERS, statuses: ['ready'] } })
    expect(html).toContain('status in [&quot;ready&quot;]')
    expect(html).toMatch(/Showing \d+ of [\d,]+ tasks/)
  })
})

describe('the chip a Describe ask leaves', () => {
  function chipAfter(words: string) {
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\n' })
    const message = {
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: { name: 'set_view', arguments: { surface: 'tasks', title: 'Nearest', filter: { status: ['ready'] } } },
    }
    const ask = () => ({ agent: 'claude-haiku', model: 'haiku', describe: true })
    answerToolCall(store, { caller: 'ask-1', message }, { tasks: LARDER_TASKS, at: '2026-11-29T10:00:00Z', ask })
    const run = [start('describe'), answered('x'), said(words), end].reduce(askReducer, initialAsk()).runs[0]!
    return renderToString(
      <AskChip
        chip={store.get().chips.at(-1)!}
        run={run}
        undo
        saved={null}
        count="12 of 12 tasks"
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

  test('shows what the agent said a view cannot express as its words, marked unverified, with the view it set', () => {
    const html = chipAfter('A view cannot compare with the rest of the corpus. The nearest is the ready tasks.')
    expect(html).toContain('The agent&#x27;s words, unverified')
    expect(html).toContain('A view cannot compare with the rest of the corpus. The nearest is the ready tasks.')
    expect(html).toContain('set_view: tasks filter status in [&quot;ready&quot;]')
    expect(html).toContain('12 of 12 tasks')
    expect(html).toContain('>Keep the view<')
    expect(html).toContain('>Undo the view<')
    expect(html).toContain('Save as a view…')
    expect(html).toContain(`“${WORDS}”`)
  })
})
