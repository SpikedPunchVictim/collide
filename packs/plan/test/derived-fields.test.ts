import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { afterAll, afterEach, beforeAll, describe, expect, test } from 'vitest'
import { fakeClock, fakeFs } from './fakes.ts'
import { call, commitAll, connect, EPIC_FILE, fileVersion, git, tempDir } from './helpers.ts'

// Stage 6d, 0.10 Task flow: the pack derives `open_carries`, `superseded_by` and `not_carried` from the whole scan and
// writes none of them to a file. The tests read them from `list`, `get` and `watch`.

const EPICS = '.collide/planning/epics'
const FOLDER = 'ep-001-aa-alpha'
const SPIKES = '.collide/planning/spikes'
const SAFE_GIT = { GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1' }
const ENV = { ...process.env, ...SAFE_GIT }

const saved = { global: process.env.GIT_CONFIG_GLOBAL, system: process.env.GIT_CONFIG_NOSYSTEM }
beforeAll(() => Object.assign(process.env, SAFE_GIT))
afterAll(() => {
  for (const [name, value] of [['GIT_CONFIG_GLOBAL', saved.global], ['GIT_CONFIG_NOSYSTEM', saved.system]] as const) {
    if (value === undefined) delete process.env[name]
    else process.env[name] = value
  }
})

type Row = Record<string, any>

const FILES: Record<string, string> = {
  'ep-001-aa': `${EPICS}/${FOLDER}/epic.md`,
  'ts-0001-aa': `${EPICS}/${FOLDER}/tasks/ts-0001-aa-one.md`,
  'ts-0002-bb': `${EPICS}/${FOLDER}/tasks/ts-0002-bb-two.md`,
  'ts-0003-cc': `${EPICS}/${FOLDER}/tasks/ts-0003-cc-three.md`,
  'ts-0004-dd': `${EPICS}/${FOLDER}/tasks/ts-0004-dd-four.md`,
  'qu-0001-aa': `${EPICS}/${FOLDER}/questions/qu-0001-aa-why.md`,
  'qu-0002-bb': `${EPICS}/${FOLDER}/questions/qu-0002-bb-how.md`,
  'pr-0001-aa': `${EPICS}/${FOLDER}/proposals/pr-0001-aa-plan.md`,
  'pr-0002-bb': `${EPICS}/${FOLDER}/proposals/pr-0002-bb-old.md`,
  'sp-0001-aa': `${SPIKES}/sp-0001-aa-demo/record.md`,
  'sp-0002-bb': `${SPIKES}/sp-0002-bb-old/record.md`,
}

const doc = (kind: string, id: string, status: string, links: string, body: string, extra = ''): string =>
  `---\nid: ${id}\nkind: ${kind}\nstatus: ${status}\ntitle: "Made-up ${kind}"\nowners: []\n` +
  `${extra}${links}---\n\n${body}`
const linkLine = ([type, to]: [string, string]): string => `  - { type: ${type}, to: ${to} }\n`
const linksOf = (...pairs: Array<[string, string]>): string =>
  pairs.length === 0 ? 'links: []\n' : `links:\n${pairs.map(linkLine).join('')}`
const task = (id: string, status = 'ready', links = linksOf(), body = '## Goal\n', extra = ''): string =>
  doc('task', id, status, links, body, extra)
const question = (id: string, links = linksOf()): string => doc('question', id, 'open', links, '## Question\n')
const proposal = (id: string, links = linksOf()): string => doc('proposal', id, 'draft', links, '## Context\n')
const spike = (id: string, links = linksOf()): string => doc('spike', id, 'planned', links, '# Made-up spike\n')

/** A checkout with an epic and `own` (by id); a file with no entry in `own` is not made. */
const world = (own: Record<string, string>): string => {
  const root = tempDir()
  for (const [id, text] of Object.entries({ 'ep-001-aa': EPIC_FILE, ...own })) {
    const path = join(root, FILES[id] as string)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  return root
}

const write = (root: string, id: string, text: string): void => writeFileSync(join(root, FILES[id] as string), text)
const read = (root: string, id: string): string => readFileSync(join(root, FILES[id] as string), 'utf8')
const setStatus = (root: string, id: string, status: string): void =>
  write(root, id, read(root, id).replace(/^status: .*$/m, `status: ${status}`))

const listed = async (root: string, id: string): Promise<Row> => {
  const { result } = await call(root, 'list')
  return (result?.tasks as Row[]).find((row) => row.id === id) as Row
}
const fieldsOf = async (root: string, id: string): Promise<Row> => (await listed(root, id)).fields ?? {}

describe('open_carries', () => {
  const carrier = (...targets: string[]) =>
    task('ts-0001-aa', 'done', linksOf(...targets.map((to): [string, string] => ['carries', to])))

  test('a done task carrying two open tasks has 2; each one done lowers it, and the task is still listed', async () => {
    const root = world({
      'ts-0001-aa': carrier('ts-0002-bb', 'ts-0003-cc'),
      'ts-0002-bb': task('ts-0002-bb'),
      'ts-0003-cc': task('ts-0003-cc', 'active'),
    })
    expect((await fieldsOf(root, 'ts-0001-aa')).open_carries).toBe(2)
    setStatus(root, 'ts-0002-bb', 'done')
    expect((await fieldsOf(root, 'ts-0001-aa')).open_carries).toBe(1)
    setStatus(root, 'ts-0003-cc', 'done')
    expect(await fieldsOf(root, 'ts-0001-aa')).toMatchObject({ open_carries: 0 })
    expect((await listed(root, 'ts-0001-aa')).id).toBe('ts-0001-aa')
  })

  test('a carried task that is dropped is no longer open', async () => {
    const root = world({ 'ts-0001-aa': carrier('ts-0002-bb'), 'ts-0002-bb': task('ts-0002-bb', 'dropped') })
    expect((await fieldsOf(root, 'ts-0001-aa')).open_carries).toBe(0)
  })

  test('a carried task that does not exist counts as open', async () => {
    const root = world({ 'ts-0001-aa': carrier('ts-0002-bb', 'ts-0099-zz'), 'ts-0002-bb': task('ts-0002-bb', 'done') })
    expect((await fieldsOf(root, 'ts-0001-aa')).open_carries).toBe(1)
  })

  test.each(['ready', 'active', 'review', 'dropped'])('a %s task has no open_carries', async (status) => {
    const root = world({
      'ts-0001-aa': task('ts-0001-aa', status, linksOf(['carries', 'ts-0002-bb'])),
      'ts-0002-bb': task('ts-0002-bb'),
    })
    expect(await fieldsOf(root, 'ts-0001-aa')).not.toHaveProperty('open_carries')
  })

  test('a done task with no carries link has no open_carries', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', 'done') })
    expect(await fieldsOf(root, 'ts-0001-aa')).not.toHaveProperty('open_carries')
  })

  test('get has it too, and the file is never changed', async () => {
    const root = world({ 'ts-0001-aa': carrier('ts-0002-bb'), 'ts-0002-bb': task('ts-0002-bb') })
    const before = read(root, 'ts-0001-aa')
    const { result } = await call(root, 'get', { id: 'ts-0001-aa' })
    expect(result?.task.fields.open_carries).toBe(1)
    expect(result?.task.version).toBe(fileVersion(join(root, FILES['ts-0001-aa'] as string)))
    expect(read(root, 'ts-0001-aa')).toBe(before)
  })

  test('the version of the carrying task does not change when the carried one is done', async () => {
    const root = world({ 'ts-0001-aa': carrier('ts-0002-bb'), 'ts-0002-bb': task('ts-0002-bb') })
    const before = await listed(root, 'ts-0001-aa')
    setStatus(root, 'ts-0002-bb', 'done')
    const after = await listed(root, 'ts-0001-aa')
    expect(after.version).toBe(before.version)
    expect(after.fields.open_carries).toBe(0)
  })

  test('a number written by hand in the frontmatter is replaced, not kept', async () => {
    const root = world({
      'ts-0001-aa': task('ts-0001-aa', 'done', linksOf(['carries', 'ts-0002-bb']), '## Goal\n', 'open_carries: "7"\n'),
      'ts-0002-bb': task('ts-0002-bb'),
    })
    expect((await fieldsOf(root, 'ts-0001-aa')).open_carries).toBe(1)
  })

  test('a number written by hand on a task that is not done is dropped', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', 'ready', linksOf(), '## Goal\n', 'open_carries: "7"\n') })
    expect(await fieldsOf(root, 'ts-0001-aa')).not.toHaveProperty('open_carries')
  })
})

describe('superseded_by', () => {
  test.each([
    ['proposal', 'pr-0001-aa', 'pr-0002-bb', proposal],
    ['spike', 'sp-0001-aa', 'sp-0002-bb', spike],
    ['task', 'ts-0001-aa', 'ts-0002-bb', (id: string, links?: string) => task(id, 'ready', links)],
    ['question', 'qu-0001-aa', 'qu-0002-bb', question],
  ])('on a %s: the id of the item whose supersedes link names it', async (_kind, newer, older, make) => {
    const root = world({ [newer]: make(newer, linksOf(['supersedes', older])), [older]: make(older) })
    expect((await fieldsOf(root, older)).superseded_by).toBe(newer)
    expect(await fieldsOf(root, newer)).not.toHaveProperty('superseded_by')
  })

  test('none on an item that no supersedes link names', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa'), 'ts-0002-bb': task('ts-0002-bb') })
    expect(await listed(root, 'ts-0002-bb')).not.toHaveProperty('fields')
  })

  test('a second superseding item is allowed: the field holds the first in id order', async () => {
    const root = world({
      'ts-0003-cc': task('ts-0003-cc', 'ready', linksOf(['supersedes', 'ts-0001-aa'])),
      'ts-0002-bb': task('ts-0002-bb', 'ready', linksOf(['supersedes', 'ts-0001-aa'])),
      'ts-0001-aa': task('ts-0001-aa'),
    })
    expect((await fieldsOf(root, 'ts-0001-aa')).superseded_by).toBe('ts-0002-bb')
  })

  test('a link of another type to the item does not count', async () => {
    const root = world({
      'ts-0002-bb': task('ts-0002-bb', 'ready', linksOf(['blocked-by', 'ts-0001-aa'])),
      'ts-0001-aa': task('ts-0001-aa'),
    })
    expect(await fieldsOf(root, 'ts-0001-aa')).not.toHaveProperty('superseded_by')
  })

  test('a value written by hand in the frontmatter is replaced', async () => {
    const root = world({
      'ts-0001-aa': task('ts-0001-aa', 'ready', linksOf(), '## Goal\n', 'superseded_by: ts-0099-zz\n'),
      'ts-0002-bb': task('ts-0002-bb', 'ready', linksOf(['supersedes', 'ts-0001-aa'])),
    })
    expect((await fieldsOf(root, 'ts-0001-aa')).superseded_by).toBe('ts-0002-bb')
  })

  test('a value written by hand on an item nobody supersedes is dropped', async () => {
    const text = task('ts-0001-aa', 'ready', linksOf(), '## Goal\n', 'superseded_by: ts-0099-zz\n')
    const root = world({ 'ts-0001-aa': text })
    expect(await fieldsOf(root, 'ts-0001-aa')).not.toHaveProperty('superseded_by')
  })
})

describe('not_carried', () => {
  const done = (body: string, links = linksOf()): string => task('ts-0001-aa', 'done', links, body)
  const countOf = async (text: string): Promise<unknown> =>
    (await fieldsOf(world({ 'ts-0001-aa': text }), 'ts-0001-aa')).not_carried

  test('a ### Not done heading and two bullets is 2', async () => {
    expect(await countOf(done('## Goal\n\n### Not done\n\n- one\n- two\n'))).toBe(2)
  })

  test('the same body with a carries link is 0', async () => {
    const root = world({
      'ts-0001-aa': done('### Not done\n\n- one\n- two\n', linksOf(['carries', 'ts-0002-bb'])),
      'ts-0002-bb': task('ts-0002-bb'),
    })
    expect((await fieldsOf(root, 'ts-0001-aa')).not_carried).toBe(0)
  })

  test('### Not done, by design is another heading and never counts', async () => {
    expect(await countOf(done('### Not done, by design\n\n- one\n- two\n'))).toBe(0)
  })

  test('## Not done at another level counts', async () => {
    expect(await countOf(done('## Not done\n\n- one\n'))).toBe(1)
    expect(await countOf(done('###### Not done\n\n- one\n- two\n- three\n'))).toBe(3)
  })

  test('a bullet after the next heading is not counted', async () => {
    expect(await countOf(done('### Not done\n\n- one\n\n### Built\n\n- built\n- also built\n'))).toBe(1)
  })

  test('both bullet marks and an indent count; a line of prose does not', async () => {
    expect(await countOf(done('### Not done\n\n- one\n* two\n  - three\nprose\n'))).toBe(3)
  })

  test('a done task with no such heading has 0', async () => {
    expect(await countOf(done('## Goal\n\n- a bullet\n'))).toBe(0)
  })

  test('a task that is not done has none', async () => {
    const root = world({ 'ts-0001-aa': task('ts-0001-aa', 'review', linksOf(), '### Not done\n\n- one\n') })
    expect(await fieldsOf(root, 'ts-0001-aa')).not.toHaveProperty('not_carried')
  })

  test('a value written by hand in the frontmatter is replaced', async () => {
    const text = task('ts-0001-aa', 'done', linksOf(), '### Not done\n\n- one\n', 'not_carried: "9"\n')
    expect(await countOf(text)).toBe(1)
  })

  test('the list carries it though the list has no body', async () => {
    const root = world({ 'ts-0001-aa': done('### Not done\n\n- one\n') })
    const row = await listed(root, 'ts-0001-aa')
    expect(row).not.toHaveProperty('body')
    expect(row.fields.not_carried).toBe(1)
  })
})

describe('the other fields and a private item', () => {
  test('a field the file has, with the derived ones beside it', async () => {
    const root = world({
      'ts-0001-aa': task('ts-0001-aa', 'done', linksOf(['carries', 'ts-0002-bb']), '## Goal\n', 'note: "kept"\n'),
      'ts-0002-bb': task('ts-0002-bb'),
    })
    expect(await fieldsOf(root, 'ts-0001-aa')).toEqual({ note: 'kept', open_carries: 1, not_carried: 0 })
  })
})

type Client = ReturnType<typeof connect>
const open: Client[] = []
afterEach(async () => {
  await Promise.all(open.splice(0).map((client) => client.close()))
})

describe('watch: a derived field changes because another item changed', () => {
  test('the carried task goes done, and one notice names the carrying task with its new field', async () => {
    const main = world({
      'ts-0001-aa': task('ts-0001-aa', 'done', linksOf(['carries', 'ts-0002-bb'])),
      'ts-0002-bb': task('ts-0002-bb'),
    })
    git(main, 'init', '--quiet')
    commitAll(main, 'fixture')
    const clock = fakeClock()
    const fs = fakeFs()
    const client = connect({ watch: { timers: clock.timers, watchFs: fs.watchFs, env: ENV } })
    open.push(client)
    expect((await client.request('initialize', { config: {}, root: main })).error).toBeUndefined()
    expect((await client.request('watch', { checkouts: [main] })).error).toBeUndefined()

    setStatus(main, 'ts-0002-bb', 'done')
    fs.at(join(main, '.collide/planning')).emit('epics/somewhere.md')
    clock.runWaits()
    const sent = await client.notifications('task.changed', 2)
    const carrying = sent.filter((notice) => notice.params.key === 'plan:ts-0001-aa')
    expect(carrying).toHaveLength(1)
    expect(carrying[0]?.params.diff).toEqual({ 'fields.open_carries': { from: 1, to: 0 } })
    expect(carrying[0]?.params.version).toBe(fileVersion(join(main, FILES['ts-0001-aa'] as string)))
    expect(sent.map((notice) => notice.params.key).sort()).toEqual(['plan:ts-0001-aa', 'plan:ts-0002-bb'])
  })
})
