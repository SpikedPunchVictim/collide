import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { commitAll, connect, EPIC_FILE, frontmatter, git, spawnProvider, tempDir } from './helpers.ts'
import { KILLED } from './killed.ts'

const SHARED = '.collide/planning'
const EPIC = 'ep-001-aa'
const SHARED_TASK = 'ts-0001-aa'
const EPIC_DIR = `${SHARED}/epics/ep-001-aa-alpha`
const PERSON = { kind: 'person', at: '2026-06-15' }
const AGENT = { kind: 'agent', at: '2026-06-15', run: 'R-7' }

type Client = ReturnType<typeof connect>
type Row = Record<string, any>

/** A git repository with one epic and one task in the shared root, and an empty pack data folder beside it. */
function world() {
  const repo = tempDir()
  const files = {
    'README.md': 'fixture\n',
    [`${EPIC_DIR}/epic.md`]: EPIC_FILE,
    [`${EPIC_DIR}/tasks/${SHARED_TASK}-made-up.md`]: frontmatter(SHARED_TASK),
  }
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(repo, path)), { recursive: true })
    writeFileSync(join(repo, path), text)
  }
  git(repo, 'init', '--quiet')
  commitAll(repo, 'fixture')
  const data = tempDir()
  return { repo, data, planning: join(data, 'planning'), questions: join(data, 'planning', 'epics', EPIC, 'questions') }
}
type World = ReturnType<typeof world>

async function withClient<T>(w: World, body: (client: Client) => Promise<T>): Promise<T> {
  const client = connect({ packData: w.data })
  try {
    const init = await client.request('initialize', { config: {}, root: w.repo })
    if (init.error !== undefined) throw new Error(`initialize failed: ${JSON.stringify(init.error)}`)
    return await body(client)
  } finally {
    await client.close()
  }
}

const apply = async (client: Client, params: Record<string, unknown>) => (await client.request('apply', params)).result
const list = async (client: Client) => (await client.request('list', {})).result as { tasks: Row[]; invalid: Row[] }
const status = (w: World): string => git(w.repo, 'status', '--porcelain', '--untracked-files=all')

let seed = 0
/** A private question, `raised-by` `task` when one is named, in the private root. */
const ask = (client: Client, task: string | null, extra: Record<string, unknown> = {}) =>
  apply(client, {
    op: 'create',
    args: {
      kind: 'question',
      epic: EPIC,
      title: 'Which sample?',
      root: 'private',
      options: ['Small', 'Large'],
      seed: ++seed,
      ...(task === null ? {} : { raisedBy: task }),
      ...extra,
    },
  })

const resolve = (client: Client, question: Row | undefined, extra: Record<string, unknown> = {}) =>
  apply(client, {
    op: 'resolve',
    id: question?.task.id,
    version: question?.task.version,
    args: { choice: 'large' },
    actor: PERSON,
    ...extra,
  })

const only = (dir: string): string => join(dir, readdirSync(dir)[0] as string)

describe('resolve of a private question whose task is shared', () => {
  test('keeps it in the same call: it ends in the shared root, under its id, with its Decision', async () => {
    const w = world()
    const { made, reply, listing } = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      return { made, reply: await resolve(client, made), listing: await list(client) }
    })
    const id = made?.task.id as string
    const path = `${EPIC_DIR}/questions/${id}-which-sample.md`
    expect(reply).toMatchObject({ outcome: 'ok', files: [path] })
    expect(reply?.task).toMatchObject({ id, path, state: { status: 'resolved' } })
    expect(reply?.task.fields).toMatchObject({ resolved_by: 'human:2026-06-15' })
    expect(reply?.items).toEqual([
      {
        key: `plan:${id}`,
        version: reply?.version,
        from: { status: 'open', category: 'ready' },
        to: { status: 'resolved', category: 'done' },
      },
    ])
    const text = readFileSync(join(w.repo, path), 'utf8')
    expect(text).toContain('status: resolved\n')
    expect(text).toContain('resolved_by: human:2026-06-15\n')
    expect(text).toContain('## Decision\n\nLarge\n')
    expect(existsSync(w.questions) ? readdirSync(w.questions) : []).toEqual([])
    expect(listing.tasks.filter((task) => task.id === id)).toHaveLength(1)
    expect(listing.tasks.find((task) => task.id === id)?.path).toBe(path)
    expect(listing.invalid).toEqual([])
    expect(status(w)).toBe(`?? ${path}\n`)
  })

  test('keeps it when the task is the target of an informs link, not a raised-by one', async () => {
    const w = world()
    const { made, reply } = await withClient(w, async (client) => {
      const first = await ask(client, null)
      const made = await apply(client, {
        op: 'link',
        id: first?.task.id,
        version: first?.task.version,
        args: { to: SHARED_TASK, type: 'informs' },
      })
      expect(made?.outcome).toBe('ok')
      return { made, reply: await resolve(client, { task: { id: made?.task.id, version: made?.version } }) }
    })
    const path = `${EPIC_DIR}/questions/${made?.task.id}-which-sample.md`
    expect(reply).toMatchObject({ outcome: 'ok', files: [path] })
    expect(readFileSync(join(w.repo, path), 'utf8')).toContain('## Decision\n\nLarge\n')
    expect(readdirSync(w.questions)).toEqual([])
  })

  test('answers with text as it does in place, and takes by', async () => {
    const w = world()
    const reply = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      return resolve(client, made, { args: { text: 'Go with a third way.\n\nIt is cheaper.', by: SHARED_TASK } })
    })
    expect(reply).toMatchObject({ outcome: 'ok', task: { fields: { resolved_by: SHARED_TASK } } })
    const text = readFileSync(join(w.repo, reply?.files[0]), 'utf8')
    expect(text).toContain('## Decision\n\nGo with a third way.\n\nIt is cheaper.\n')
  })

  test('keeps the links and the options of the question as they were', async () => {
    const w = world()
    const reply = await withClient(w, async (client) => resolve(client, await ask(client, SHARED_TASK)))
    expect(reply?.task.links).toEqual([
      { type: 'part-of', to: EPIC },
      { type: 'raised-by', to: SHARED_TASK },
    ])
    expect(reply?.task.fields).toMatchObject({ options: ['Small', 'Large'] })
    const text = readFileSync(join(w.repo, reply?.files[0]), 'utf8')
    expect(text).toContain('status: resolved\nresolved_by: human:2026-06-15\noptions: ["Small","Large"]\n')
  })
})

describe('resolve of a private question that has no shared task', () => {
  test('a question with no task is resolved where it is', async () => {
    const w = world()
    const reply = await withClient(w, async (client) => resolve(client, await ask(client, null)))
    expect(reply).toMatchObject({ outcome: 'ok', files: [], task: { state: { status: 'resolved' } } })
    expect(readFileSync(only(w.questions), 'utf8')).toContain('## Decision\n\nLarge\n')
    expect(status(w)).toBe('')
  })

  test('a question whose task is private is resolved where it is', async () => {
    const w = world()
    const reply = await withClient(w, async (client) => {
      const task = await apply(client, {
        op: 'create',
        args: { kind: 'task', epic: EPIC, title: 'Private work', root: 'private', seed: 5 },
      })
      return resolve(client, await ask(client, task?.task.id))
    })
    expect(reply).toMatchObject({ outcome: 'ok', files: [], task: { state: { status: 'resolved' } } })
    expect(readdirSync(w.questions)).toHaveLength(1)
    expect(status(w)).toBe('')
  })

  test('a question whose raised-by names no item is resolved where it is', async () => {
    const w = world()
    const reply = await withClient(w, async (client) => resolve(client, await ask(client, 'ts-0777-zz')))
    expect(reply).toMatchObject({ outcome: 'ok', files: [] })
    expect(readdirSync(w.questions)).toHaveLength(1)
    expect(status(w)).toBe('')
  })

  test('a question that is already in the shared root is resolved there, as before', async () => {
    const w = world()
    const reply = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      const kept = await apply(client, { op: 'move', id: made?.task.id, version: made?.task.version, args: {} })
      return resolve(client, { task: { id: made?.task.id, version: kept?.version } })
    })
    expect(reply).toMatchObject({ outcome: 'ok', task: { state: { status: 'resolved' } } })
    expect(reply?.files).toHaveLength(1)
  })
})

describe('a keep that is refused', () => {
  const unchanged = (w: World, before: string) => {
    expect(readFileSync(only(w.questions), 'utf8')).toBe(before)
    expect(status(w)).toBe('')
  }

  test('a question that links a private item is not resolved either, and the refusal names the item', async () => {
    const w = world()
    const { reply, before, priv } = await withClient(w, async (client) => {
      const priv = await apply(client, {
        op: 'create',
        args: { kind: 'task', epic: EPIC, title: 'Private work', root: 'private', seed: 5 },
      })
      const made = await ask(client, SHARED_TASK)
      const linked = await apply(client, {
        op: 'link',
        id: made?.task.id,
        version: made?.task.version,
        args: { to: priv?.task.id, type: 'informs' },
      })
      const dir = w.questions
      const before = readFileSync(join(dir, readdirSync(dir)[0] as string), 'utf8')
      return {
        priv,
        before,
        reply: await resolve(client, { task: { id: made?.task.id, version: linked?.version } }),
      }
    })
    expect(reply).toMatchObject({ outcome: 'refused' })
    expect(reply?.message).toContain(priv?.task.id)
    expect(reply?.message).toContain('private')
    expect(reply?.message).toContain('not resolved')
    expect(reply?.message).toContain('keep')
    unchanged(w, before)
  })

  test('an id that the shared plan already has, on another branch, is not resolved either', async () => {
    const w = world()
    const { reply, before } = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      git(w.repo, 'checkout', '--quiet', '-b', 'other')
      const there = join(w.repo, EPIC_DIR, 'tasks', `${made?.task.id}-theirs.md`)
      writeFileSync(there, frontmatter(made?.task.id))
      commitAll(w.repo, 'their item')
      git(w.repo, 'checkout', '--quiet', 'main')
      const before = readFileSync(join(w.questions, readdirSync(w.questions)[0] as string), 'utf8')
      return { before, reply: await resolve(client, made) }
    })
    expect(reply).toMatchObject({ outcome: 'refused' })
    expect(reply?.message).toContain('is already used in the shared plan')
    expect(reply?.message).toContain('not resolved')
    unchanged(w, before)
  })

  test('a question whose epic has no shared folder is not resolved either', async () => {
    const w = world()
    const { reply, before } = await withClient(w, async (client) => {
      const epic = await apply(client, {
        op: 'create',
        args: { kind: 'epic', title: 'Private epic', root: 'private', seed: 9 },
      })
      const made = await ask(client, SHARED_TASK, { epic: epic?.task.id })
      const dir = join(w.planning, 'epics', epic?.task.id, 'questions')
      const before = readFileSync(join(dir, readdirSync(dir)[0] as string), 'utf8')
      return { before, reply: await resolve(client, made) }
    })
    expect(reply).toMatchObject({ outcome: 'refused' })
    expect(reply?.message).toContain('is private')
    expect(reply?.message).toContain('not resolved')
    expect(before).toContain('status: open')
    expect(status(w)).toBe('')
  })

  test('a question that is in both roots is refused, and neither copy is changed', async () => {
    const w = world()
    const { reply, before } = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      const copy = join(w.repo, EPIC_DIR, 'questions', `${made?.task.id}-copy.md`)
      mkdirSync(dirname(copy), { recursive: true })
      writeFileSync(copy, readFileSync(join(w.questions, readdirSync(w.questions)[0] as string), 'utf8'))
      return { before: readFileSync(copy, 'utf8'), reply: await resolve(client, made) }
    })
    expect(reply).toMatchObject({ outcome: 'refused' })
    expect(reply?.message).toContain('both roots')
    const folder = join(w.repo, EPIC_DIR, 'questions')
    expect(readFileSync(join(folder, readdirSync(folder)[0] as string), 'utf8')).toBe(before)
    expect(readFileSync(only(w.questions), 'utf8')).toContain('status: open')
  })

  test('a stale version is a conflict and writes nothing, and a question already resolved is refused', async () => {
    const w = world()
    const { stale, again, before } = await withClient(w, async (client) => {
      const made = await ask(client, null)
      const before = readFileSync(only(w.questions), 'utf8')
      const stale = await resolve(client, { task: { id: made?.task.id, version: 'f'.repeat(64) } })
      const done = await resolve(client, made)
      const again = await resolve(client, { task: { id: made?.task.id, version: done?.version } })
      return { stale, again, before }
    })
    expect(before).toContain('status: open')
    expect(stale).toMatchObject({ outcome: 'conflict' })
    expect(again).toMatchObject({ outcome: 'refused' })
    expect(again?.message).toContain('already resolved')
  })

  test('an agent is refused by the provider, and nothing is written or kept', async () => {
    const w = world()
    const { reply, before } = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      const before = readFileSync(only(w.questions), 'utf8')
      return { before, reply: await resolve(client, made, { actor: AGENT }) }
    })
    expect(reply).toMatchObject({ outcome: 'refused' })
    expect(reply?.message).toContain('the agent of run R-7')
    unchanged(w, before)
  })

  test('a resolve with no day in actor.at is refused, and nothing is kept', async () => {
    const w = world()
    const { reply, before } = await withClient(w, async (client) => {
      const made = await ask(client, SHARED_TASK)
      const before = readFileSync(only(w.questions), 'utf8')
      return { before, reply: await resolve(client, made, { actor: { kind: 'person' } }) }
    })
    expect(reply).toMatchObject({ outcome: 'refused' })
    expect(reply?.message).toContain('actor.at')
    unchanged(w, before)
  })
})

describe('resolve and keep are both files or neither', () => {
  test('a kill between the two steps leaves both files whole, and the same resolve again finishes it', async () => {
    const w = world()
    const made = await withClient(w, (client) => ask(client, SHARED_TASK))
    const id = made?.task.id as string
    const doomed = await spawnProvider(w.repo, { COLLIDE_PACK_DATA: w.data, COLLIDE_FAILPOINT: 'between-files' })
    const send = (client: { request: (method: string, params: unknown) => Promise<Row> }) =>
      client.request('apply', {
        op: 'resolve',
        id,
        version: made?.task.version,
        args: { choice: 'large' },
        actor: PERSON,
      })
    await expect(send(doomed)).rejects.toThrow('before it answered')
    expect(await doomed.exited).toEqual(KILLED)

    // The shared copy is written first, whole and resolved; the private one is as it was, open.
    const path = join(w.repo, EPIC_DIR, 'questions', `${id}-which-sample.md`)
    expect(readFileSync(path, 'utf8')).toContain('status: resolved\n')
    expect(readFileSync(only(w.questions), 'utf8')).toContain('status: open\n')
    const temps = [...readdirSync(dirname(path)), ...readdirSync(w.questions)].filter((n) => n.endsWith('.collide-tmp'))
    expect(temps).toEqual([])

    const next = await spawnProvider(w.repo, { COLLIDE_PACK_DATA: w.data })
    const finished = await send(next)
    const listing = (await next.request('list')) as Row
    await next.close()
    expect(finished).toMatchObject({ outcome: 'ok', files: [`${EPIC_DIR}/questions/${id}-which-sample.md`] })
    expect(finished.task).toMatchObject({ id, state: { status: 'resolved' } })
    expect(readdirSync(w.questions)).toEqual([])
    expect(readFileSync(path, 'utf8').split('## Decision').length - 1).toBe(1)
    expect(listing.invalid).toEqual([])
    expect(listing.tasks.filter((task: Row) => task.id === id)).toHaveLength(1)
  }, 30_000)
})
