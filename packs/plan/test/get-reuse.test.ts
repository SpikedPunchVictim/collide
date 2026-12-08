import { mkdirSync, rmSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test, vi } from 'vitest'
import { planProvider } from '../src/provider.ts'
import { EPIC_FILE, frontmatter, makeRepo, tempDir } from './helpers.ts'

// Every board scan goes through `scanEpics`, so counting its calls counts the scans.
const scans = vi.hoisted(() => ({ count: 0 }))
vi.mock('../src/scan.ts', async (importOriginal) => {
  const original = await importOriginal<typeof import('../src/scan.ts')>()
  return {
    ...original,
    scanEpics: (...args: Parameters<typeof original.scanEpics>) => {
      scans.count += 1
      return original.scanEpics(...args)
    },
  }
})

const EPICS = '.collide/planning/epics'
const TASKS = `${EPICS}/ep-001-aa-alpha/tasks`
const HOUR = 3_600_000

const taskFile = (n: number): string => `ts-${String(n).padStart(4, '0')}-aa-work.md`
const idOf = (n: number): string => `ts-${String(n).padStart(4, '0')}-aa`

/** A board of `count` tasks, each with a body that names it. */
function board(count: number): string {
  const files: Record<string, string> = { 'ep-001-aa-alpha/epic.md': EPIC_FILE }
  for (let n = 1; n <= count; n++) {
    files[`ep-001-aa-alpha/tasks/${taskFile(n)}`] = `${frontmatter(idOf(n))}Body of ${n}\n`
  }
  return makeRepo(files)
}

/**
 * A provider over `root` that reads the clock an hour ahead, so every file is long settled. A file whose age is
 * under two seconds is read again by each `get` (see `unchanged`), and a test must not depend on how fast it runs.
 */
async function provide(root: string, now: () => number = () => Date.now() + HOUR) {
  const { handlers, stop } = planProvider({ log: () => {}, packData: null, watch: { now } })
  await handlers.initialize({ root, config: {} } as never, () => {})
  const bodyOf = async (id: string): Promise<string | undefined> =>
    ((await handlers.get({ id, checkout: null } as never, () => {})) as { task?: { body?: string } }).task?.body
  return { handlers, bodyOf, stop }
}

describe('get reads the board once for the bodies of one query', () => {
  test('20 bodies asked at once make one scan', async () => {
    const root = board(20)
    const { bodyOf, stop } = await provide(root)
    scans.count = 0

    const bodies = await Promise.all(Array.from({ length: 20 }, (_, at) => bodyOf(idOf(at + 1))))

    stop()
    expect(scans.count).toBe(1)
    expect(bodies.map((body) => body?.trim())).toEqual(Array.from({ length: 20 }, (_, at) => `Body of ${at + 1}`))
  })

  test('20 bodies asked one after another make one scan', async () => {
    const root = board(20)
    const { bodyOf, stop } = await provide(root)
    scans.count = 0

    for (let n = 1; n <= 20; n++) await bodyOf(idOf(n))

    stop()
    expect(scans.count).toBe(1)
  })

  test('a file changed within the last two seconds is read again by each get', async () => {
    const root = board(3)
    const { bodyOf, stop } = await provide(root, () => Date.now())
    scans.count = 0

    await bodyOf(idOf(1))
    await bodyOf(idOf(2))

    stop()
    expect(scans.count).toBe(2)
  })
})

describe('a body is never older than its file', () => {
  test('a body edited between two gets comes back edited', async () => {
    const root = board(3)
    const { bodyOf, stop } = await provide(root)
    expect((await bodyOf(idOf(2)))?.trim()).toBe('Body of 2')

    writeFileSync(join(root, TASKS, taskFile(2)), `${frontmatter(idOf(2))}Edited and now longer\n`)

    expect((await bodyOf(idOf(2)))?.trim()).toBe('Edited and now longer')
    stop()
  })

  test('an edit of the same size, with the old modified time put back, comes back edited', async () => {
    const root = board(3)
    const path = join(root, TASKS, taskFile(2))
    const { bodyOf, stop } = await provide(root)
    expect((await bodyOf(idOf(2)))?.trim()).toBe('Body of 2')
    const before = new Date(Date.now() - HOUR)
    utimesSync(path, before, before)
    expect((await bodyOf(idOf(2)))?.trim()).toBe('Body of 2')

    writeFileSync(path, `${frontmatter(idOf(2))}Body of 9\n`)
    utimesSync(path, before, before)

    expect((await bodyOf(idOf(2)))?.trim()).toBe('Body of 9')
    stop()
  })

  test('a file added between two gets is found', async () => {
    const root = board(2)
    const { bodyOf, stop } = await provide(root)
    expect(await bodyOf(idOf(3))).toBeUndefined()

    writeFileSync(join(root, TASKS, taskFile(3)), `${frontmatter(idOf(3))}Body of 3\n`)

    expect((await bodyOf(idOf(3)))?.trim()).toBe('Body of 3')
    stop()
  })

  test('a file removed between two gets is gone', async () => {
    const root = board(2)
    const { bodyOf, stop } = await provide(root)
    expect((await bodyOf(idOf(2)))?.trim()).toBe('Body of 2')

    rmSync(join(root, TASKS, taskFile(2)))

    expect(await bodyOf(idOf(2))).toBeUndefined()
    stop()
  })

  test('an epic folder added under an epics folder that is a link is found', async () => {
    // `readdir` follows a link to a root folder, so its stamp must be the folder's, not the link's.
    const elsewhere = tempDir()
    mkdirSync(join(elsewhere, 'ep-001-aa-alpha/tasks'), { recursive: true })
    writeFileSync(join(elsewhere, 'ep-001-aa-alpha/epic.md'), EPIC_FILE)
    const root = tempDir()
    mkdirSync(join(root, '.collide/planning'), { recursive: true })
    symlinkSync(elsewhere, join(root, EPICS))
    const { bodyOf, stop } = await provide(root)
    expect(await bodyOf('ts-0001-bb')).toBeUndefined()

    mkdirSync(join(elsewhere, 'ep-002-bb-beta/tasks'), { recursive: true })
    writeFileSync(join(elsewhere, 'ep-002-bb-beta/epic.md'), EPIC_FILE.replace('ep-001-aa', 'ep-002-bb'))
    writeFileSync(join(elsewhere, 'ep-002-bb-beta/tasks/ts-0001-bb-work.md'), `${frontmatter('ts-0001-bb')}Body\n`)

    expect((await bodyOf('ts-0001-bb'))?.trim()).toBe('Body')
    stop()
  })

  test('a board that was not there, then is, is read', async () => {
    const root = tempDir()
    const { bodyOf, stop } = await provide(root)
    expect(await bodyOf(idOf(1))).toBeUndefined()

    mkdirSync(join(root, TASKS), { recursive: true })
    writeFileSync(join(root, TASKS, taskFile(1)), `${frontmatter(idOf(1))}Body of 1\n`)

    expect((await bodyOf(idOf(1)))?.trim()).toBe('Body of 1')
    stop()
  })
})
