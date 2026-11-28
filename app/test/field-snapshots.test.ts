import { describe, expect, test } from 'vitest'
import {
  deleteSnapshot,
  lensOfSnapshot,
  loadSnapshots,
  openSnapshot,
  saveSnapshot,
  snapshotLine,
  snapshotNameProblem,
  snapshotOfLens,
} from '../src/field/snapshots.ts'
import type { Lens } from '../src/ui/index.ts'
import { FieldWorld } from './support/field-world.ts'

// Save snapshot and the Snapshots menu's reads and writes (ts-0204-ea; 0.11, A view and a lens are two things; note 51
// of the board mock), over the scripted world, which answers the four snapshot methods as the daemon does.

const BOARD = 'b-alpha'
const lens: Lens = {
  title: 'Related code',
  groups: [
    { name: 'Quantities', ids: ['plan:ts-0001-aa', 'plan:ts-0002-bb'], reason: 'both parse amounts' },
    { name: 'Dates', ids: ['plan:ts-0003-cc'], reason: 'they format a date' },
  ],
  rest: 'hide',
  source: { kind: 'agent', agent: 'claude-haiku', model: 'haiku' },
  at: '2026-11-28T10:00:00Z',
}

describe('the name of a snapshot', () => {
  test.each([
    ['', 'needs a name'],
    ['   ', 'needs a name'],
    ['a/b', '`/`'],
    ['a\\b', '`/`'],
    ['..', 'cannot name a snapshot'],
    ['.', 'cannot name a snapshot'],
    ['.hidden', 'starts with a dot'],
    ['tab\there', 'control character'],
    ['x'.repeat(65), '64 or fewer'],
  ])('%j is refused in plain words before any call', (name, words) => {
    expect(snapshotNameProblem(name)).toContain(words)
  })

  test.each(['Related code', 'Pantry groups, Nov 14', 'v1.2 (draft)', 'é'.repeat(64)])('%j is a name', (name) => {
    expect(snapshotNameProblem(name)).toBeNull()
  })
})

describe('the lens as a snapshot keeps it', () => {
  test('the wire form holds the groups, reasons, rest, source and stamp, and nothing of the board', () => {
    expect(snapshotOfLens(lens)).toEqual({
      title: 'Related code',
      groups: lens.groups.map((group) => ({ name: group.name, ids: [...group.ids], reason: group.reason })),
      rest: 'hide',
      source: { kind: 'agent', agent: 'claude-haiku', model: 'haiku' },
      at: '2026-11-28T10:00:00Z',
    })
    expect(snapshotOfLens({ ...lens, source: { kind: 'external' } }).source).toEqual({ kind: 'external' })
  })

  test('a lens read from a file is cleaned again as the agent\'s words: no control characters, cut to the caps', () => {
    const dirty = snapshotOfLens(lens)
    const read = lensOfSnapshot({
      ...dirty,
      title: `a\nb${'t'.repeat(100)}`,
      groups: [{ name: 'n\u0007ame', ids: ['plan:a'], reason: 'r'.repeat(700) }],
    })
    expect(read.title).toBe(`a b${'t'.repeat(77)}`)
    expect(read.groups[0]!.name).toBe('name')
    expect(read.groups[0]!.reason).toHaveLength(600)
    expect(read.groups[0]!.ids).toEqual(['plan:a'])
  })
})

describe('over the owner', () => {
  test('Save snapshot writes the lens under a name, and Snapshots lists it with its time and agent', async () => {
    const world = new FieldWorld()
    const path = await saveSnapshot(world.owner, BOARD, '  Related code ', lens, false)
    expect(path).toContain('snapshots/Related code.json')
    expect(world.callsTo('task.save_snapshot')).toEqual([
      { board: BOARD, name: 'Related code', lens: snapshotOfLens(lens) },
    ])
    const { snapshots, problems } = await loadSnapshots(world.owner, BOARD)
    expect(problems).toEqual([])
    expect(snapshots).toMatchObject([{ name: 'Related code', groups: 2, tasks: 3 }])
    expect(snapshots[0]!.source).toEqual({ kind: 'agent', agent: 'claude-haiku', model: 'haiku' })
  })

  test('opening a snapshot gives the same lens, and the time it was saved', async () => {
    const world = new FieldWorld()
    await saveSnapshot(world.owner, BOARD, 'mine', lens, false)
    const opened = await openSnapshot(world.owner, BOARD, 'mine')
    expect(opened.lens).toEqual(lens)
    expect(opened.name).toBe('mine')
    expect(new Date(opened.savedAt).getTime()).toBe(world.snapshots.get('mine')!.saved_at_ms)
  })

  test('a name that is not a file name is refused before the owner is called', async () => {
    const world = new FieldWorld()
    await expect(saveSnapshot(world.owner, BOARD, 'a/b', lens, false)).rejects.toThrow('`/`')
    expect(world.callsTo('task.save_snapshot')).toEqual([])
  })

  test('the owner\'s refusal of a name already taken is the words that come back', async () => {
    const world = new FieldWorld()
    await saveSnapshot(world.owner, BOARD, 'mine', lens, false)
    await expect(saveSnapshot(world.owner, BOARD, 'mine', lens, false)).rejects.toThrow('already there')
    await saveSnapshot(world.owner, BOARD, 'mine', lens, true)
    expect(world.callsTo('task.save_snapshot').at(-1)).toMatchObject({ overwrite: true })
  })

  test('Snapshots lists the newest first, and a file that could not be read is a sentence of its own', async () => {
    const world = new FieldWorld()
    await saveSnapshot(world.owner, BOARD, 'old', lens, false)
    await saveSnapshot(world.owner, BOARD, 'new', lens, false)
    world.snapshotProblems = ['junk.json: it is not a snapshot']
    const { snapshots, problems } = await loadSnapshots(world.owner, BOARD)
    expect(snapshots.map((entry) => entry.name)).toEqual(['new', 'old'])
    expect(problems).toEqual(['junk.json: it is not a snapshot'])
  })

  test('a snapshot is deleted', async () => {
    const world = new FieldWorld()
    await saveSnapshot(world.owner, BOARD, 'mine', lens, false)
    await deleteSnapshot(world.owner, BOARD, 'mine')
    expect((await loadSnapshots(world.owner, BOARD)).snapshots).toEqual([])
  })
})

describe('the line of the menu', () => {
  test('says it is a lens, when it was saved and by whom', () => {
    const line = snapshotLine({
      name: 'mine',
      saved_at_ms: Date.parse('2026-11-28T10:44:00Z'),
      source: { kind: 'agent', agent: 'claude-haiku', model: 'haiku' },
      groups: 2,
      tasks: 3,
    })
    expect(line).toMatch(/^a lens · saved \d\d:\d\d(\s[AP]M)? · by claude-haiku \(haiku\)$/)
    expect(snapshotLine({ name: 'x', saved_at_ms: 0, source: { kind: 'external' }, groups: 1, tasks: 1 })).toContain(
      'by external client',
    )
  })
})
