// Store tests for session notes, pins, and dock session selection (ts-0412-vj).
import { describe, expect, test } from 'vitest'
import {
  addPin,
  clearPins,
  deskSessionKey,
  notesKey,
  pinOfTurn,
  pinsKey,
  readNote,
  readPins,
  removePin,
  removePinByTurn,
  writeNote,
} from '../src/comms/kept.ts'
import { dockSessionsForBoard, newestLiveSession } from '../src/comms/sessions.ts'
import { STATE_PREFIX } from '../src/defaults/mode.ts'
import type { RunSummary } from '../src/loop/types.ts'
import { memoryStore } from '../src/tasks/folds.ts'

function makeRun(id: string, board: string, started_ms: number, state: RunSummary['state']): RunSummary {
  return {
    id,
    board,
    tasks: [{ key: `scratch:${id}`, status: 'active' }],
    line: 'main',
    workflow: 'collide/quick',
    state,
    started_ms,
    phases: [{ name: 'build', kind: 'agent', round: 1, instances: [], gate_results: {} }],
    warnings: [],
  }
}

describe('notes store', () => {
  test('uses collide. prefix so reset clears it and keeps nothing outside local storage', () => {
    expect(notesKey('r-1').startsWith(STATE_PREFIX)).toBe(true)
    expect(pinsKey('r-1').startsWith(STATE_PREFIX)).toBe(true)
    expect(deskSessionKey('b-alpha')).toBe('desk:b-alpha')
  })

  test('saves, merges, and persists purpose and markdown body', () => {
    const store = memoryStore()
    expect(readNote(store, 'r-1')).toEqual({ purpose: '', body: '', savedAt: 0 })

    writeNote(store, 'r-1', { purpose: 'Debug retry backoff' }, 1000)
    expect(readNote(store, 'r-1')).toEqual({ purpose: 'Debug retry backoff', body: '', savedAt: 1000 })

    writeNote(store, 'r-1', { body: '- check timer\n- add test' }, 2000)
    expect(readNote(store, 'r-1')).toEqual({
      purpose: 'Debug retry backoff',
      body: '- check timer\n- add test',
      savedAt: 2000,
    })

    // Sessions stay isolated from each other.
    expect(readNote(store, 'r-2')).toEqual({ purpose: '', body: '', savedAt: 0 })
  })

  test('survives null or corrupt storage safely', () => {
    expect(readNote(null, 'r-1')).toEqual({ purpose: '', body: '', savedAt: 0 })
    const saved = writeNote(null, 'r-1', { body: 'draft' }, 500)
    expect(saved).toEqual({ purpose: '', body: 'draft', savedAt: 500 })

    const broken = memoryStore()
    broken.setItem(notesKey('r-1'), '{not valid json')
    expect(readNote(broken, 'r-1')).toEqual({ purpose: '', body: '', savedAt: 0 })
  })
})

describe('pins store', () => {
  test('copies reply text independently so pins survive compaction and are idempotent per turn', () => {
    const store = memoryStore()
    const replyText = 'Backoff resets on **timeout**.'
    const afterPin = addPin(store, 'r-1', { turnId: 'turn-1', text: replyText, turnAt: '09:31' }, 3000)
    expect(afterPin).toHaveLength(1)
    expect(afterPin[0]).toMatchObject({ turnId: 'turn-1', text: replyText, turnAt: '09:31', pinnedAt: 3000 })

    // Re-pinning the same turn does not duplicate it or overwrite the snapshot.
    const dup = addPin(store, 'r-1', { turnId: 'turn-1', text: 'Compacted summary' }, 4000)
    expect(dup).toHaveLength(1)
    expect(dup[0]!.text).toBe(replyText)

    // Reading later (after simulated /compact) still returns the copied pin.
    expect(pinOfTurn(readPins(store, 'r-1'), 'turn-1')?.text).toBe(replyText)
  })

  test('removes pins by id or turn, and clearPins leaves notes intact', () => {
    const store = memoryStore()
    writeNote(store, 'r-1', { purpose: 'Keep this', body: 'Important note' }, 1000)
    const pins = addPin(store, 'r-1', { turnId: 'turn-1', text: 'First reply' }, 2000)
    addPin(store, 'r-1', { turnId: 'turn-2', text: 'Second reply' }, 2001)
    expect(readPins(store, 'r-1')).toHaveLength(2)

    removePin(store, 'r-1', pins[0]!.id)
    expect(readPins(store, 'r-1').map((p) => p.turnId)).toEqual(['turn-2'])

    removePinByTurn(store, 'r-1', 'turn-2')
    expect(readPins(store, 'r-1')).toEqual([])

    addPin(store, 'r-1', { turnId: 'turn-3', text: 'Third reply' }, 3000)
    clearPins(store, 'r-1')
    expect(readPins(store, 'r-1')).toEqual([])
    expect(readNote(store, 'r-1')).toEqual({ purpose: 'Keep this', body: 'Important note', savedAt: 1000 })
  })

  test('drops malformed entries from corrupt pin storage', () => {
    const store = memoryStore()
    store.setItem(pinsKey('r-1'), JSON.stringify([{ bad: true }, { id: 'p1', turnId: 't1', text: 'ok', pinnedAt: 1 }]))
    expect(readPins(store, 'r-1')).toEqual([{ id: 'p1', turnId: 't1', text: 'ok', pinnedAt: 1 }])
  })
})

describe('dock session helpers', () => {
  test('picks the newest live session on the board and orders live before ended', () => {
    const olderLive = makeRun('r-1', 'b-alpha', 1000, { state: 'running' })
    const newerLive = makeRun('r-2', 'b-alpha', 3000, { state: 'running' })
    const endedNewest = makeRun('r-3', 'b-alpha', 5000, { state: 'stopped' })
    const otherBoardLive = makeRun('r-4', 'b-beta', 9000, { state: 'running' })

    const runs = [olderLive, endedNewest, newerLive, otherBoardLive]
    expect(newestLiveSession(runs, 'b-alpha')?.id).toBe('r-2')
    expect(newestLiveSession(runs, 'b-empty')).toBeNull()
    expect(newestLiveSession(runs, null)).toBeNull()

    expect(dockSessionsForBoard(runs, 'b-alpha').map((r) => r.id)).toEqual(['r-2', 'r-1', 'r-3'])
  })
})
