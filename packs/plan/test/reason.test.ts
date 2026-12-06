import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { call, EPIC_FILE, fileVersion, makeRepo } from './helpers.ts'

const EPICS = '.collide/planning/epics'
const FOLDER = 'ep-001-aa-alpha'
const TASK_FILE = `${FOLDER}/tasks/ts-0001-aa-work.md`
const QUESTION_FILE = `${FOLDER}/questions/qu-0001-aa-why.md`
/** Spike records live under `.collide/planning/spikes`, beside the epics folder the fixture writes in. */
const SPIKE_FILE = '../spikes/sp-0001-aa-try/record.md'
const PROPOSAL_FILE = `${FOLDER}/proposals/pr-0001-aa-plan.md`

type Row = Record<string, any>

const TODAY = '2026-12-06'
const person = { kind: 'person', at: TODAY }
const agent = { kind: 'agent', at: TODAY, run: 'R-7' }
const loneAgent = { kind: 'agent', at: TODAY }

const doc = (kind: string, id: string, status: string, extra = '', body = ''): string =>
  `---\nid: ${id}\nkind: ${kind}\nstatus: ${status}\ntitle: "Made-up ${kind}"\nowners: []\nlinks: []\n` +
  `${extra}---\n\n${body}`
const FEATURES = '## Features\n\n### Packs\n- **F1 Trust**: ask.\n'
const task = (status: string, extra = ''): string => doc('task', 'ts-0001-aa', status, extra, '## Goal\n')

const repoOf = (files: Record<string, string>): string => makeRepo({ [`${FOLDER}/epic.md`]: EPIC_FILE, ...files })
const read = (root: string, file: string): string => readFileSync(join(root, EPICS, file), 'utf8')
const lines = (text: string): string[] => text.split('\n')

/** One `apply` of `op` on the item in `file`, as `actor` (none when null), against the file's current version. */
const send = (root: string, file: string, id: string, args: Row, actor: Row | null, version?: string) =>
  call(root, 'apply', {
    op: 'setStatus',
    id,
    args,
    version: version ?? fileVersion(join(root, EPICS, file)),
    ...(actor === null ? {} : { actor }),
  })
const onTask = (root: string, args: Row, actor: Row | null = person) =>
  send(root, TASK_FILE, 'ts-0001-aa', args, actor)

const MOVE_KEYS = ['reason', 'moved_from', 'moved_by', 'moved_at']
const moveLines = (text: string): string[] =>
  lines(text).filter((line) => MOVE_KEYS.some((key) => line.startsWith(`${key}:`)))

describe('setStatus takes a reason', () => {
  test('a person writes the four fields with the status, and no other line changes', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, { category: 'ready', reason: 'the review found a gap' })
    expect(result).toMatchObject({
      outcome: 'ok',
      task: {
        state: { status: 'ready' },
        fields: {
          reason: 'the review found a gap',
          moved_from: 'review',
          moved_by: 'person',
          moved_at: TODAY,
        },
      },
    })
    const added = lines(read(root, TASK_FILE)).filter((line) => !lines(before).includes(line))
    expect(added.sort()).toEqual([
      'moved_at: "2026-12-06"',
      'moved_by: "person"',
      'moved_from: "review"',
      'reason: "the review found a gap"',
      'status: ready',
    ])
    expect(lines(before).filter((line) => !lines(read(root, TASK_FILE)).includes(line))).toEqual(['status: review'])
  })

  test('a reason is quoted, so a colon or a hash in it reads back as the text', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const text = 'blocked: see #12, "quoted"'
    const { result } = await onTask(root, { category: 'active', reason: text })
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { reason: text } } })
  })

  test('a 200-character reason is written', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const reason = 'r'.repeat(200)
    const { result } = await onTask(root, { category: 'active', reason })
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { reason } } })
  })

  test.each([
    ['a 201-character one', 'r'.repeat(201)],
    ['an empty one', ''],
    ['one with a line break', 'one\ntwo'],
    ['one with a tab', 'one\ttwo'],
    ['one with a space at the start', ' lead'],
    ['one with a space at the end', 'trail '],
    ['one that is no text', 7],
  ])('%s is refused, names reason, and writes nothing', async (_name, reason) => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, { category: 'active', reason })
    const message = expect.stringContaining('reason must be text of 1 to 200')
    expect(result).toMatchObject({ outcome: 'refused', message })
    expect(read(root, TASK_FILE)).toBe(before)
  })

  test('a move to the status the item has stays nothing, with a reason too', async () => {
    const root = repoOf({ [TASK_FILE]: task('active') })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, { category: 'active', reason: 'again' })
    expect(result).toMatchObject({ outcome: 'ok', files: [], items: [] })
    expect(read(root, TASK_FILE)).toBe(before)
  })

  test('a stale version is a conflict, and nothing is written', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const stale = fileVersion(join(root, EPICS, TASK_FILE))
    writeFileSync(join(root, EPICS, TASK_FILE), task('review', 'note: changed\n'))
    const changed = read(root, TASK_FILE)
    const { result } = await send(root, TASK_FILE, 'ts-0001-aa', { category: 'ready', reason: 'late' }, person, stale)
    expect(result).toMatchObject({ outcome: 'conflict' })
    expect(read(root, TASK_FILE)).toBe(changed)
  })

  test('a call with no actor is a person: moved_by is person, and there is no moved_at', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const { result } = await onTask(root, { category: 'ready', reason: 'no actor' }, null)
    expect(result).toMatchObject({ outcome: 'ok' })
    expect(moveLines(read(root, TASK_FILE)).sort()).toEqual([
      'moved_by: "person"',
      'moved_from: "review"',
      'reason: "no actor"',
    ])
  })

  test('the kinds that have words of their own take a reason too, and moved_from is a category', async () => {
    const root = repoOf({
      [QUESTION_FILE]: doc('question', 'qu-0001-aa', 'open', '', '## Question\n'),
      [SPIKE_FILE]: doc('spike', 'sp-0001-aa', 'results', '', '## Question\n'),
      [PROPOSAL_FILE]: doc('proposal', 'pr-0001-aa', 'draft', '', FEATURES),
    })
    const question = await send(root, QUESTION_FILE, 'qu-0001-aa', { status: 'dropped', reason: 'moot' }, person)
    expect(question.result).toMatchObject({ outcome: 'ok', task: { fields: { reason: 'moot', moved_from: 'ready' } } })
    const spike = await send(root, SPIKE_FILE, 'sp-0001-aa', { status: 'running', reason: 'one more' }, person)
    expect(spike.result).toMatchObject({
      outcome: 'ok',
      task: { fields: { reason: 'one more', moved_from: 'review' } },
    })
    const proposal = await send(root, PROPOSAL_FILE, 'pr-0001-aa', { status: 'proposed', reason: 'ready' }, person)
    expect(proposal.result).toMatchObject({
      outcome: 'ok',
      task: { fields: { reason: 'ready', moved_from: 'active' } },
    })
  })

  test('a reason on a move to done is refused: done keeps none', async () => {
    const root = repoOf({ [TASK_FILE]: task('review') })
    const { result } = await onTask(root, { category: 'done', reason: 'finished' })
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('keeps no reason') })
  })
})

describe('a run\'s agent gives a reason to move an item out of done', () => {
  test('without one the move is refused, the message names reason, and nothing is written', async () => {
    const root = repoOf({ [TASK_FILE]: task('done') })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, { category: 'active' }, agent)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('reason') })
    expect(read(root, TASK_FILE)).toBe(before)
  })

  test('with one it is written, and moved_by names the run', async () => {
    const root = repoOf({ [TASK_FILE]: task('done') })
    const { result } = await onTask(root, { category: 'active', reason: 'the test still fails' }, agent)
    expect(result).toMatchObject({
      outcome: 'ok',
      task: {
        state: { status: 'active' },
        fields: { reason: 'the test still fails', moved_from: 'done', moved_by: 'run R-7', moved_at: TODAY },
      },
    })
  })

  test('an agent with no run is called agent', async () => {
    const root = repoOf({ [TASK_FILE]: task('done') })
    const { result } = await onTask(root, { category: 'active', reason: 'again' }, loneAgent)
    expect(result).toMatchObject({ outcome: 'ok', task: { fields: { moved_by: 'agent' } } })
  })

  test('a move from ready to active needs none and is applied', async () => {
    const root = repoOf({ [TASK_FILE]: task('ready') })
    const { result } = await onTask(root, { category: 'active' }, agent)
    expect(result).toMatchObject({ outcome: 'ok', task: { state: { status: 'active' } } })
    expect(moveLines(read(root, TASK_FILE))).toEqual([])
  })

  test('a move that stays in done needs none: a spike goes from concluded to concluded as nothing', async () => {
    const root = repoOf({ [SPIKE_FILE]: doc('spike', 'sp-0001-aa', 'concluded', '', '## Question\n') })
    const { result } = await send(root, SPIKE_FILE, 'sp-0001-aa', { status: 'concluded' }, agent)
    expect(result).toMatchObject({ outcome: 'ok', files: [] })
  })

  test('the rule reads the category: an agent moving an accepted proposal to superseded gives a reason', async () => {
    const root = repoOf({
      [PROPOSAL_FILE]: doc('proposal', 'pr-0001-aa', 'accepted', '', FEATURES),
    })
    const refused = await send(root, PROPOSAL_FILE, 'pr-0001-aa', { status: 'superseded' }, agent)
    expect(refused.result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('reason') })
    const moved = await send(root, PROPOSAL_FILE, 'pr-0001-aa', { status: 'superseded', reason: 'replaced' }, agent)
    expect(moved.result).toMatchObject({ outcome: 'ok', task: { fields: { reason: 'replaced', moved_from: 'done' } } })
  })

  test('a person moves an item out of done with none, and neither field is written', async () => {
    const root = repoOf({ [TASK_FILE]: task('done') })
    const { result } = await onTask(root, { category: 'active' }, person)
    expect(result).toMatchObject({ outcome: 'ok', task: { state: { status: 'active' } } })
    expect(moveLines(read(root, TASK_FILE))).toEqual([])
  })
})

describe('what a later move does to the fields', () => {
  const MOVED = 'reason: "first"\nmoved_from: "review"\nmoved_by: "person"\nmoved_at: "2026-12-01"\n'

  test('a move with no reason leaves them as they were', async () => {
    const root = repoOf({ [TASK_FILE]: task('ready', MOVED) })
    const { result } = await onTask(root, { category: 'active' })
    expect(result).toMatchObject({
      outcome: 'ok',
      task: { fields: { reason: 'first', moved_from: 'review', moved_by: 'person', moved_at: '2026-12-01' } },
    })
  })

  test('a move with a reason replaces all four', async () => {
    const root = repoOf({ [TASK_FILE]: task('ready', MOVED) })
    const { result } = await onTask(root, { category: 'active', reason: 'second' }, agent)
    expect(result).toMatchObject({
      outcome: 'ok',
      task: { fields: { reason: 'second', moved_from: 'ready', moved_by: 'run R-7', moved_at: TODAY } },
    })
    expect(moveLines(read(root, TASK_FILE))).toHaveLength(4)
  })

  test('a reason with no date removes the old moved_at, so the four stay one move', async () => {
    const root = repoOf({ [TASK_FILE]: task('ready', MOVED) })
    await onTask(root, { category: 'active', reason: 'second' }, null)
    expect(moveLines(read(root, TASK_FILE)).sort()).toEqual([
      'moved_by: "person"',
      'moved_from: "ready"',
      'reason: "second"',
    ])
  })

  test('a move to done removes all four, and no other line', async () => {
    const root = repoOf({ [TASK_FILE]: task('review', MOVED) })
    const before = read(root, TASK_FILE)
    const { result } = await onTask(root, { category: 'done' })
    expect(result).toMatchObject({ outcome: 'ok', task: { state: { status: 'done' } } })
    expect(read(root, TASK_FILE)).toBe(before.replace(MOVED, '').replace('status: review', 'status: done'))
  })

  test('an item with only some of the four loses those on a move to done', async () => {
    const root = repoOf({ [TASK_FILE]: task('review', 'reason: "first"\nnote: keep\n') })
    await onTask(root, { category: 'done' })
    expect(read(root, TASK_FILE)).toContain('note: keep\n')
    expect(moveLines(read(root, TASK_FILE))).toEqual([])
  })

  test('a field written in a form the provider does not edit is refused with the line quoted', async () => {
    const root = repoOf({ [TASK_FILE]: task('review', 'reason: >\n  folded\n') })
    const { result } = await onTask(root, { category: 'ready', reason: 'new' })
    const message = expect.stringContaining('not in a form the provider edits')
    expect(result).toMatchObject({ outcome: 'refused', message })
  })

  test('accepting a proposal removes the four as well', async () => {
    const root = repoOf({
      [PROPOSAL_FILE]: doc('proposal', 'pr-0001-aa', 'proposed', MOVED, FEATURES),
    })
    const accepted = await call(root, 'apply', {
      op: 'accept',
      id: 'pr-0001-aa',
      args: {},
      version: fileVersion(join(root, EPICS, PROPOSAL_FILE)),
      actor: person,
    })
    expect(accepted.result).toMatchObject({ outcome: 'ok', task: { state: { status: 'accepted' } } })
    expect(moveLines(read(root, PROPOSAL_FILE))).toEqual([])
  })
})

describe('initialize declares reason on setStatus', () => {
  const declared = async (): Promise<Row> => (await call(repoOf({}), 'initialize')).result as Row
  const reasonOf = (op: Row): Row => op.args.properties.reason

  test('the provider\'s setStatus takes reason of 1 to 200 characters', async () => {
    const op = (await declared()).ops.find((candidate: Row) => candidate.name === 'setStatus')
    expect(reasonOf(op)).toMatchObject({ type: 'string', minLength: 1, maxLength: 200 })
  })

  test.each(['proposal', 'spike', 'question'])('the setStatus of a %s takes it too', async (name) => {
    const kind = (await declared()).kinds.find((candidate: Row) => candidate.name === name)
    const op = kind.ops.find((candidate: Row) => candidate.name === 'setStatus')
    expect(reasonOf(op)).toMatchObject({ type: 'string', minLength: 1, maxLength: 200 })
  })
})
