import { chmodSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { FOLD_LINE } from '../src/fold.ts'
import { BODY_CAP } from '../src/read-file.ts'
import { call, connect, EPIC_FILE, fileVersion, makeRepo, spawnProvider, tempDir } from './helpers.ts'
import { KILLED } from './killed.ts'

// Stage 6d, 0.10 Task flow: `fold { into }` appends one dated line naming the source to the target's
// `## Success criteria`, links the source `folded-into` the target, and drops the source with a reason. A run's agent
// is refused. The source is `ts-0001-aa`, in the first epic; the target is `ts-0002-bb`, in the second.

type Row = Record<string, any>

const FIRST = 'ep-001-aa-alpha'
const SECOND = 'ep-002-bb-beta'
const EPICS = '.collide/planning/epics'
const SOURCE = 'ts-0001-aa'
const TARGET = 'ts-0002-bb'
const SOURCE_FILE = `${FIRST}/tasks/${SOURCE}-source.md`
const TARGET_FILE = `${SECOND}/tasks/${TARGET}-target.md`
const SECOND_EPIC = EPIC_FILE.replace('ep-001-aa', 'ep-002-bb')

const TODAY = '2026-12-06'
const person = { kind: 'person', at: TODAY }
const agent = { kind: 'agent', at: TODAY, run: 'R-7' }

const GOAL = '## Goal\n\nDo the thing.\n\n'
const CRITERIA = '## Success criteria\n\n- First.\n- Second.\n\n'
const REST = '## Tests\n\n- One.\n\n## Notes\n'

const doc = (id: string, status: string, title: string, links: string, body: string, kind = 'task'): string =>
  `---\nid: ${id}\nkind: ${kind}\nstatus: ${status}\ntitle: "${title}"\nowners: []\n${links}---\n\n${body}`
const source = (status = 'ready', links = 'links: []\n'): string =>
  doc(SOURCE, status, 'Source work', links, `${GOAL}${CRITERIA}${REST}`)
const target = (body = `${GOAL}${CRITERIA}${REST}`, status = 'ready'): string =>
  doc(TARGET, status, 'Target work', 'links: []\n', body)
const linksOf = (...pairs: Array<[string, string]>): string =>
  `links:\n${pairs.map(([type, to]) => `  - { type: ${type}, to: ${to} }\n`).join('')}`

const LINE = `- (folded in ${TODAY}) ${SOURCE}: Source work`
/** The target's body after a fold: the line is the last criterion. */
const WITH_LINE = `${GOAL}## Success criteria\n\n- First.\n- Second.\n${LINE}\n\n${REST}`

const world = (files: Record<string, string> = {}): string =>
  makeRepo({
    [`${FIRST}/epic.md`]: EPIC_FILE,
    [`${SECOND}/epic.md`]: SECOND_EPIC,
    [SOURCE_FILE]: source(),
    [TARGET_FILE]: target(),
    ...files,
  })

const read = (root: string, file: string): string => readFileSync(join(root, EPICS, file), 'utf8')
const lines = (text: string): string[] => text.split('\n')

/** One `fold` of `id` into `into`, against the file's current version unless `version` is given. */
const fold = (root: string, args: Row, actor: Row | null = person, id = SOURCE, version?: string) =>
  call(root, 'apply', {
    op: 'fold',
    id,
    args,
    version: version ?? fileVersion(join(root, EPICS, id === SOURCE ? SOURCE_FILE : TARGET_FILE)),
    ...(actor === null ? {} : { actor }),
  })
const foldInto = (root: string, actor: Row | null = person) => fold(root, { into: TARGET }, actor)

describe('fold', () => {
  test('appends one dated line to the target, after the last criterion and before the next heading', async () => {
    const root = world()
    const { result } = await foldInto(root)
    expect(result).toMatchObject({ outcome: 'ok', task: { id: SOURCE, state: { status: 'dropped' } } })
    expect(read(root, TARGET_FILE)).toBe(target(WITH_LINE))
  })

  test('writes folded-into, dropped and the four fields on the source, and no other line changes', async () => {
    const root = world()
    const before = read(root, SOURCE_FILE)
    const { result } = await foldInto(root)
    expect(result?.task.fields).toEqual({
      reason: `folded into ${TARGET}`,
      moved_from: 'ready',
      moved_by: 'person',
      moved_at: TODAY,
    })
    const after = read(root, SOURCE_FILE)
    const added = lines(after).filter((line) => !lines(before).includes(line))
    expect(added.sort()).toEqual([
      '  - { type: folded-into, to: ts-0002-bb }',
      'links:',
      'moved_at: "2026-12-06"',
      'moved_by: "person"',
      'moved_from: "ready"',
      'reason: "folded into ts-0002-bb"',
      'status: dropped',
    ])
    expect(lines(before).filter((line) => !lines(after).includes(line))).toEqual(['status: ready', 'links: []'])
    expect(after.endsWith(`${GOAL}${CRITERIA}${REST}`)).toBe(true)
  })

  test('names both files and both items in the reply, and the whole plan still lists', async () => {
    const root = world()
    const { result } = await foldInto(root)
    expect(result?.files.sort()).toEqual([`${EPICS}/${SOURCE_FILE}`, `${EPICS}/${TARGET_FILE}`])
    expect(result?.items.map((item: Row) => [item.key, item.from.status, item.to.status]).sort()).toEqual([
      [`plan:${SOURCE}`, 'ready', 'dropped'],
      [`plan:${TARGET}`, 'ready', 'ready'],
    ])
    expect(result?.version).toBe(fileVersion(join(root, EPICS, SOURCE_FILE)))
    const listed = await call(root, 'list')
    expect(listed.invalid).toEqual([])
  })

  test('the line is the one constant: `- (folded in <date>) <id>: <title>`', () => {
    expect(FOLD_LINE(TODAY, 'ts-0194-fo', 'A title')).toBe('- (folded in 2026-12-06) ts-0194-fo: A title')
  })

  test('the dropped source reads back as dropped, linked folded-into the target, with its reason', async () => {
    const root = world()
    await foldInto(root)
    const got = await call(root, 'get', { id: SOURCE })
    expect(got.result?.task.links).toEqual(
      expect.arrayContaining([{ type: 'folded-into', to: TARGET }]),
    )
    expect(got.result?.task.state.category).toBe('dropped')
  })

  test('a target with no ## Success criteria heading gets the heading and the line at the end', async () => {
    const root = world({ [TARGET_FILE]: target('## Goal\n\nDo the thing.\n\n## Notes\n\n- Kept.\n') })
    await foldInto(root)
    expect(read(root, TARGET_FILE)).toBe(
      target(`## Goal\n\nDo the thing.\n\n## Notes\n\n- Kept.\n\n## Success criteria\n\n${LINE}\n`),
    )
  })

  test('a target whose Success criteria is empty gets the line under the heading', async () => {
    const root = world({ [TARGET_FILE]: target('## Goal\n\n## Success criteria\n\n## Tests\n') })
    await foldInto(root)
    expect(read(root, TARGET_FILE)).toBe(target(`## Goal\n\n## Success criteria\n\n${LINE}\n\n## Tests\n`))
  })

  test('a Success criteria section that is last in the file gets the line at its end', async () => {
    const root = world({ [TARGET_FILE]: target('## Goal\n\n## Success criteria\n\n- First.\n') })
    await foldInto(root)
    expect(read(root, TARGET_FILE)).toBe(target(`## Goal\n\n## Success criteria\n\n- First.\n${LINE}\n`))
  })

  test('a second fold into the same target adds a second line below the first', async () => {
    const other = doc('ts-0003-cc', 'ready', 'Other work', 'links: []\n', GOAL)
    const otherFile = `${FIRST}/tasks/ts-0003-cc-other.md`
    const root = world({ [otherFile]: other })
    await foldInto(root)
    const { result } = await call(root, 'apply', {
      op: 'fold',
      id: 'ts-0003-cc',
      args: { into: TARGET },
      version: fileVersion(join(root, EPICS, otherFile)),
      actor: { kind: 'person', at: '2026-12-07' },
    })
    expect(result?.outcome).toBe('ok')
    expect(read(root, TARGET_FILE)).toContain(`- Second.\n${LINE}\n- (folded in 2026-12-07) ts-0003-cc: Other work\n\n`)
  })

  test('keeps a file with CRLF line endings in CRLF', async () => {
    const crlf = (text: string): string => text.replace(/\n/g, '\r\n')
    const root = world({ [TARGET_FILE]: crlf(target()), [SOURCE_FILE]: crlf(source()) })
    await foldInto(root)
    expect(read(root, TARGET_FILE)).toBe(crlf(target(WITH_LINE)))
    expect(read(root, SOURCE_FILE)).not.toMatch(/[^\r]\n/)
  })

  test('a title with a quote, a colon and a hash is written as it is', async () => {
    const title = 'Fix: "quotes" and #hash'
    const root = world({ [SOURCE_FILE]: doc(SOURCE, 'ready', 'Fix: \\"quotes\\" and #hash', 'links: []\n', GOAL) })
    await foldInto(root)
    expect(read(root, TARGET_FILE)).toContain(`- (folded in ${TODAY}) ${SOURCE}: ${title}\n`)
  })

  test.each(['active', 'review'])('a source that is %s is folded from there', async (status) => {
    const root = world({ [SOURCE_FILE]: source(status) })
    const { result } = await foldInto(root)
    expect(result).toMatchObject({ outcome: 'ok', task: { state: { status: 'dropped' } } })
  })

  test('the fold takes the version of the source, and a stale one is a conflict that writes nothing', async () => {
    const root = world()
    const [sourceBefore, targetBefore] = [read(root, SOURCE_FILE), read(root, TARGET_FILE)]
    const { result } = await fold(root, { into: TARGET }, person, SOURCE, 'f'.repeat(64))
    expect(result).toMatchObject({ outcome: 'conflict' })
    expect([read(root, SOURCE_FILE), read(root, TARGET_FILE)]).toEqual([sourceBefore, targetBefore])
  })

  test('it needs a version and an id', async () => {
    const root = world()
    const noVersion = await call(root, 'apply', { op: 'fold', id: SOURCE, args: { into: TARGET }, actor: person })
    expect(noVersion.result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('version') })
    const noId = await call(root, 'apply', { op: 'fold', args: { into: TARGET }, version: 'a', actor: person })
    expect(noId.result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('needs the id') })
  })

  test('with no actor the day is unknown, and it is refused naming actor.at', async () => {
    const root = world()
    const { result } = await foldInto(root, null)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('actor.at') })
    expect(read(root, TARGET_FILE)).toBe(target())
  })
})

describe('fold is refused, and writes nothing, for', () => {
  const unchanged = (root: string, files: Record<string, string>): void => {
    for (const [file, text] of Object.entries(files)) expect(read(root, file)).toBe(text)
  }

  test.each<[string, Row, string]>([
    ['no into', {}, 'into must be the id of a task'],
    ['an into that is no id', { into: 'not an id' }, 'into must be the id of a task'],
    ['an into that names a feature', { into: 'pr-0003-km#F2' }, 'into must be the id of a task'],
    ['an argument it does not take', { into: TARGET, reason: 'why' }, 'unknown argument "reason"'],
  ])('%s', async (_name, args, message) => {
    const root = world()
    const { result } = await fold(root, args)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining(message) })
    unchanged(root, { [SOURCE_FILE]: source(), [TARGET_FILE]: target() })
  })

  test('an into that no file has', async () => {
    const root = world()
    const { result } = await fold(root, { into: 'ts-0099-zz' })
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('no item ts-0099-zz') })
    unchanged(root, { [SOURCE_FILE]: source() })
  })

  test('a source that is its own target', async () => {
    const root = world()
    const { result } = await fold(root, { into: SOURCE })
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('itself') })
    unchanged(root, { [SOURCE_FILE]: source() })
  })

  test('a source that is no task', async () => {
    const question = doc('qu-0001-aa', 'open', 'A question', 'links: []\n', '## Question\n', 'question')
    const file = `${FIRST}/questions/qu-0001-aa-why.md`
    const root = world({ [file]: question })
    const { result } = await call(root, 'apply', {
      op: 'fold',
      id: 'qu-0001-aa',
      args: { into: TARGET },
      version: fileVersion(join(root, EPICS, file)),
      actor: person,
    })
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('a question') })
    unchanged(root, { [file]: question, [TARGET_FILE]: target() })
  })

  test('a source that is already dropped', async () => {
    const root = world({ [SOURCE_FILE]: source('dropped') })
    const { result } = await foldInto(root)
    const message = expect.stringContaining(`${SOURCE} is already dropped`)
    expect(result).toMatchObject({ outcome: 'refused', message })
    unchanged(root, { [SOURCE_FILE]: source('dropped'), [TARGET_FILE]: target() })
  })

  test('a source that is done, since done work is carried and not folded', async () => {
    const root = world({ [SOURCE_FILE]: source('done') })
    const { result } = await foldInto(root)
    const message = expect.stringContaining(`${SOURCE} is done; done work is not folded`)
    expect(result).toMatchObject({ outcome: 'refused', message })
    unchanged(root, { [SOURCE_FILE]: source('done'), [TARGET_FILE]: target() })
  })

  test.each([TARGET, 'ts-0003-cc'])('a source that is already folded, into %s', async (first) => {
    const folded = source('dropped', linksOf(['folded-into', first]))
    const third = doc('ts-0003-cc', 'ready', 'Third', 'links: []\n', GOAL)
    const root = world({ [SOURCE_FILE]: folded, [`${FIRST}/tasks/ts-0003-cc-third.md`]: third })
    const { result } = await foldInto(root)
    const message = expect.stringContaining(`already folded into ${first}`)
    expect(result).toMatchObject({ outcome: 'refused', message })
    unchanged(root, { [SOURCE_FILE]: folded, [TARGET_FILE]: target() })
  })

  test.each(['done', 'dropped'])('a target that is %s, naming why', async (status) => {
    const root = world({ [TARGET_FILE]: target(`${GOAL}${CRITERIA}${REST}`, status) })
    const { result } = await foldInto(root)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining(`${TARGET} is ${status}`) })
    unchanged(root, { [SOURCE_FILE]: source(), [TARGET_FILE]: target(`${GOAL}${CRITERIA}${REST}`, status) })
  })

  test.each([
    ['an epic', 'ep-002-bb', 'an epic'],
    ['a question', 'qu-0001-aa', 'a question'],
  ])('a target that is %s, naming the rule', async (_name, into, article) => {
    const question = doc('qu-0001-aa', 'open', 'A question', 'links: []\n', '## Question\n', 'question')
    const root = world({ [`${FIRST}/questions/qu-0001-aa-why.md`]: question })
    const { result } = await fold(root, { into })
    expect(result).toMatchObject({
      outcome: 'refused',
      message: expect.stringContaining(`${into} is ${article}; folded-into links a task to a task`),
    })
    unchanged(root, { [SOURCE_FILE]: source(), [TARGET_FILE]: target() })
  })

  test('a Success criteria section that would take the file over the body cap', async () => {
    const head = `${GOAL}## Success criteria\n\n`
    const big = `${head}${'x'.repeat(BODY_CAP - head.length - 5)}\n`
    const root = world({ [TARGET_FILE]: target(big) })
    const { result } = await foldInto(root)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('cap') })
    unchanged(root, { [SOURCE_FILE]: source(), [TARGET_FILE]: target(big) })
  })
})

describe('fold is both files or neither', () => {
  const listing = (root: string, folder: string): string[] =>
    readdirSync(join(root, EPICS, folder, 'tasks')).filter((name) => name.endsWith('.collide-tmp'))

  test('a kill between the two writes leaves each file whole, and the same fold again finishes it', async () => {
    const root = world()
    const doomed = await spawnProvider(root, { COLLIDE_FAILPOINT: 'between-files' })
    const version = fileVersion(join(root, EPICS, SOURCE_FILE))
    const send = (client: { request: (method: string, params: unknown) => Promise<Row> }) =>
      client.request('apply', { op: 'fold', id: SOURCE, version, args: { into: TARGET }, actor: person })
    await expect(send(doomed)).rejects.toThrow('before it answered')
    expect(await doomed.exited).toEqual(KILLED)

    // The target is written first: it has its line, and the source is as it was. Both read, with no temp file left.
    expect(read(root, SOURCE_FILE)).toBe(source())
    expect(read(root, TARGET_FILE)).toContain(`${LINE}\n`)
    expect([...listing(root, FIRST), ...listing(root, SECOND)]).toEqual([])
    const next = await spawnProvider(root)
    expect(((await next.request('list')) as Row).invalid).toEqual([])

    const finished = await send(next)
    await next.close()
    expect(finished.outcome).toBe('ok')
    expect(read(root, TARGET_FILE).split(LINE).length - 1).toBe(1)
    expect(read(root, SOURCE_FILE)).toContain('status: dropped\n')
    expect(read(root, SOURCE_FILE)).toContain('  - { type: folded-into, to: ts-0002-bb }\n')
  }, 30_000)

  // A read-only folder on Windows still takes files.
  test.skipIf(process.getuid?.() === 0 || process.platform === 'win32')('a source that cannot be written puts the target back as it was', async () => {
    const root = world()
    const folder = join(root, EPICS, FIRST, 'tasks')
    const [sourceBefore, targetBefore] = [read(root, SOURCE_FILE), read(root, TARGET_FILE)]
    chmodSync(folder, 0o555)
    try {
      const { result, error } = await foldInto(root)
      expect(result?.outcome === 'ok').toBe(false)
      expect(error).toBeDefined()
    } finally {
      chmodSync(folder, 0o755)
    }
    expect([read(root, SOURCE_FILE), read(root, TARGET_FILE)]).toEqual([sourceBefore, targetBefore])
    expect([...listing(root, FIRST), ...listing(root, SECOND)]).toEqual([])
  })
})

describe('the second wall: the provider refuses a run’s agent', () => {
  test.each([
    ['a run’s agent', agent, 'the agent of run R-7'],
    ['an agent with no run', { kind: 'agent', at: TODAY }, 'an agent'],
  ])('%s is refused, naming who may fold, and nothing is written', async (_name, actor, who) => {
    const root = world()
    const { result } = await foldInto(root, actor)
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining(who) })
    expect(result?.message).toContain('the app or the CLI')
    expect([read(root, SOURCE_FILE), read(root, TARGET_FILE)]).toEqual([source(), target()])
  })

  test('is checked before the version, so a stale version hides nothing', async () => {
    const root = world()
    const { result } = await fold(root, { into: TARGET }, agent, SOURCE, 'f'.repeat(64))
    expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('only a person may fold') })
  })

  test('a person with no run, as the app and the CLI send it, folds', async () => {
    const root = world()
    const { result } = await foldInto(root, { kind: 'person', at: TODAY, run: null })
    expect(result?.outcome).toBe('ok')
  })
})

describe('fold with the private root', () => {
  const PRIVATE_FOLDER = (data: string) => join(data, 'planning', 'epics', 'ep-001-aa', 'tasks')

  /** A repository with the two shared tasks, and a pack data folder with a private task `ts-0003-cc`. */
  const withPrivate = () => {
    const repo = world()
    const data = tempDir()
    const file = join(PRIVATE_FOLDER(data), 'ts-0003-cc-mine.md')
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, doc('ts-0003-cc', 'ready', 'Mine', 'links: []\n', GOAL))
    return { repo, data, file }
  }
  const foldOf = async (repo: string, data: string, id: string, into: string) => {
    const client = connect({ packData: data })
    try {
      await client.request('initialize', { config: {}, root: repo })
      const got = await client.request('get', { id })
      const version = got.result?.task.version
      return (await client.request('apply', { op: 'fold', id, version, args: { into }, actor: person })).result
    } finally {
      await client.close()
    }
  }

  test('a private task is folded into a shared one: only the shared file is named, and has the line', async () => {
    const { repo, data, file } = withPrivate()
    const result = await foldOf(repo, data, 'ts-0003-cc', TARGET)
    expect(result).toMatchObject({ outcome: 'ok', files: [`${EPICS}/${TARGET_FILE}`] })
    expect(read(repo, TARGET_FILE)).toContain('- (folded in 2026-12-06) ts-0003-cc: Mine\n')
    expect(readFileSync(file, 'utf8')).toContain('status: dropped\n')
  })

  test('a shared task is not folded into a private one, which would leave it naming a private item', async () => {
    const { repo, data, file } = withPrivate()
    const [before, mine] = [read(repo, SOURCE_FILE), readFileSync(file, 'utf8')]
    const result = await foldOf(repo, data, SOURCE, 'ts-0003-cc')
    const message = expect.stringContaining('ts-0003-cc, which is private')
    expect(result).toMatchObject({ outcome: 'refused', message })
    expect(read(repo, SOURCE_FILE)).toBe(before)
    expect(readFileSync(file, 'utf8')).toBe(mine)
  })

  test('a shared task cannot link carries to a private one', async () => {
    const { repo, data, file } = withPrivate()
    const [before, mine] = [read(repo, SOURCE_FILE), readFileSync(file, 'utf8')]
    const client = connect({ packData: data })
    try {
      await client.request('initialize', { config: {}, root: repo })
      const got = await client.request('get', { id: SOURCE })
      const version = got.result?.task.version
      const reply = await client.request('apply', {
        op: 'link',
        id: SOURCE,
        version,
        args: { type: 'carries', to: 'ts-0003-cc' },
        actor: person,
      })
      const message = expect.stringContaining('ts-0003-cc, which is private')
      expect(reply.result).toMatchObject({ outcome: 'refused', message })
    } finally {
      await client.close()
    }
    expect(read(repo, SOURCE_FILE)).toBe(before)
    expect(readFileSync(file, 'utf8')).toBe(mine)
  })
})
