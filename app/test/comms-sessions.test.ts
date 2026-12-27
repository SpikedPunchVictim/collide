// Unit tests for Comms session list and transcript-to-chat conversion (ts-0411-kt).
import { describe, expect, test } from 'vitest'
import { sessionStatusOf, sessionsByDay, transcriptToTurns } from '../src/comms/sessions.ts'
import type { OutputEntry } from '../src/components/types.ts'
import type { RunSummary } from '../src/loop/types.ts'

function entry(index: number, event: OutputEntry['event']): OutputEntry {
  return { index, at_ms: 1000 + index, event } as unknown as OutputEntry
}

function makeRun(id: string, started_ms: number, state: RunSummary['state']): RunSummary {
  return {
    id,
    board: 'b1',
    tasks: [{ key: `scratch:${id}`, status: 'active' }],
    line: 'main',
    workflow: 'collide/quick',
    state,
    started_ms,
    phases: [{ name: 'build', kind: 'agent', round: 1, instances: [], gate_results: {} }],
    warnings: [],
  }
}

describe('transcriptToTurns', () => {
  test('groups user messages, assistant replies, tool calls, and cost into turns', () => {
    const entries: OutputEntry[] = [
      entry(0, { type: 'user_message', text: 'Fix the header' } as OutputEntry['event']),
      entry(1, { type: 'tool_call', id: 'tc-1', kind: 'execute', tool: 'Bash' } as OutputEntry['event']),
      entry(2, { type: 'message', text: 'Updated Frame.tsx.' } as OutputEntry['event']),
      entry(3, {
        type: 'usage',
        usage: { scope: 'turn', quality: 'exact', cost: { amount: 0.12, currency: 'USD' } },
      } as OutputEntry['event']),
      entry(4, { type: 'user_message', text: 'Run tests' } as OutputEntry['event']),
    ]
    const turns = transcriptToTurns(entries)
    expect(turns).toHaveLength(2)
    expect(turns[0]).toMatchObject({
      mine: 'Fix the header',
      reply: 'Updated Frame.tsx.',
      work: { steps: ['Bash'], costUsd: 0.12 },
    })
    expect(turns[1]).toMatchObject({ mine: 'Run tests', reply: null })
  })

  test('handles assistant-only entries with no prior user message', () => {
    const turns = transcriptToTurns([entry(0, { type: 'final_report', text: 'All done.' } as OutputEntry['event'])])
    expect(turns).toEqual([{ id: 'turn-0', mine: null, reply: 'All done.' }])
  })
})

describe('sessionsByDay and sessionStatusOf', () => {
  const now = Date.UTC(2026, 11, 27, 12, 0, 0)

  test('distinguishes live, not seen, and finished with distinct markers and words', () => {
    const live = makeRun('r1', now - 1000, { state: 'running' })
    const unseen = makeRun('r2', now - 2000, { state: 'ended', outcome: 'done' })
    const finished = makeRun('r3', now - 86_400_000, { state: 'ended', outcome: 'done' })

    expect(sessionStatusOf(live, 0)).toBe('live')
    expect(sessionStatusOf(unseen, 0)).toBe('unseen')
    expect(sessionStatusOf(finished, 1)).toBe('finished')

    const groups = sessionsByDay([live, unseen, finished], { r3: 1 }, now)
    expect(groups).toHaveLength(2)
    expect(groups[0]!.label).toBe('Today')
    expect(groups[0]!.sessions.map((s) => `${s.marker} ${s.statusLabel}`)).toEqual(['● Live', '◆ Not seen'])
    expect(groups[1]!.label).toBe('Yesterday')
    expect(groups[1]!.sessions.map((s) => `${s.marker} ${s.statusLabel}`)).toEqual(['✓ Finished'])
  })
})
