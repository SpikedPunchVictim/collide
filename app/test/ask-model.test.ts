import { describe, expect, test } from 'vitest'
import {
  type AskAction,
  type AskState,
  MAX_WORDS,
  askReducer,
  callsWords,
  failureWords,
  initialAsk,
  runOfChip,
} from '../src/ask/model.ts'
import type { AskOutcomeOutput } from '../src/owner/generated.ts'

// The ask box's state (ts-0203-xn; 0.11, The ask box; notes 47, 49, 50 and 52): one reducer over plain data, so each
// rule is tested with no page. The S6 prototype's "ask state" tests (sp-0009-bb, `test/agent.test.ts`) are ported here.

const START: AskAction = {
  type: 'ask/started',
  id: 'ask-1',
  request: 'show the larder',
  agentId: 'claude-haiku',
  model: 'haiku',
  agent: 'claude-haiku (Claude Code, haiku)',
  at: 1000,
}

const go = (state: AskState, ...actions: AskAction[]) => actions.reduce(askReducer, state)

const outcome = (end: AskOutcomeOutput['end'], amount = 0.006): AskOutcomeOutput => ({
  end,
  cost: { type: 'reported', cost: { amount, currency: 'USD' } },
  quality: 'exact',
})
const FINISHED = outcome({ type: 'finished' })
const ended = (out: AskOutcomeOutput, at = 4000): AskAction => ({ type: 'ask/ended', id: 'ask-1', outcome: out, at })
const said = (text: string, at = 2000): AskAction => ({
  type: 'ask/event',
  id: 'ask-1',
  event: { type: 'message', text },
  at,
})
const answered = (text: string, chip: string | null, at = 2500, id = 'ask-1'): AskAction => ({
  type: 'ask/answered',
  id,
  text,
  chip,
  at,
})
const latest = (state: AskState) => state.runs.at(-1)!

describe('an ask that starts', () => {
  test('is running, with the agent the box names and no lines yet', () => {
    const state = go(initialAsk(), START)
    expect(state.phase).toBe('run')
    expect(latest(state)).toMatchObject({ id: 'ask-1', request: 'show the larder', agentId: 'claude-haiku', lines: [] })
  })

  test('clears the red dot and the failure of the ask before it', () => {
    const failed = go(initialAsk(), START, ended(outcome({ type: 'cancelled' })))
    expect(failed.unread).toBe(true)
    const again = go(failed, { ...START, id: 'ask-2' })
    expect(again.unread).toBe(false)
    expect(again.fail).toBeNull()
  })
})

describe('an ask the daemon withheld the bodies of (ts-0210-mz)', () => {
  test('is not withheld when it starts', () => {
    expect(latest(go(initialAsk(), START)).withheld).toBe(false)
  })

  test('is withheld once the daemon says so, and only that ask', () => {
    const state = go(initialAsk(), START, { type: 'ask/withheld', id: 'ask-1' })
    expect(latest(state).withheld).toBe(true)
    const other = go(initialAsk(), START, { type: 'ask/withheld', id: 'ask-9' })
    expect(latest(other).withheld).toBe(false)
  })

  test('the next ask starts not withheld', () => {
    const state = go(initialAsk(), START, { type: 'ask/withheld', id: 'ask-1' }, ended(outcome({ type: 'cancelled' })))
    expect(latest(go(state, { ...START, id: 'ask-2' })).withheld).toBe(false)
  })
})

describe('the lines', () => {
  test('are one for each call the window answered, with the seconds since the ask started', () => {
    const state = go(
      initialAsk(),
      START,
      answered('query tasks: 12 rows', null, 3400),
      answered('show_groups: 4 groups, 11 tasks', 'chip-1', 4200),
    )
    expect(latest(state).lines).toEqual([
      { s: 2.4, text: 'query tasks: 12 rows', kind: 'call' },
      { s: 3.2, text: 'show_groups: 4 groups, 11 tasks', kind: 'change' },
    ])
    expect(latest(state).calls).toBe(2)
  })

  test('have a line for a read of the agent, and count reads and searches apart, for Read, Grep and Glob', () => {
    const tool = (kind: 'read' | 'search', name: string, input: unknown): AskAction => ({
      type: 'ask/event',
      id: 'ask-1',
      event: { type: 'tool_call', id: name, kind, tool: name, input },
      at: 2000,
    })
    const state = go(
      initialAsk(),
      START,
      tool('read', 'Read', { file_path: 'core/src/ask.rs' }),
      tool('search', 'Grep', { pattern: 'source', path: 'host/src' }),
      tool('search', 'Glob', { pattern: 'app/src/*.ts' }),
    )
    expect(latest(state).reads).toBe(1)
    expect(latest(state).searches).toBe(2)
    expect(latest(state).lines.map((line) => line.kind)).toEqual(['read', 'read', 'read'])
    expect(latest(state).lines[0]!.text).toBe('Read core/src/ask.rs')
  })

  test('do not count a call of any other kind as a read', () => {
    const state = go(initialAsk(), START, {
      type: 'ask/event',
      id: 'ask-1',
      event: { type: 'tool_call', id: 't', kind: 'execute', tool: 'Bash', input: { command: 'ls' } },
      at: 2000,
    })
    expect(latest(state).reads).toBe(0)
    expect(latest(state).searches).toBe(0)
    expect(latest(state).lines).toEqual([])
  })

  test('are plain text: a control character in an agent word is dropped, and a long path is cut', () => {
    const state = go(initialAsk(), START, {
      type: 'ask/event',
      id: 'ask-1',
      event: {
        type: 'tool_call',
        id: 'r',
        kind: 'read',
        tool: 'Read',
        input: { file_path: `a\u001b[31m${'b'.repeat(300)}` },
      },
      at: 2000,
    })
    const text = latest(state).lines[0]!.text
    expect(text).not.toMatch(/\u001b/)
    expect(Array.from(text).length).toBeLessThanOrEqual(130)
  })

  test('of another ask, or of one that has ended, are not added', () => {
    const state = go(initialAsk(), START, answered('x', null, 2500, 'ask-9'), ended(FINISHED), answered('late', null))
    expect(latest(state).lines).toEqual([])
  })
})

describe('the agent closing words', () => {
  test('are the last assistant message, so a message before a tool call is not the closing one', () => {
    const call: AskAction = {
      type: 'ask/event',
      id: 'ask-1',
      event: { type: 'tool_call', id: 'x', kind: 'other', tool: 'mcp__collide__query' },
      at: 2000,
    }
    const state = go(initialAsk(), START, said('Let me look.'), call, said('Shown: the ready tasks.'))
    expect(latest(state).words).toBe('Shown: the ready tasks.')
  })

  test('join the chunks of one message that has no tool call between them', () => {
    const state = go(initialAsk(), START, said('Grouped '), said('by the code '), said('they touch.'))
    expect(latest(state).words).toBe('Grouped by the code they touch.')
  })

  test('are cut at 600 characters, and tabs become a space, line breaks stay and other control characters go', () => {
    const state = go(initialAsk(), START, said(`one\ntwo\u0007\u009f\tthree\r\nfour ${'x'.repeat(900)}`))
    const words = latest(state).words
    expect(words.startsWith('one\ntwo three\nfour x')).toBe(true)
    expect(Array.from(words)).toHaveLength(MAX_WORDS + 1)
    expect(words).not.toMatch(/[\u0000-\u0008\u000e-\u001f\u007f-\u009f]/)
  })

  test('keep the lines of a list and a code block, for the markdown to draw (ts-0234-md)', () => {
    const text = '- one\n- two\n\n```\ncode\n```'
    expect(latest(go(initialAsk(), START, said(text))).words).toBe(text)
  })

  test('end in a mark of the cut when they were cut', () => {
    const words = latest(go(initialAsk(), START, said('x'.repeat(MAX_WORDS + 1)))).words
    expect(words).toBe(`${'x'.repeat(MAX_WORDS)}…`)
  })

  test('of 600 characters or fewer show whole, with no mark', () => {
    expect(latest(go(initialAsk(), START, said('x'.repeat(MAX_WORDS)))).words).toBe('x'.repeat(MAX_WORDS))
    expect(latest(go(initialAsk(), START, said('Shown: the ready tasks.'))).words).toBe('Shown: the ready tasks.')
  })
})

describe('an ask that ends well', () => {
  test('closes the box, and leaves no failure and no red dot', () => {
    const open = go(initialAsk(), { type: 'ask/opened' }, START, answered('set_view: field filter x', 'chip-1'))
    const state = go(open, ended(FINISHED))
    expect(state.phase).toBe('done')
    expect(state.open).toBe(false)
    expect(state.unread).toBe(false)
    expect(state.fail).toBeNull()
  })

  test('records the time to the first call and to the first chip, the end, and what it cost', () => {
    const state = go(
      initialAsk(),
      START,
      answered('query tasks: 12 rows', null, 3400),
      answered('highlight: 3 tasks on field', 'chip-1', 5200),
      ended(outcome({ type: 'finished' }, 0.02), 6000),
    )
    const run = latest(state)
    expect(run.firstCallS).toBe(2.4)
    expect(run.chipS).toBe(4.2)
    expect(run.chipS!).toBeGreaterThan(run.firstCallS!)
    expect(run.endedAt).toBe(6000)
    expect(run.cost).toBe('$0.020')
    expect(run.changes).toEqual(['chip-1'])
  })

  test('says the cost is not reported when it is not, and "at least" when it is partial', () => {
    const unreported = ended({ ...FINISHED, cost: { type: 'not_reported' } })
    const none = go(initialAsk(), START, answered('a', 'chip-1'), unreported)
    expect(latest(none).cost).toBe('cost not reported')
    const partial = go(initialAsk(), START, answered('a', 'chip-1'), ended({ ...FINISHED, quality: 'partial' }))
    expect(latest(partial).cost).toBe('at least $0.006')
  })
})

describe('an ask that ends with no change', () => {
  test('keeps the box open and says how many calls changed nothing, with the closing words', () => {
    const state = go(
      { ...initialAsk(), open: true },
      START,
      answered('query tasks: 12 rows', null),
      said('I looked and changed nothing.'),
      ended(FINISHED),
    )
    expect(state.phase).toBe('failed')
    expect(state.open).toBe(true)
    expect(state.fail).toBe('the agent finished without changing the screen (1 tool call, none changed anything)')
    expect(latest(state).words).toBe('I looked and changed nothing.')
  })

  test('counts no call as "0 tool calls", and two as "2 tool calls"', () => {
    expect(callsWords(0)).toBe('0 tool calls')
    expect(callsWords(1)).toBe('1 tool call')
    expect(callsWords(2)).toBe('2 tool calls')
  })

  test('counts the calls the window answered, even when a refusal was one of them', () => {
    const calls = [answered('query tasks: 3 rows', null), answered('set_view: refused', null)]
    const state = go(initialAsk(), START, ...calls, ended(FINISHED))
    expect(state.fail).toBe('the agent finished without changing the screen (2 tool calls, none changed anything)')
  })
})

describe('the failure texts of 0.11 that an ask can reach', () => {
  const text = (end: AskOutcomeOutput['end']) => {
    const state = go(initialAsk(), START, ended(outcome(end)))
    return { state, fail: state.fail }
  }

  test('timed out, stopped at the budget, cancelled, agent error and lost', () => {
    expect(text({ type: 'timed_out', after_s: 120 }).fail).toBe('timed out after 120 s')
    expect(text({ type: 'stopped_at_budget', budget: { amount: 0.25, currency: 'USD' } }).fail).toBe(
      'stopped at the $0.25 budget',
    )
    expect(text({ type: 'cancelled' }).fail).toBe('cancelled')
    expect(text({ type: 'failed', text: 'agent error: the API answered with status 500 (overloaded)' }).fail).toBe(
      'agent error: the API answered with status 500 (overloaded)',
    )
    expect(text({ type: 'lost' }).fail).toBe('the ask was lost; ask again')
  })

  test('a refusal before launch is the text the daemon gave, as plain words', () => {
    const state = text({ type: 'failed', text: 'claude was not found on PATH' })
    expect(state.fail).toBe('claude was not found on PATH')
    const words = 'this agent is not confined; acknowledge it in Agents first'
    const refused = go(initialAsk(), { type: 'ask/refused', request: 'q', text: words })
    expect(refused.fail).toBe('this agent is not confined; acknowledge it in Agents first')
    expect(refused.phase).toBe('failed')
  })

  test('are plain text: control characters of the agent are dropped from them', () => {
    expect(text({ type: 'failed', text: 'agent error: \u001b[31mbroke\u0007' }).fail).toBe('agent error: [31mbroke')
  })

  test('a failure is never an empty box: every end that is no change gives a text', () => {
    const ends: AskOutcomeOutput['end'][] = [
      { type: 'finished' },
      { type: 'cancelled' },
      { type: 'timed_out', after_s: 1 },
      { type: 'stopped_at_budget', budget: { amount: 1, currency: 'USD' } },
      { type: 'failed', text: 'x' },
      { type: 'lost' },
    ]
    for (const end of ends) expect(text(end).fail, end.type).not.toBe('')
    expect(failureWords(FINISHED, latest(go(initialAsk(), START, answered('a', 'chip-1'))))).toBeNull()
  })

  test('a failure after a change keeps that change on the run, for its chip and Undo', () => {
    const timedOut = ended(outcome({ type: 'timed_out', after_s: 5 }))
    const state = go(initialAsk(), START, answered('set_view: field x', 'chip-1'), timedOut)
    expect(state.phase).toBe('failed')
    expect(latest(state).changes).toEqual(['chip-1'])
    expect(runOfChip(state, 'chip-1')?.id).toBe('ask-1')
  })

  test('the window closing writes its own text, since the daemon sends none for a cancel', () => {
    const state = go(initialAsk(), START, { type: 'ask/window_closing', id: 'ask-1', at: 3000 })
    expect(state.fail).toBe('cancelled: the window was closed or reloaded')
    expect(state.phase).toBe('failed')
    // The outcome that follows the cancel does not write over it.
    const after = askReducer(state, ended(outcome({ type: 'cancelled' })))
    expect(after.fail).toBe('cancelled: the window was closed or reloaded')
  })
})

describe('the red dot', () => {
  test('shows when an ask fails while the box is shut', () => {
    const state = go(initialAsk(), START, ended(outcome({ type: 'timed_out', after_s: 5 })))
    expect(state.unread).toBe(true)
  })

  test('does not show when the box is open, and goes when the box is opened', () => {
    const open = go({ ...initialAsk(), open: true }, START, ended(outcome({ type: 'cancelled' })))
    expect(open.unread).toBe(false)
    const shut = go(initialAsk(), START, ended(outcome({ type: 'cancelled' })))
    expect(askReducer(shut, { type: 'ask/opened' }).unread).toBe(false)
  })

  test('shows for an ask that finished without a change, and not for one that changed the screen', () => {
    expect(go(initialAsk(), START, ended(FINISHED)).unread).toBe(true)
    expect(go(initialAsk(), START, answered('a', 'chip-1'), ended(FINISHED)).unread).toBe(false)
  })

  test('shows for a refusal before launch while the box is shut', () => {
    expect(go(initialAsk(), { type: 'ask/refused', request: 'q', text: 'no' }).unread).toBe(true)
  })
})

describe('the box', () => {
  test('opens and closes, and the ask goes on when it is closed', () => {
    const state = go(initialAsk(), { type: 'ask/opened' }, START, { type: 'ask/closed' })
    expect(state.open).toBe(false)
    expect(state.phase).toBe('run')
  })

  test('names the agent once it is read', () => {
    expect(askReducer(initialAsk(), { type: 'ask/agent_read', agent: 'claude-haiku (Claude Code, haiku)' }).agent).toBe(
      'claude-haiku (Claude Code, haiku)',
    )
  })

  test('each ask starts fresh: the lines of the one before are not the new ask lines', () => {
    const first = [answered('query tasks: 1 rows', null), ended(FINISHED)]
    const state = go(initialAsk(), START, ...first, { ...START, id: 'ask-2' })
    expect(latest(state).id).toBe('ask-2')
    expect(latest(state).lines).toEqual([])
    expect(state.runs).toHaveLength(2)
  })

  test('a view saved from a chip is remembered by chip', () => {
    expect(askReducer(initialAsk(), { type: 'ask/view_saved', chip: 'chip-1', name: 'Larder' }).saved).toEqual({
      'chip-1': 'Larder',
    })
  })
})
