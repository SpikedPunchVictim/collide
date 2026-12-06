import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { diffOf } from '../src/changes.ts'
import { readItem } from '../src/item.ts'
import { call, EPIC_FILE, fileVersion, tempDir } from './helpers.ts'

// Stage 6d, 0.10 Task flow: `folded-into` and `carries` join a task to a task, and `supersedes` also joins a task to
// a task and a question to a question. None blocks.

const EPICS = '.collide/planning/epics'
const FOLDER = 'ep-001-aa-alpha'
const SPIKES = '.collide/planning/spikes'

type Row = Record<string, any>

const doc = (kind: string, id: string, status: string, links: string, body: string): string =>
  `---\nid: ${id}\nkind: ${kind}\nstatus: ${status}\ntitle: "Made-up ${kind}"\nowners: []\n${links}---\n\n${body}`
const task = (id: string, links = 'links: []\n'): string => doc('task', id, 'ready', links, '## Goal\n')
const question = (id: string, links = 'links: []\n'): string => doc('question', id, 'open', links, '## Question\n')
const proposal = (id: string): string => doc('proposal', id, 'draft', 'links: []\n', '## Context\n')
const spike = (id: string): string => doc('spike', id, 'planned', 'links: []\n', '# Made-up spike\n')
const linksOf = (...pairs: Array<[string, string]>): string =>
  `links:\n${pairs.map(([type, to]) => `  - { type: ${type}, to: ${to} }\n`).join('')}`

const FILES: Record<string, string> = {
  'ep-001-aa': `${EPICS}/${FOLDER}/epic.md`,
  'ts-0001-aa': `${EPICS}/${FOLDER}/tasks/ts-0001-aa-one.md`,
  'ts-0002-bb': `${EPICS}/${FOLDER}/tasks/ts-0002-bb-two.md`,
  'ts-0003-cc': `${EPICS}/${FOLDER}/tasks/ts-0003-cc-three.md`,
  'qu-0001-aa': `${EPICS}/${FOLDER}/questions/qu-0001-aa-why.md`,
  'qu-0002-bb': `${EPICS}/${FOLDER}/questions/qu-0002-bb-how.md`,
  'pr-0001-aa': `${EPICS}/${FOLDER}/proposals/pr-0001-aa-plan.md`,
  'pr-0002-bb': `${EPICS}/${FOLDER}/proposals/pr-0002-bb-old.md`,
  'sp-0001-aa': `${SPIKES}/sp-0001-aa-demo/record.md`,
  'sp-0002-bb': `${SPIKES}/sp-0002-bb-old/record.md`,
}

/** A repository with two or three tasks, two questions, two proposals, two spikes and an epic, and `own` changes. */
const world = (own: Record<string, string> = {}): string => {
  const files: Record<string, string> = {
    'ep-001-aa': EPIC_FILE,
    'ts-0001-aa': task('ts-0001-aa'),
    'ts-0002-bb': task('ts-0002-bb'),
    'ts-0003-cc': task('ts-0003-cc'),
    'qu-0001-aa': question('qu-0001-aa'),
    'qu-0002-bb': question('qu-0002-bb'),
    'pr-0001-aa': proposal('pr-0001-aa'),
    'pr-0002-bb': proposal('pr-0002-bb'),
    'sp-0001-aa': spike('sp-0001-aa'),
    'sp-0002-bb': spike('sp-0002-bb'),
    ...own,
  }
  const root = tempDir()
  for (const [id, text] of Object.entries(files)) {
    const path = join(root, FILES[id] as string)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  return root
}

const read = (root: string, id: string): string => readFileSync(join(root, FILES[id] as string), 'utf8')
const link = (root: string, id: string, args: Record<string, unknown>) =>
  call(root, 'apply', { op: 'link', id, version: fileVersion(join(root, FILES[id] as string)), args })
const stored = (result: Row | undefined) => (result?.task.links as Row[]).filter((entry) => entry.type !== 'part-of')

describe('link carries and folded-into', () => {
  test.each(['carries', 'folded-into'])('%s from a task to a task is stored, and the file reads back', async (type) => {
    const root = world()
    const before = read(root, 'ts-0001-aa')
    const { result } = await link(root, 'ts-0001-aa', { type, to: 'ts-0002-bb' })
    expect(result).toMatchObject({ outcome: 'ok', files: [FILES['ts-0001-aa']] })
    expect(stored(result)).toEqual([{ type, to: 'ts-0002-bb' }])
    expect(read(root, 'ts-0001-aa')).toBe(before.replace('links: []\n', linksOf([type, 'ts-0002-bb'])))
    expect((await call(root, 'list')).invalid).toEqual([])
  })

  test.each(['carries', 'folded-into'])('%s twice to the same task writes nothing the second time', async (type) => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', linksOf([type, 'ts-0002-bb'])) })
    const before = read(root, 'ts-0001-aa')
    const { result } = await link(root, 'ts-0001-aa', { type, to: 'ts-0002-bb' })
    expect(result).toMatchObject({ outcome: 'ok', files: [], items: [] })
    expect(read(root, 'ts-0001-aa')).toBe(before)
  })

  test('an item may carry several tasks', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', linksOf(['carries', 'ts-0002-bb'])) })
    const { result } = await link(root, 'ts-0001-aa', { type: 'carries', to: 'ts-0003-cc' })
    expect(stored(result)).toEqual([
      { type: 'carries', to: 'ts-0002-bb' },
      { type: 'carries', to: 'ts-0003-cc' },
    ])
  })

  test('a task folded once is refused a second fold, naming the first target, and writes nothing', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', linksOf(['folded-into', 'ts-0002-bb'])) })
    const before = read(root, 'ts-0001-aa')
    const { result } = await link(root, 'ts-0001-aa', { type: 'folded-into', to: 'ts-0003-cc' })
    expect(result).toMatchObject({
      outcome: 'refused',
      message: expect.stringContaining('already folded into ts-0002-bb'),
    })
    expect(read(root, 'ts-0001-aa')).toBe(before)
  })

  test.each(['carries', 'folded-into'])('%s to the item itself is refused', async (type) => {
    const root = world()
    const { result } = await link(root, 'ts-0001-aa', { type, to: 'ts-0001-aa' })
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('ts-0001-aa cannot') })
    expect(result?.message).toContain('itself')
  })

  test.each([
    ['carries', 'carry'],
    ['folded-into', 'fold into'],
  ])('%s to an id no file has is refused', async (type, verb) => {
    const root = world()
    const { result } = await link(root, 'ts-0001-aa', { type, to: 'ts-0099-zz' })
    expect(result).toMatchObject({
      outcome: 'refused',
      message: expect.stringContaining(`there is no item ts-0099-zz to ${verb}`),
    })
  })

  test.each(['carries', 'folded-into'])('%s names an item, not a feature', async (type) => {
    const root = world()
    const { result } = await link(root, 'ts-0001-aa', { type, to: 'pr-0001-aa#F1' })
    expect(result).toMatchObject({
      outcome: 'refused',
      message: expect.stringContaining(`${type} names an item, not a feature`),
    })
  })

  test.each(['carries', 'folded-into'])('%s from a non-task is refused with the rule', async (type) => {
    for (const [id, what] of [
      ['ep-001-aa', 'an epic'],
      ['pr-0001-aa', 'a proposal'],
      ['sp-0001-aa', 'a spike'],
      ['qu-0001-aa', 'a question'],
    ] as const) {
      const root = world()
      const before = read(root, id)
      const { result } = await link(root, id, { type, to: 'ts-0001-aa' })
      expect(result).toMatchObject({
        outcome: 'refused',
        message: expect.stringContaining(`${id} is ${what}; ${type} links a task to a task`),
      })
      expect(read(root, id)).toBe(before)
    }
  })

  test.each(['carries', 'folded-into'])('%s to a non-task is refused with the rule', async (type) => {
    for (const [to, what] of [
      ['ep-001-aa', 'an epic'],
      ['pr-0001-aa', 'a proposal'],
      ['sp-0001-aa', 'a spike'],
      ['qu-0001-aa', 'a question'],
    ] as const) {
      const root = world()
      const before = read(root, 'ts-0001-aa')
      const { result } = await link(root, 'ts-0001-aa', { type, to })
      expect(result).toMatchObject({
        outcome: 'refused',
        message: expect.stringContaining(`${to} is ${what}; ${type} links a task to a task`),
      })
      expect(read(root, 'ts-0001-aa')).toBe(before)
    }
  })

  test('a link type that is not stored is still refused', async () => {
    const root = world()
    const { result, error } = await link(root, 'ts-0001-aa', { type: 'folds-into', to: 'ts-0002-bb' })
    expect(`${result?.message ?? ''}${error?.message ?? ''}`).toContain('type must be')
  })

  test('blocking is unchanged: a task that carries or is folded into another is still ready', async () => {
    const root = world({
      'ts-0001-aa': task('ts-0001-aa', linksOf(['carries', 'ts-0002-bb'], ['folded-into', 'ts-0003-cc'])),
    })
    const { tasks } = (await call(root, 'list')).result as Row
    const one = (tasks as Row[]).find((candidate) => candidate.id === 'ts-0001-aa') as Row
    expect(one.state).toEqual({ status: 'ready', category: 'ready' })
    expect(one.links.filter((entry: Row) => entry.type !== 'part-of')).toEqual([
      { type: 'carries', to: 'ts-0002-bb' },
      { type: 'folded-into', to: 'ts-0003-cc' },
    ])
  })
})

describe('link supersedes', () => {
  test.each([
    ['ts-0001-aa', 'ts-0002-bb'],
    ['qu-0001-aa', 'qu-0002-bb'],
    ['pr-0001-aa', 'pr-0002-bb'],
    ['sp-0001-aa', 'sp-0002-bb'],
  ])('from %s to %s is stored', async (id, to) => {
    const root = world()
    const { result } = await link(root, id, { type: 'supersedes', to })
    expect(result).toMatchObject({ outcome: 'ok' })
    expect(stored(result)).toEqual([{ type: 'supersedes', to }])
    expect((await call(root, 'list')).invalid).toEqual([])
  })

  test.each([
    ['ts-0001-aa', 'qu-0001-aa', 'a task', 'a question'],
    ['qu-0001-aa', 'ts-0001-aa', 'a question', 'a task'],
    ['ts-0001-aa', 'pr-0001-aa', 'a task', 'a proposal'],
    ['sp-0001-aa', 'ts-0001-aa', 'a spike', 'a task'],
    ['ep-001-aa', 'ep-001-aa', 'an epic', 'an epic'],
  ])('from %s to %s is refused, and the rule names all four pairs', async (id, to) => {
    const root = world()
    const before = read(root, id)
    const { result } = await link(root, id, { type: 'supersedes', to })
    expect(result).toMatchObject({
      outcome: 'refused',
      message: expect.stringContaining(
        'supersedes links a proposal to a proposal, a spike to a spike, a task to a task, or a question to a question',
      ),
    })
    expect(read(root, id)).toBe(before)
  })

  test.each(['ts-0001-aa', 'qu-0001-aa'])('%s cannot supersede itself', async (id) => {
    const root = world()
    const { result } = await link(root, id, { type: 'supersedes', to: id })
    expect(result).toMatchObject({ outcome: 'refused', message: `${id} cannot supersede itself` })
  })
})

describe('readItem over the new link types', () => {
  const valid = { id: 'ts-0001-aa', kind: 'task', status: 'ready', title: 'Made-up item' }

  test('folded-into and carries are read from frontmatter into the links list', () => {
    const links = [
      { type: 'folded-into', to: 'ts-0002-bb' },
      { type: 'carries', to: 'ts-0003-cc' },
    ]
    expect(readItem({ ...valid, links })).toMatchObject({ ok: true, item: { links } })
  })

  test('a link to an id that names no item still reads, and is a broken link, not a blocker', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', linksOf(['carries', 'ts-0099-zz'])) })
    const reply = await call(root, 'list')
    expect(reply.invalid).toEqual([])
    expect(reply.logs.join('\n')).toContain('1 with a broken link')
    const one = ((reply.result as Row).tasks as Row[]).find((candidate) => candidate.id === 'ts-0001-aa') as Row
    expect(one.state).toEqual({ status: 'ready', category: 'ready' })
  })
})

describe('the watcher over the new link types', () => {
  test('a task that gains a carries link changes only its links', () => {
    const base = {
      key: 'plan:ts-0001-aa',
      id: 'ts-0001-aa',
      title: 'Made-up task',
      state: { status: 'ready', category: 'ready' },
      version: 'v1',
      links: [{ type: 'part-of', to: 'ep-001-aa' }],
    }
    const after = { ...base, version: 'v2', links: [...base.links, { type: 'carries', to: 'ts-0002-bb' }] }
    expect(diffOf(base as never, after as never)).toEqual({ links: { from: base.links, to: after.links } })
  })
})
