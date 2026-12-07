import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { call, EPIC_FILE, fileVersion, makeRepo } from './helpers.ts'

// The `wait` op (0.10, Task flow, "Waiting on"): an item in active or review may carry `waiting` and `clears`, and the
// provider writes `waiting_by` from the actor.

const EPICS = '.collide/planning/epics'
const FOLDER = 'ep-001-aa-alpha'
const EPIC_PATH = `${FOLDER}/epic.md`
const TASK_FILE = `${FOLDER}/tasks/ts-0001-aa-work.md`
const PROPOSAL_FILE = `${FOLDER}/proposals/pr-0001-aa-plan.md`

type Row = Record<string, any>

const TODAY = '2026-12-06'
const person = { kind: 'person', at: TODAY }
const agent = { kind: 'agent', at: TODAY, run: 'R-7' }
const loneAgent = { kind: 'agent', at: TODAY }

const doc = (kind: string, id: string, status: string, extra = '', body = '## Goal\n'): string =>
  `---\nid: ${id}\nkind: ${kind}\nstatus: ${status}\ntitle: "Made-up ${kind}"\nowners: []\nlinks: []\n` +
  `${extra}---\n\n${body}`
const task = (status: string, extra = ''): string => doc('task', 'ts-0001-aa', status, extra)

const repoOf = (files: Record<string, string>): string => makeRepo({ [EPIC_PATH]: EPIC_FILE, ...files })
const read = (root: string, file: string): string => readFileSync(join(root, EPICS, file), 'utf8')
const lines = (text: string): string[] => text.split('\n')
const pairLines = (text: string): string[] =>
  lines(text).filter((line) => /^(waiting|clears|waiting_by):/.test(line))

/** One `wait` on the item in `file`, as `actor` (none when null), against the file's current version. */
const wait = (root: string, file: string, id: string, args: Row, actor: Row | null = person) =>
  call(root, 'apply', {
    op: 'wait',
    id,
    args,
    version: fileVersion(join(root, EPICS, file)),
    ...(actor === null ? {} : { actor }),
  })
const onTask = (root: string, args: Row, actor: Row | null = person) => wait(root, TASK_FILE, 'ts-0001-aa', args, actor)

const GOOD = { waiting: 'person', clears: 'Merge the pull request' }

describe('wait writes the pair', () => {
  test('on a review item: waiting, clears and waiting_by, and no other line changes', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, GOOD)
    expect(result).toMatchObject({
      outcome: 'ok',
      task: {
        state: { status: 'review' },
        fields: { waiting: 'person', clears: 'Merge the pull request', waiting_by: 'person' },
      },
    })
    expect(lines(read(root, TASK_FILE)).filter((line) => !lines(before).includes(line)).sort()).toEqual([
      'clears: "Merge the pull request"',
      'waiting: "person"',
      'waiting_by: "person"',
    ])
    expect(lines(before).filter((line) => !lines(read(root, TASK_FILE)).includes(line))).toEqual([])
  })

  test('on an active item', async () => {
    const root = repoOf({ [TASK_FILE]: task('active') })
    const { result } = await onTask(root, { waiting: 'external', clears: 'The vendor answers' })
    expect(result).toMatchObject({
      outcome: 'ok',
      task: { state: { status: 'active' }, fields: { waiting: 'external', clears: 'The vendor answers' } },
    })
  })

  test('on an epic in active', async () => {
    const root = repoOf({})
    const { result } = await wait(root, EPIC_PATH, 'ep-001-aa', { waiting: 'agent', clears: 'The build ends' })
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { waiting: 'agent', waiting_by: 'person' } } })
    expect(pairLines(read(root, EPIC_PATH)).sort()).toEqual([
      'clears: "The build ends"',
      'waiting: "agent"',
      'waiting_by: "person"',
    ])
  })

  test.each(['person', 'agent', 'external'])('%s is a word waiting takes', async (waiting) => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const { result } = await onTask(root, { waiting, clears: 'Anything' })
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { waiting } } })
  })

  test('replaces an earlier pair, and does not repeat a line', async () => {
    const earlier = 'waiting: "external"\nclears: "Old text"\nwaiting_by: "agent"\n'
    const root = repoOf({ [TASK_FILE]: task('review', earlier) })
    const { result } = await onTask(root, GOOD)
    expect(result).toMatchObject({ outcome: 'ok' })
    expect(pairLines(read(root, TASK_FILE)).sort()).toEqual([
      'clears: "Merge the pull request"',
      'waiting: "person"',
      'waiting_by: "person"',
    ])
  })

  test('the same pair from the same actor changes nothing', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    expect((await onTask(root, GOOD)).result).toMatchObject({ outcome: 'ok' })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, GOOD)
    expect(result).toMatchObject({ outcome: 'ok', files: [], items: [] })
    expect(read(root, TASK_FILE)).toBe(before)
  })

  test('clears is quoted, so a colon, a hash or a quote in it reads back as the text', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const clears = 'Reply: see #12, "quoted"'
    const { result } = await onTask(root, { waiting: 'person', clears })
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { clears } } })
  })

  test('a 200-character clears is written', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const clears = 'c'.repeat(200)
    const { result } = await onTask(root, { waiting: 'person', clears })
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { clears } } })
  })
})

describe('wait is refused', () => {
  test.each(['ready', 'done', 'dropped'])('on a %s item, names the category and writes nothing', async (status) => {
    const root = repoOf({ [TASK_FILE]: task(status) })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, GOOD)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining(status) })
    expect(read(root, TASK_FILE)).toBe(before)
  })

  test('on a proposal, in words that say wait is for a task or an epic', async () => {
    const proposal = doc('proposal', 'pr-0001-aa', 'draft', '', '## Features\n\n### Packs\n- **F1 Trust**: ask.\n')
    const root = repoOf({ [PROPOSAL_FILE]: proposal })
    const { result } = await wait(root, PROPOSAL_FILE, 'pr-0001-aa', GOOD)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('task or an epic') })
  })

  test.each([
    ['a word outside the three', { waiting: 'someone', clears: 'x' }, 'waiting'],
    ['an empty waiting', { waiting: '', clears: 'x' }, 'waiting'],
    ['a waiting that is no text', { waiting: 4, clears: 'x' }, 'waiting'],
    ['an empty clears', { waiting: 'person', clears: '' }, 'clears'],
    ['a 201-character clears', { waiting: 'person', clears: 'c'.repeat(201) }, 'clears'],
    ['a clears with a line break', { waiting: 'person', clears: 'one\ntwo' }, 'clears'],
    ['a clears with a tab', { waiting: 'person', clears: 'one\ttwo' }, 'clears'],
    ['a clears with a space at the start', { waiting: 'person', clears: ' lead' }, 'clears'],
    ['a clears with a space at the end', { waiting: 'person', clears: 'trail ' }, 'clears'],
    ['a clears that is no text', { waiting: 'person', clears: 7 }, 'clears'],
    ['waiting without clears', { waiting: 'person' }, 'clears'],
    ['clears without waiting', { clears: 'x' }, 'waiting'],
    ['no argument at all', {}, 'waiting'],
    ['an argument it does not take', { ...GOOD, reason: 'why' }, 'reason'],
  ])('with %s, naming the argument, and writes nothing', async (_name, args, named) => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, args)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining(named) })
    expect(read(root, TASK_FILE)).toBe(before)
  })
})

describe('who waits is written as waiting_by', () => {
  test('a person is person', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const { result } = await onTask(root, GOOD, person)
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { waiting_by: 'person' } } })
  })

  test('a call with no actor is a person', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const { result } = await onTask(root, GOOD, null)
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { waiting_by: 'person' } } })
  })

  test('the agent of a run is applied, and waiting_by names the run', async () => {
    const root = repoOf({ [TASK_FILE]: task('active') })
    const { result } = await onTask(root, GOOD, agent)
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { waiting: 'person', waiting_by: 'run R-7' } } })
  })

  test('an agent with no run is agent', async () => {
    const root = repoOf({ [TASK_FILE]: task('active') })
    const { result } = await onTask(root, GOOD, loneAgent)
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { waiting_by: 'agent' } } })
  })
})

describe('wait in the provider', () => {
  test('is declared with its two arguments, both required', async () => {
    const { result } = await call(repoOf({}), 'initialize')
    const op = (result?.ops as Row[]).find((candidate) => candidate.name === 'wait')
    expect(op?.args).toMatchObject({
      required: ['waiting', 'clears'],
      additionalProperties: false,
      properties: { waiting: { enum: ['person', 'agent', 'external'] }, clears: { minLength: 1, maxLength: 200 } },
    })
  })
})
