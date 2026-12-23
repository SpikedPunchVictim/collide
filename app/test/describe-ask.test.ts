import { describe, expect, test } from 'vitest'
import { savedViewOf } from '../src/ask/chip.ts'
import { type AskController, createAsk } from '../src/ask/controller.ts'
import { DESCRIBE_PREAMBLE, describeRequest } from '../src/ask/describe.ts'
import { runOfChip } from '../src/ask/model.ts'
import { celOf } from '../src/filters/model.ts'
import { OwnerError } from '../src/owner/client.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import type { AskOutcomeOutput, ConfigGetResultOutput } from '../src/owner/generated.ts'
import { DESCRIBE_REFUSAL, type ToolsView, type UiStore, canUndo, createUiStore, replyTo } from '../src/ui/index.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'

// Describe what to show, over a fake owner and fake agent (ts-0206-nf; 0.11, The ask box and Chips; notes 16 and 54):
// the box starts an ask scoped to the Tasks page's view, the request names the view through a fixed preamble, the
// window answers only `query` and `set_view` in it, and Keep, Undo and Save as View act as for any ask.

const BOARD = 'b-larder'
const SCOPE = `${BOARD}\n`
const ASK = 'ask-1'
const VIEW = { name: 'Ready now', where: "status == 'ready'" }

type ConfigEntry = ConfigGetResultOutput['entries'][number]
const entry = (key: string, value: unknown): ConfigEntry => ({ key, layer: 'default', secret: false, value })

const FINISHED: AskOutcomeOutput = { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' }

interface Rig {
  readonly owner: FakeOwner
  readonly store: UiStore
  readonly ask: AskController
  /** The agent calls a tool, as the endpoint relays it. Gives the reply's text. */
  readonly call: (name: string, args: unknown, caller?: string) => string
  readonly said: (text: string) => void
  readonly end: (outcome?: AskOutcomeOutput) => void
}

async function rig(): Promise<Rig> {
  const owner = new FakeOwner()
  owner.handle('config.get', (params) => {
    if (params.key === 'ask.agent') return { entries: [entry('ask.agent', 'claude-haiku')] }
    return { entries: [entry('agents.claude-haiku.kind', 'claude-code'), entry('agents.claude-haiku.model', 'haiku')] }
  })
  owner.handle('ask.start', () => ({}))
  owner.handle('ask.cancel', () => ({}))
  const store = createUiStore()
  const ask = createAsk({ owner, board: () => BOARD, now: () => 1_000, newId: () => ASK })
  await ask.attach()
  const view: ToolsView = { scope: SCOPE, tasks: LARDER_TASKS, ask: ask.lookup, answered: ask.answered }
  let requests = 0
  return {
    owner,
    store,
    ask,
    call(name, args, caller = ASK) {
      requests += 1
      const message = { jsonrpc: '2.0', id: requests, method: 'tools/call', params: { name, arguments: args } }
      const request = { requestId: `r${requests}`, caller, message, deadline: 11_000 }
      const reply = replyTo(store, request as never, view, new Date(1_000))
      return reply?.content[0]?.text ?? ''
    },
    said: (text) => owner.push({ method: 'ask.event', params: { ask: ASK, event: { type: 'message', text } } }),
    end: (outcome = FINISHED) => owner.push({ method: 'ask.outcome', params: { ask: ASK, outcome } }),
  }
}

const starts = (r: Rig) => r.owner.calls.filter((each) => each.method === 'ask.start').map((each) => each.params)
const latest = (r: Rig) => r.ask.get().runs.at(-1)!

describe('the request a Describe ask sends', () => {
  test('is the fixed preamble, naming the view and its expression, then the words', () => {
    const request = describeRequest(VIEW, 'open tasks about the parser')
    expect(request.startsWith(DESCRIBE_PREAMBLE)).toBe(true)
    expect(request).toContain('"Ready now"')
    expect(request).toContain("status == 'ready'")
    expect(request).toContain('answer with set_view only; say plainly what a view cannot express')
    expect(request.endsWith('open tasks about the parser')).toBe(true)
  })

  test('says so for a view with no expression of its own, such as All tasks', () => {
    expect(describeRequest({ name: 'All tasks', where: null }, 'x')).toContain('no expression of its own')
  })

  test('keeps a name or an expression with a line break on one line, so the words stay the person words', () => {
    const request = describeRequest({ name: 'Bad\nname', where: "a ==\n'b'" }, 'words')
    expect(request.split('\n')).toHaveLength(describeRequest({ name: 'x', where: 'y' }, 'words').split('\n').length)
  })

  test('goes to the daemon in ask.start with the same four fields as any ask: no new field', async () => {
    const r = await rig()
    await r.ask.describe('  open tasks about the parser ', VIEW)
    expect(starts(r)).toEqual([
      { ask: ASK, board: BOARD, agent: 'claude-haiku', request: describeRequest(VIEW, 'open tasks about the parser') },
    ])
  })

  test('is not sent for an empty request, or while an ask runs', async () => {
    const r = await rig()
    await r.ask.describe('   ', VIEW)
    expect(starts(r)).toEqual([])
    await r.ask.describe('one', VIEW)
    await r.ask.describe('two', VIEW)
    expect(starts(r)).toHaveLength(1)
  })

  test('is a plain ask for the Ask box: its request has no preamble', async () => {
    const r = await rig()
    await r.ask.start('show the larder')
    expect(starts(r)).toEqual([{ ask: ASK, board: BOARD, agent: 'claude-haiku', request: 'show the larder' }])
    expect(latest(r).kind).toBe('ask')
  })

  test('the run keeps the person words, so the chip quotes them and not the preamble', async () => {
    const r = await rig()
    await r.ask.describe('open tasks about the parser', VIEW)
    expect(latest(r).request).toBe('open tasks about the parser')
    expect(latest(r).kind).toBe('describe')
    expect(r.ask.get().kind).toBe('describe')
  })
})

describe('what the window answers in a Describe ask', () => {
  test('a request becomes a chip and the CEL it writes', async () => {
    const r = await rig()
    await r.ask.describe('ready tasks about expiry', VIEW)
    r.call('query', { subject: 'tasks' })
    const reply = r.call('set_view', {
      surface: 'tasks',
      title: 'Expiry, ready',
      filter: { status: ['ready'], text: 'expiry' },
    })
    expect(reply).toContain('Done. set_view: tasks filter')
    const chip = r.store.get().chips.at(-1)!
    expect(chip.tool).toBe('set_view')
    expect(chip.source).toEqual({ kind: 'agent', agent: 'claude-haiku', model: 'haiku' })
    expect(celOf(r.store.get().screen.tasks.filter)).toBe(
      [
        'status in ["ready"]',
        '(title.matches("(?i)expiry") || key.matches("(?i)expiry"))',
      ].join('\n  && '),
    )
    expect(runOfChip(r.ask.get(), chip.id)?.id).toBe(ASK)
  })

  test('answers query', async () => {
    const r = await rig()
    await r.ask.describe('x', VIEW)
    expect(r.call('query', { subject: 'tasks', limit: 3 })).toContain('"returned":3')
    expect(latest(r).lines.map((line) => line.text)).toEqual(['query tasks: 3 of 12 rows'])
  })

  for (const [name, args] of [
    [
      'show_groups',
      { surface: 'tasks', title: 'Groups', groups: [{ name: 'Data', ids: [larder(11), larder(12)], reason: 'both' }] },
    ],
    ['highlight', { surface: 'tasks', ids: [larder(1)] }],
    ['open', { surface: 'tasks' }],
  ] as const) {
    test(`refuses ${name} with the words of the item, and draws nothing`, async () => {
      const r = await rig()
      await r.ask.describe('group the tasks', VIEW)
      expect(r.call(name, args)).toBe(`Error: ${DESCRIBE_REFUSAL}`)
      expect(DESCRIBE_REFUSAL).toBe('Describe what to show only sets filters; use Ask for groups')
      const state = r.store.get()
      expect(state.chips).toEqual([])
      expect(state.screen.lens.tasks).toBeNull()
      expect(state.screen.highlight.tasks).toBeNull()
      expect(latest(r).changes).toEqual([])
      expect(latest(r).lines.map((line) => line.text)).toEqual([`${name}: refused, ${DESCRIBE_REFUSAL}`])
      // A refused call is still a call the agent made.
      expect(latest(r).calls).toBe(1)
    })
  }

  test('does not refuse show_groups in an ask from the Ask box', async () => {
    const r = await rig()
    await r.ask.start('group the tasks')
    const reply = r.call('show_groups', {
      surface: 'tasks',
      title: 'Groups',
      groups: [{ name: 'Data', ids: [larder(11), larder(12)], reason: 'both' }],
    })
    expect(reply).toContain('Done.')
    expect(r.store.get().screen.lens.tasks).not.toBeNull()
  })

  test('does not narrow a client outside the window', async () => {
    const r = await rig()
    await r.ask.describe('x', VIEW)
    const reply = r.call('highlight', { surface: 'tasks', ids: [larder(1)] }, 'external')
    expect(reply).toContain('Done.')
  })

  test('a call for an unknown tool is refused as an unknown tool, not as a Describe refusal', async () => {
    const r = await rig()
    await r.ask.describe('x', VIEW)
    expect(r.call('delete_all', {})).toContain('unknown tool "delete_all"')
  })
})

describe('Keep, Undo and Save as View on a Describe chip', () => {
  const FILTER = { surface: 'tasks', title: 'Open tasks', filter: { epic: [LARDER_EPIC], text: 'expiry' } }

  test('Keep: the chip goes and the filters stay', async () => {
    const r = await rig()
    await r.ask.describe('expiry tasks', VIEW)
    r.call('set_view', FILTER)
    const before = r.store.get().screen.tasks.filter
    r.store.dispatch({ type: 'user/chip_dismissed' })
    expect(r.store.get().screen.tasks.filter).toEqual(before)
    expect(r.store.get().chips.at(-1)!.dismissed).toBe(true)
  })

  test('Undo: the filters the change replaced come back, and the chip stops offering Undo', async () => {
    const r = await rig()
    await r.ask.describe('expiry tasks', VIEW)
    const empty = r.store.get().screen.tasks.filter
    r.call('set_view', FILTER)
    const chip = r.store.get().chips.at(-1)!
    expect(canUndo(r.store.get(), chip.id)).toBe(true)
    r.store.dispatch({ type: 'user/undo' })
    expect(r.store.get().screen.tasks.filter).toEqual(empty)
    expect(canUndo(r.store.get(), chip.id)).toBe(false)
  })

  test('Save as View writes the chip expression on top of the view it was asked of', async () => {
    const r = await rig()
    await r.ask.describe('expiry tasks', VIEW)
    r.call('set_view', FILTER)
    const chip = r.store.get().chips.at(-1)!
    const made = savedViewOf(chip, undefined, 'Expiry')
    expect(made).toEqual({
      view: {
        name: 'Expiry',
        where: [
          `"${LARDER_EPIC}" in collections`,
          '(title.matches("(?i)expiry") || key.matches("(?i)expiry"))',
        ].join('\n  && '),
      },
    })
  })
})

describe('what a view cannot express', () => {
  test('the closing words stay with the run, to show beside the nearest view the agent set', async () => {
    const r = await rig()
    await r.ask.describe('tasks that changed more than the rest of the corpus', VIEW)
    r.call('set_view', { surface: 'tasks', title: 'Recently active', filter: { status: ['ready'] } })
    r.said('A view cannot compare with the rest of the corpus. The nearest is the ready tasks.')
    r.end()
    const run = latest(r)
    expect(run.words).toBe('A view cannot compare with the rest of the corpus. The nearest is the ready tasks.')
    expect(run.changes).toHaveLength(1)
    expect(r.ask.get().phase).toBe('done')
    expect(r.ask.get().fail).toBeNull()
  })

  test('no chip stands for what the agent did not set: a refused show_groups leaves only the view chip', async () => {
    const r = await rig()
    await r.ask.describe('compare with the rest', VIEW)
    r.call('show_groups', { surface: 'tasks', title: 'Groups', groups: [{ name: 'A', ids: [larder(1)], reason: 'r' }] })
    r.call('set_view', { surface: 'tasks', title: 'Nearest', filter: { status: ['ready'] } })
    expect(r.store.get().chips.map((chip) => chip.tool)).toEqual(['set_view'])
  })

  test('if it set nothing, the box says so with the text of 0.11, and the red dot stays off', async () => {
    const r = await rig()
    await r.ask.describe('what did I break yesterday', VIEW)
    r.call('query', { subject: 'tasks' })
    r.said('A view sees each task, not its history.')
    r.end()
    const state = r.ask.get()
    expect(state.phase).toBe('failed')
    expect(state.fail).toBe('the agent finished without changing the screen (1 tool call, none changed anything)')
    expect(state.kind).toBe('describe')
    expect(state.unread).toBe(false)
    expect(latest(r).words).toBe('A view sees each task, not its history.')
  })

  test('a failure before launch for a Describe ask also keeps the dot off', async () => {
    const r = await rig()
    r.owner.handle('ask.start', () => {
      throw new OwnerError(-32000, 'claude was not found on PATH')
    })
    await r.ask.describe('x', VIEW)
    expect(r.ask.get().fail).toBe('claude was not found on PATH')
    expect(r.ask.get().kind).toBe('describe')
    expect(r.ask.get().unread).toBe(false)
  })

  test('a failure before launch for the Ask box still raises the dot', async () => {
    const r = await rig()
    r.owner.handle('ask.start', () => {
      throw new OwnerError(-32000, 'claude was not found on PATH')
    })
    await r.ask.start('x')
    expect(r.ask.get().kind).toBe('ask')
    expect(r.ask.get().unread).toBe(true)
  })
})
