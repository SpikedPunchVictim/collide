// Unit tests for Comms session list and transcript-to-chat conversion (ts-0411-kt).
import { describe, expect, test, vi } from 'vitest'
import { type ChatAttachment, MAX_BATCH_BYTES } from '../src/chat/attachments.ts'
import { sendSessionMessage, sessionStatusOf, sessionsByDay, transcriptToTurns } from '../src/comms/sessions.ts'
import type { OutputEntry } from '../src/components/types.ts'
import type { RunSummary } from '../src/loop/types.ts'
import type { OwnerClient } from '../src/owner/index.ts'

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

describe('sendSessionMessage', () => {
  const makeOwner = (rpc: OwnerClient['rpc']): OwnerClient => ({
    rpc,
    subscribe: async () => () => {},
  })

  test('encodes and sends attachment-only messages to run.intervene', async () => {
    const rpc = vi.fn().mockResolvedValue({})
    const file = new File(['hello'], 'notes.txt', { type: 'text/plain' })
    const attachment: ChatAttachment = {
      id: 'att-1',
      name: 'notes.txt',
      kind: 'file',
      mimeType: 'text/plain',
      size: file.size,
      file,
    }

    const result = await sendSessionMessage(makeOwner(rpc as OwnerClient['rpc']), 'r-1', 'build', '', [attachment])
    expect(result).toEqual({ ok: true })
    expect(rpc).toHaveBeenCalledTimes(1)
    expect(rpc).toHaveBeenCalledWith('run.intervene', {
      run: 'r-1',
      phase: 'build',
      note: '',
      attachments: [
        {
          name: 'notes.txt',
          mime_type: 'text/plain',
          data_base64: btoa('hello'),
        },
      ],
    })
  })

  test('refuses messages over MAX_RPC_BYTES without calling run.intervene', async () => {
    const rpc = vi.fn().mockResolvedValue({})
    // 6.5 MiB raw encodes to > 8.6 MiB base64, exceeding the 8 MiB MAX_RPC_BYTES ceiling.
    const big = new File([new Uint8Array(MAX_BATCH_BYTES + 1.5 * 1024 * 1024)], 'big.txt', { type: 'text/plain' })
    const attachment: ChatAttachment = {
      id: 'att-big',
      name: 'big.txt',
      kind: 'file',
      mimeType: 'text/plain',
      size: big.size,
      file: big,
    }

    const result = await sendSessionMessage(makeOwner(rpc as OwnerClient['rpc']), 'r-1', 'build', '', [attachment])
    expect(result.ok).toBe(false)
    if (!result.ok) expect(result.error).toContain('limit')
    expect(rpc).not.toHaveBeenCalled()
  })

  test('returns RPC failure message', async () => {
    const rpc = vi.fn().mockRejectedValue(new Error('run already stopped'))
    const result = await sendSessionMessage(makeOwner(rpc as OwnerClient['rpc']), 'r-1', 'build', 'hi')
    expect(result.ok).toBe(false)
    if (!result.ok) expect(result.error).toContain('run already stopped')
  })
})
