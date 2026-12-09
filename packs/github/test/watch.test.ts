// The poll and the reconcile of `watch` (ts-0174-wf), against the fake API with fake timers. Only the timers and
// `Date` are faked: the fake server and `fetch` run in real time, so each step waits for the loop to go idle.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { ApiClient } from '../src/api.ts'
import { draftTask, projectTasks } from '../src/project-items.ts'
import type { DraftItem, ProjectItem } from '../src/project-items.ts'
import type { ProjectFound } from '../src/projects.ts'
import { githubSource } from '../src/provider.ts'
import type { GithubSource } from '../src/provider.ts'
import { createWatcher, realTimers } from '../src/watch.ts'
import { writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import {
  draftItem,
  issueOf,
  itemsOf,
  projectOf,
  projectOwner,
  publicRepo,
  startFakeGithub,
} from './support/fake-github.ts'
import type { FakeGithub, FakeProject, FakeRepo } from './support/fake-github.ts'

const NOW = '2026-11-10T12:00:00Z'
const EDGE = 'acme/edge'
const OTHER = 'acme/other'
const POLL = 30
const PROJECTS = 20
const RECONCILE = 120
const LAST_FILE = 'last-reconcile'
const EDGE_BOARD = { owner: 'acme', number: 3 }

let folder = ''
let dataDir = ''
let gh: FakeGh
let fake: FakeGithub
let source: GithubSource | null = null
const sent: Array<{ method: string; params: Record<string, any> }> = []
const notify = (method: string, params: unknown) => void sent.push({ method, params: params as Record<string, any> })

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'Date'] })
  vi.setSystemTime(new Date(NOW))
  sent.length = 0
  folder = mkdtempSync(join(tmpdir(), 'github-watch-'))
  dataDir = join(folder, 'data')
  mkdirSync(dataDir)
  gh = writeFakeGh(folder)
})

afterEach(async () => {
  source?.stop()
  source = null
  vi.useRealTimers()
  await fake.close()
  rmSync(folder, { recursive: true, force: true })
})

/** Three open issues of `acme/edge`, updated on 11-02 (1), 11-03 (2) and 11-01 (3). */
const edgeIssues = () => [
  issueOf(EDGE, 1, { updated_at: '2026-11-02T10:00:00Z' }),
  issueOf(EDGE, 2, { updated_at: '2026-11-03T10:00:00Z' }),
  issueOf(EDGE, 3, { updated_at: '2026-11-01T10:00:00Z' }),
]

interface Boot {
  repos?: Record<string, FakeRepo>
  config?: Record<string, unknown>
  /** The stored time of the last reconcile, in epoch ms; null stores none; text stores that text. Default: now. */
  last?: number | string | null
  /** Give the provider no data folder. */
  noData?: boolean
  /** The board names project 3 of `acme` (the Edge board: acme/edge#1 In Progress, and a draft). */
  projects?: boolean
}

/** Starts the fake, initializes, and lists: the state the daemon has just before it calls `watch`. */
async function boot(options: Boot = {}): Promise<FakeRepo> {
  const repos = options.repos ?? { [EDGE]: publicRepo(edgeIssues()) }
  fake = await startFakeGithub(repos)
  const last = options.last === undefined ? Date.now() : options.last
  if (last !== null) writeFileSync(join(dataDir, LAST_FILE), String(last))
  source = githubSource({
    env: { PATH: `${gh.bin}:/usr/bin:/bin` },
    now: () => Date.now(),
    packData: options.noData === true ? null : dataDir,
  })
  const config = {
    apiUrl: fake.url,
    pollSeconds: POLL,
    reconcileSeconds: RECONCILE,
    projectsPollSeconds: PROJECTS,
    ...options.config,
  }
  const board = {
    origin: null,
    repos: Object.keys(repos),
    ...(options.projects === true ? { projects: [EDGE_BOARD] } : {}),
  }
  if (options.projects === true) {
    fake.scopes = 'repo, project'
    fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  }
  await source.handlers.initialize({ config, root: folder, board }, notify)
  await source.handlers.list({}, notify)
  return repos[EDGE] as FakeRepo
}

const startWatch = async () => {
  await source?.handlers.watch?.({ checkouts: [] }, notify)
  await source?.idle()
}

/** Lets `seconds` pass, and waits for the loop to finish what that started. */
async function pass(seconds: number) {
  await vi.advanceTimersByTimeAsync(seconds * 1000)
  await source?.idle()
}

const tick = async (times = 1) => {
  for (let count = 0; count < times; count += 1) await pass(POLL)
}

const changes = () => sent.filter((message) => message.method === 'task.changed').map((message) => message.params)
const removals = () => sent.filter((message) => message.method === 'task.removed').map((message) => message.params)
const stales = () => sent.filter((message) => message.method === 'source.stale').map((message) => message.params)
/** The listing requests that are polls: they ask for every state. */
const pollRequests = () => fake.requests.filter((request) => request.path.includes('state=all'))

const edit = (repo: FakeRepo, number: number, extra: Record<string, unknown>) => {
  repo.issues = repo.issues.map((issue) => (issue.number === number ? { ...issue, ...extra } : issue))
}
const drop = (repo: FakeRepo, number: number) => {
  repo.issues = repo.issues.filter((issue) => issue.number !== number)
}
const OPEN = { status: 'open', category: 'ready' }
const CLOSED = { status: 'closed', category: 'done' }

test('an edit on GitHub is a task.changed with its states, its diff and the cause remote, and no actor', async () => {
  const edge = await boot()
  await startWatch()
  edit(edge, 1, { title: 'Renamed', updated_at: '2026-11-04T10:00:00Z' })
  await tick()
  expect(changes()).toEqual([
    {
      key: 'github:acme/edge#1',
      version: '2026-11-04T10:00:00Z',
      from: OPEN,
      to: OPEN,
      diff: { title: { from: 'Issue 1', to: 'Renamed' } },
      cause: 'remote',
    },
  ])
  expect('actor' in (changes()[0] ?? {})).toBe(false)
})

test('the diff names labels and owners as added and removed, and a body edit as body', async () => {
  const edge = await boot()
  await startWatch()
  edit(edge, 2, {
    body: 'A new body.',
    labels: [{ name: 'bug' }, { name: 'p1' }],
    assignees: [{ login: 'hubot' }],
    updated_at: '2026-11-04T10:00:00Z',
  })
  await tick()
  const diff = changes()[0]?.diff
  expect(diff?.body).toEqual({ from: 'I\'m having a problem with this.', to: 'A new body.' })
  expect(diff?.labels).toEqual({ added: ['p1'], removed: [] })
  expect(diff?.owners).toEqual({ added: ['hubot'], removed: ['octocat'] })
})

test('a poll that finds nothing changed says nothing, and asks newest first since the newest less 1 s', async () => {
  await boot()
  await startWatch()
  await tick()
  expect(sent).toEqual([])
  const request = pollRequests()[0]
  expect(request?.path).toContain('sort=updated')
  expect(request?.path).toContain('direction=desc')
  expect(request?.path).toContain(`since=${encodeURIComponent('2026-11-03T09:59:59Z')}`)
})

test('the poll sends the ETag of the first page, and a 304 changes nothing', async () => {
  const edge = await boot()
  await startWatch()
  await tick()
  expect(pollRequests()[0]?.headers['if-none-match']).toBeUndefined()
  await tick()
  const second = pollRequests()[1]
  expect(second?.headers['if-none-match']).toMatch(/^"[0-9a-f]+"$/)
  expect(sent).toEqual([])
  // A change gives a new ETag, so the next poll reads it.
  edit(edge, 1, { title: 'Again', updated_at: '2026-11-04T10:00:00Z' })
  await tick()
  expect(changes().map((change) => change.key)).toEqual(['github:acme/edge#1'])
})

test('a new issue is a task.changed from null', async () => {
  const edge = await boot()
  await startWatch()
  edge.issues = [issueOf(EDGE, 4, { updated_at: '2026-11-05T10:00:00Z' }), ...edge.issues]
  await tick()
  const [change] = changes()
  expect(changes()).toHaveLength(1)
  expect(change).toMatchObject({ key: 'github:acme/edge#4', from: null, to: OPEN, cause: 'remote' })
  expect(change?.diff.title).toEqual({ from: null, to: 'Issue 4' })
})

test('an issue that closes inside the window is a change to closed', async () => {
  const edge = await boot()
  await startWatch()
  edit(edge, 1, {
    state: 'closed',
    state_reason: 'completed',
    closed_at: '2026-11-09T10:00:00Z',
    updated_at: '2026-11-09T10:00:00Z',
  })
  await tick()
  expect(changes()).toHaveLength(1)
  expect(changes()[0]).toMatchObject({ key: 'github:acme/edge#1', from: OPEN, to: CLOSED })
  expect(changes()[0]?.diff.status).toEqual({ from: 'open', to: 'closed' })
})

test('an unknown issue closed before the window is not a new task, even when it was updated just now', async () => {
  const edge = await boot()
  await startWatch()
  edge.issues = [
    issueOf(EDGE, 8, {
      state: 'closed',
      state_reason: 'completed',
      closed_at: '2026-08-01T10:00:00Z',
      updated_at: '2026-11-10T11:59:00Z',
    }),
    ...edge.issues,
  ]
  await tick()
  expect(sent).toEqual([])
  // A known issue that closed long ago and is touched again is still told.
  edit(edge, 3, { state: 'closed', closed_at: '2026-08-01T10:00:00Z', updated_at: '2026-11-10T11:59:30Z' })
  await tick()
  expect(changes().map((change) => change.key)).toEqual(['github:acme/edge#3'])
})

test('a reconcile removes what is gone, with the cause GitHub gives: deleted, transferred, unknown', async () => {
  const edge = await boot({
    repos: {
      [EDGE]: publicRepo([
        ...edgeIssues(),
        issueOf(EDGE, 4, { updated_at: '2026-11-01T11:00:00Z' }),
        issueOf(EDGE, 5, { updated_at: '2026-11-01T12:00:00Z' }),
        issueOf(EDGE, 6, { updated_at: '2026-11-01T13:00:00Z' }),
      ]),
    },
  })
  await startWatch()
  drop(edge, 3) // not found
  drop(edge, 4) // gone
  drop(edge, 5) // moved
  // Closed long ago: out of the window, still there.
  edit(edge, 6, { state: 'closed', closed_at: '2026-08-01T10:00:00Z' })
  edge.answers = { 4: 410, 5: 301 }
  await tick(3)
  expect(removals()).toEqual([])
  await tick()
  expect(removals()).toEqual(
    expect.arrayContaining([
      { key: 'github:acme/edge#3', cause: 'deleted' },
      { key: 'github:acme/edge#4', cause: 'deleted' },
      { key: 'github:acme/edge#5', cause: 'transferred' },
      { key: 'github:acme/edge#6', cause: 'unknown' },
    ]),
  )
  expect(removals()).toHaveLength(4)
})

test('a reconcile finds a change the poll could not see, and an issue that is new', async () => {
  const edge = await boot()
  await startWatch()
  // Older than the newest known issue: the poll's `since` skips it.
  edit(edge, 1, { title: 'Quiet edit', updated_at: '2026-11-02T11:00:00Z' })
  edge.issues = [issueOf(EDGE, 9, { updated_at: '2026-11-02T12:00:00Z' }), ...edge.issues]
  await tick(3)
  expect(changes()).toEqual([])
  await tick()
  expect(changes().map((change) => [change.key, change.from])).toEqual(
    expect.arrayContaining([
      ['github:acme/edge#1', OPEN],
      ['github:acme/edge#9', null],
    ]),
  )
  expect(changes()).toHaveLength(2)
})

test('a reconcile is also the poll of its tick, and records its time in the data folder', async () => {
  await boot()
  await startWatch()
  await tick(3)
  expect(readFileSync(join(dataDir, LAST_FILE), 'utf8')).toBe(String(Date.parse(NOW)))
  await tick()
  expect(readFileSync(join(dataDir, LAST_FILE), 'utf8')).toBe(String(Date.parse(NOW) + RECONCILE * 1000))
  expect(existsSync(join(dataDir, `${LAST_FILE}.tmp`))).toBe(false)
})

test('at watch start a reconcile runs when the stored time is older than the period', async () => {
  const edge = await boot({ last: Date.now() - (RECONCILE + 1) * 1000 })
  drop(edge, 3)
  await startWatch()
  await pass(0)
  expect(removals()).toEqual([{ key: 'github:acme/edge#3', cause: 'deleted' }])
  expect(readFileSync(join(dataDir, LAST_FILE), 'utf8')).toBe(String(Date.now()))
})

test('at watch start no reconcile runs when the stored time is within the period', async () => {
  const edge = await boot({ last: Date.now() - (RECONCILE - 10) * 1000 })
  drop(edge, 3)
  await startWatch()
  await pass(0)
  expect(removals()).toEqual([])
  expect(fake.requests.filter((request) => request.path.includes('state=closed'))).toHaveLength(1)
})

test.each([
  ['there is no file', null],
  ['the file cannot be read as a time', 'not a time'],
])('at watch start a reconcile runs when %s', async (_name, last) => {
  const edge = await boot({ last })
  drop(edge, 3)
  await startWatch()
  await pass(0)
  expect(removals()).toEqual([{ key: 'github:acme/edge#3', cause: 'deleted' }])
})

test('with no data folder the last reconcile is never: it runs at start and writes no file', async () => {
  const edge = await boot({ noData: true, last: null })
  drop(edge, 3)
  await startWatch()
  await pass(0)
  expect(removals()).toEqual([{ key: 'github:acme/edge#3', cause: 'deleted' }])
  expect(existsSync(join(dataDir, LAST_FILE))).toBe(false)
})

test('a reconcile that cannot read every repo emits nothing, records no time, and tells once', async () => {
  const repos = { [EDGE]: publicRepo(edgeIssues()), [OTHER]: publicRepo([issueOf(OTHER, 1)]) }
  await boot({ repos, last: null })
  drop(repos[EDGE], 3)
  repos[OTHER].issuesStatus = 404
  await startWatch()
  await pass(0)
  expect(removals()).toEqual([])
  expect(changes()).toEqual([])
  expect(existsSync(join(dataDir, LAST_FILE))).toBe(false)
  expect(stales()).toHaveLength(1)
  expect(stales()[0]?.cause).toBe('missing')
})

test('a failure pauses the poll: nothing is asked and nothing removed until a list succeeds', async () => {
  const edge = await boot()
  await startWatch()
  fake.failWith = { status: 401 }
  await tick()
  expect(stales()).toEqual([expect.objectContaining({ cause: 'auth' })])
  const asked = fake.requests.length
  drop(edge, 3)
  await tick(8)
  expect(fake.requests.length).toBe(asked)
  expect(removals()).toEqual([])
  expect(stales()).toHaveLength(1)
})

test('a list after the token is back resumes the poll', async () => {
  const edge = await boot()
  await startWatch()
  fake.failWith = { status: 401 }
  await tick()
  await expect(source?.handlers.list({}, notify)).rejects.toThrow()
  await tick(2)
  expect(pollRequests()).toHaveLength(1)
  fake.failWith = null
  await source?.handlers.list({}, notify)
  edit(edge, 1, { title: 'After', updated_at: '2026-11-06T10:00:00Z' })
  await tick()
  expect(changes().map((change) => change.key)).toEqual(['github:acme/edge#1'])
})

test('a poll that overlaps a list adds nothing the list already has', async () => {
  const edge = await boot()
  await startWatch()
  edit(edge, 1, { title: 'During', updated_at: '2026-11-06T10:00:00Z' })
  let release = () => {}
  fake.hold = new Promise<void>((resolve) => (release = resolve))
  await vi.advanceTimersByTimeAsync(POLL * 1000)
  await source?.handlers.list({}, notify)
  release()
  await source?.idle()
  fake.hold = null
  expect(changes()).toEqual([])
  await tick()
  expect(changes()).toEqual([])
})

test('a reconcile that overlaps a list is dropped: what it found is not told', async () => {
  const edge = await boot({ last: null })
  drop(edge, 3)
  let release = () => {}
  fake.hold = new Promise<void>((resolve) => (release = resolve))
  await source?.handlers.watch?.({ checkouts: [] }, notify)
  await vi.advanceTimersByTimeAsync(0)
  // The reconcile has listed and is reading issue 3 when the daemon's list comes in and sees it gone.
  await vi.waitFor(() => expect(fake.requests.some((request) => request.path.endsWith('/issues/3'))).toBe(true))
  await source?.handlers.list({}, notify)
  release()
  await source?.idle()
  fake.hold = null
  expect(removals()).toEqual([])
  expect(existsSync(join(dataDir, LAST_FILE))).toBe(false)
})

test('under 50 requests left the interval doubles until the reset', async () => {
  await boot({ config: { reconcileSeconds: 3600 } })
  fake.remaining = 49
  fake.resetAt = Date.now() / 1000 + 3600
  await startWatch()
  await tick()
  expect(pollRequests()).toHaveLength(1)
  await tick()
  expect(pollRequests()).toHaveLength(1)
  await tick()
  expect(pollRequests()).toHaveLength(2)
  // After the reset the interval is the poll again.
  fake.resetAt = Date.now() / 1000 - 1
  await tick(3)
  expect(pollRequests()).toHaveLength(4)
})

test('at zero left the source is stale with cause rate_limit, and the poll resumes at the reset', async () => {
  const edge = await boot({ config: { reconcileSeconds: 3600 } })
  await startWatch()
  fake.remaining = 0
  fake.resetAt = Date.now() / 1000 + 300
  await tick()
  expect(pollRequests()).toHaveLength(1)
  expect(stales()).toEqual([expect.objectContaining({ cause: 'rate_limit' })])
  await pass(240)
  expect(pollRequests()).toHaveLength(1)
  fake.remaining = 4999
  edit(edge, 1, { title: 'Later', updated_at: '2026-11-06T10:00:00Z' })
  await pass(61)
  expect(pollRequests()).toHaveLength(2)
  expect(changes().map((change) => change.key)).toEqual(['github:acme/edge#1'])
})

test('a poll past the cap reads nothing of what it got: it becomes a reconcile', async () => {
  const edge = await boot()
  await startWatch()
  const open = Array.from({ length: 525 }, (_, index) =>
    issueOf(EDGE, 100 + index, { updated_at: '2026-11-05T10:00:00Z' }),
  )
  const closed = Array.from({ length: 525 }, (_, index) =>
    issueOf(EDGE, 700 + index, {
      state: 'closed',
      state_reason: 'completed',
      closed_at: '2026-11-05T10:00:00Z',
      updated_at: '2026-11-05T10:00:00Z',
    }),
  )
  edge.issues = [...open, ...closed, ...edge.issues]
  await tick()
  const pages = pollRequests().map((request) => new URL(request.path, fake.url).searchParams.get('page') ?? '1')
  expect(pages).toEqual(['1', '2', '3', '4', '5', '6', '7', '8', '9', '10'])
  // The reconcile read the open listing and the closed one of the window, then told each issue once.
  expect(fake.requests.some((request) => request.path.includes('state=open&sort=updated'))).toBe(true)
  const keys = changes().map((change) => change.key)
  expect(keys).toHaveLength(1050)
  expect(new Set(keys).size).toBe(1050)
  expect(existsSync(join(dataDir, LAST_FILE))).toBe(true)
  expect(readFileSync(join(dataDir, LAST_FILE), 'utf8')).toBe(String(Date.now()))
})

test('stop ends the loop: no timer is left and no request is made', async () => {
  await boot()
  await startWatch()
  source?.stop()
  const asked = fake.requests.length
  expect(vi.getTimerCount()).toBe(0)
  await vi.advanceTimersByTimeAsync(10 * POLL * 1000)
  expect(fake.requests.length).toBe(asked)
})

test('pollSeconds and reconcileSeconds that are not whole numbers in range fall back to 30 and 3600', async () => {
  const edge = await boot({ config: { pollSeconds: 0, reconcileSeconds: 4 }, last: Date.now() - 1_000_000 })
  drop(edge, 3)
  await startWatch()
  await pass(0)
  // 1000 s is under 3600: no reconcile at start.
  expect(removals()).toEqual([])
  await pass(29)
  expect(pollRequests()).toHaveLength(0)
  await pass(1)
  expect(pollRequests()).toHaveLength(1)
})

test('the poll after a write of this source tells nothing for it, and still tells a later outside edit', async () => {
  const edge = await boot()
  await startWatch()
  const answer = await source?.handlers.apply?.(
    { op: 'setStatus', id: 'acme/edge#1', args: { status: 'done' }, version: '2026-11-02T10:00:00Z' },
    notify,
  )
  expect(answer).toMatchObject({ outcome: 'ok' })
  expect(edge.issues.find((issue) => issue.number === 1)).toMatchObject({ state: 'closed' })

  await tick(2)
  expect(changes()).toEqual([])
  expect(pollRequests().length).toBeGreaterThan(0)

  // Someone else closes #2 on GitHub: that is a change, and told as one.
  edit(edge, 2, { state: 'closed', state_reason: 'completed', closed_at: NOW, updated_at: '2026-11-10T12:01:00Z' })
  await tick()
  expect(changes().map((change) => [change.key, change.cause, change.to])).toEqual([
    ['github:acme/edge#2', 'remote', CLOSED],
  ])
})

// Stage 6d (ts-0296-av): the items of the named projects are read in full every `projectsPollSeconds`, on a timer of
// their own, and what differs from what core was told is told. The Edge board holds acme/edge#1 (In Progress) and a
// draft; the repo pass has its own timer.

const ISSUE_ONE = 'github:acme/edge#1'
const DRAFT_TWO = 'github:acme/projects/3/draft/PVTI_item02'
const NEW_DRAFT = 'github:acme/projects/3/draft/PVTI_draft0001'
const DONE_VALUE = { name: 'Done', optionId: 'opt_done' }
const SEEN = '2026-11-02T10:00:00Z'
const LATER = '2026-11-04T10:00:00Z'

const edgeBoard = (): FakeProject => {
  const found = fake.owners.get('acme')?.projects.get(3)
  if (found === undefined) throw new Error('the fake has no project 3: boot with projects')
  return found
}
/** Changes one item of the Edge board in place, by its node id. */
const setItem = (id: string, extra: Record<string, unknown>) => {
  const nodes = itemsOf(edgeBoard())
  const at = nodes.findIndex((node) => node.id === id)
  nodes[at] = { ...nodes[at], ...extra }
}
const projectReads = () => fake.graphqlCalls('ProjectItems')
const projectPass = async (times = 1) => {
  for (let count = 0; count < times; count += 1) await pass(PROJECTS)
}

test('a Status change in a project is one task.changed with the new status and version in one interval', async () => {
  await boot({ projects: true })
  await startWatch()
  setItem('PVTI_item01', { updatedAt: LATER, fieldValueByName: DONE_VALUE })
  await projectPass()
  expect(changes()).toEqual([
    {
      key: ISSUE_ONE,
      version: `${SEEN}|${LATER}`,
      from: { status: 'In Progress', category: 'backlog' },
      to: { status: 'Done', category: 'backlog' },
      diff: {
        status: { from: 'In Progress', to: 'Done' },
        'fields.project_status': { from: 'In Progress', to: 'Done' },
      },
      cause: 'remote',
    },
  ])
  // The repo pass has not run yet (30 s): the project pass is on a timer of its own.
  expect(pollRequests()).toHaveLength(0)
})

test('an item added to a project is a task.changed from nothing', async () => {
  await boot({ projects: true })
  await startWatch()
  itemsOf(edgeBoard()).push(draftItem(1, { fieldValueByName: { name: 'Todo', optionId: 'opt_todo' } }))
  await projectPass()
  expect(changes()).toHaveLength(1)
  expect(changes()[0]).toMatchObject({ key: NEW_DRAFT, from: null, to: { status: 'Todo' }, cause: 'remote' })
  expect(removals()).toEqual([])
})

test('an item deleted from a project is a task.removed with the cause deleted', async () => {
  await boot({ projects: true })
  await startWatch()
  const nodes = itemsOf(edgeBoard())
  nodes.splice(
    nodes.findIndex((node) => node.id === 'PVTI_item02'),
    1,
  )
  await projectPass()
  expect(removals()).toEqual([{ key: DRAFT_TWO, cause: 'deleted' }])
  expect(changes()).toEqual([])
})

test('a pass that finds nothing new tells nothing, however often it reads', async () => {
  await boot({ projects: true })
  await startWatch()
  const before = projectReads().length
  await projectPass(3)
  expect(projectReads().length - before).toBe(3)
  expect(changes()).toEqual([])
  expect(removals()).toEqual([])
})

test('a list while a project pass is reading drops that pass, and the next pass tells what is then new', async () => {
  await boot({ projects: true })
  await startWatch()
  let release = () => {}
  fake.holdGraphql = new Promise<void>((resolve) => (release = resolve))
  const asked = () =>
    fake.requests.filter((request) =>
      (request.body as { query?: string } | null)?.query?.includes('query ProjectItems'),
    )
  const before = asked().length
  await vi.advanceTimersByTimeAsync(PROJECTS * 1000)
  // A held request is logged when it arrives, but `graphqlCalls` names it only once it is answered.
  await vi.waitFor(() => expect(asked().length - before).toBe(1))
  // The daemon's list sees the project as it is now, which the loop is told nothing of.
  setItem('PVTI_item01', { updatedAt: LATER, fieldValueByName: DONE_VALUE })
  fake.holdGraphql = null
  await source?.handlers.list({}, notify)
  // The pass that began before the list reads the project again, as it is by then: it must not tell that.
  setItem('PVTI_item01', {
    updatedAt: '2026-11-05T10:00:00Z',
    fieldValueByName: { name: 'Todo', optionId: 'opt_todo' },
  })
  release()
  await source?.idle()
  expect(changes()).toEqual([])
  await projectPass()
  expect(changes()).toHaveLength(1)
  expect(changes()[0]).toMatchObject({ key: ISSUE_ONE, from: { status: 'Done' }, to: { status: 'Todo' } })
})

test('projectsPollSeconds of 1 reads the projects each second', async () => {
  await boot({ projects: true, config: { projectsPollSeconds: 1 } })
  await startWatch()
  const before = projectReads().length
  await pass(1)
  await pass(1)
  await pass(1)
  expect(projectReads().length - before).toBe(3)
})

test.each([0, -1, 1.5, 'ten', null])('projectsPollSeconds of %j falls back to 30', async (value) => {
  await boot({ projects: true, config: { projectsPollSeconds: value } })
  await startWatch()
  const before = projectReads().length
  await pass(29)
  expect(projectReads().length - before).toBe(0)
  await pass(1)
  expect(projectReads().length - before).toBe(1)
})

test('at zero left the project pass is stale with cause rate_limit and sends nothing until the reset', async () => {
  await boot({ projects: true, config: { reconcileSeconds: 3600 } })
  await startWatch()
  const before = projectReads().length
  fake.remaining = 0
  fake.resetAt = Date.now() / 1000 + 300
  await projectPass()
  expect(projectReads().length - before).toBe(1)
  expect(stales().map((stale) => stale.cause)).toEqual(['rate_limit'])
  await pass(240)
  expect(projectReads().length - before).toBe(1)
  fake.remaining = 4999
  setItem('PVTI_item01', { updatedAt: LATER, fieldValueByName: DONE_VALUE })
  await pass(41)
  expect(projectReads().length - before).toBe(2)
  expect(changes().map((change) => change.key)).toEqual([ISSUE_ONE])
})

test('a project that cannot be read makes the source stale with the failure cause, and the pass stops', async () => {
  await boot({ projects: true })
  await startWatch()
  const before = projectReads().length
  fake.operations.ProjectItems = () => ({ errors: [{ type: 'INSUFFICIENT_SCOPES', message: 'needs read:project' }] })
  await projectPass()
  expect(stales()).toEqual([
    expect.objectContaining({ cause: 'auth', reason: expect.stringContaining('acme/projects/3') }),
  ])
  await projectPass(5)
  expect(projectReads().length - before).toBe(1)
  expect(changes()).toEqual([])
})

test('the repo poll tells a task a project holds with the project\'s option and joined version', async () => {
  const edge = await boot({ projects: true, config: { projectsPollSeconds: 3600 } })
  await startWatch()
  edit(edge, 1, { title: 'Renamed', updated_at: LATER })
  await tick()
  expect(changes()).toEqual([
    {
      key: ISSUE_ONE,
      version: `${LATER}|${SEEN}`,
      from: { status: 'In Progress', category: 'backlog' },
      to: { status: 'In Progress', category: 'backlog' },
      diff: { title: { from: 'Issue 1', to: 'Renamed' } },
      cause: 'remote',
    },
  ])
})

test('the reconcile keeps a held task\'s option too', async () => {
  const edge = await boot({ projects: true, config: { projectsPollSeconds: 3600 }, last: null })
  edit(edge, 1, { title: 'Renamed', updated_at: LATER })
  await startWatch()
  await pass(0)
  expect(changes().map((change) => [change.key, change.to.status, change.version])).toEqual([
    [ISSUE_ONE, 'In Progress', `${LATER}|${SEEN}`],
  ])
})

test('an issue that leaves its project is told as a change back to the plain open task', async () => {
  await boot({ projects: true })
  await startWatch()
  const nodes = itemsOf(edgeBoard())
  nodes.splice(
    nodes.findIndex((node) => node.id === 'PVTI_item01'),
    1,
  )
  await tick()
  const left = changes().filter((change) => change.key === ISSUE_ONE)
  expect(left).toEqual([
    {
      key: ISSUE_ONE,
      version: SEEN,
      from: { status: 'In Progress', category: 'backlog' },
      to: OPEN,
      diff: {
        status: { from: 'In Progress', to: 'open' },
        'fields.project': { from: 'acme/projects/3', to: null },
        'fields.project_status': { from: 'In Progress', to: null },
      },
      cause: 'remote',
    },
  ])
  expect(removals().filter((removed) => removed.key === ISSUE_ONE)).toEqual([])
})

test('a project pass does not move the repo pass: with no projects named there is only the repo timer', async () => {
  await boot()
  await startWatch()
  expect(vi.getTimerCount()).toBe(1)
  await tick(2)
  expect(fake.graphqlCalls('ProjectItems')).toEqual([])
})

test('stop ends both timers', async () => {
  await boot({ projects: true })
  await startWatch()
  expect(vi.getTimerCount()).toBe(2)
  source?.stop()
  expect(vi.getTimerCount()).toBe(0)
})

// The watcher alone, with the deps a test gives it: what `note` does for a version a write of the source made.

const FOUND: ProjectFound = {
  owner: 'acme',
  number: 3,
  id: 'PVT_x',
  title: 'Edge board',
  field: { id: 'F', name: 'Status', options: [] },
}
const draftAt = (updatedAt: string, status: string): DraftItem => ({
  id: 'PVTI_d1',
  project: FOUND,
  updatedAt,
  status,
  content: { kind: 'draft', title: 'A draft', body: null, author: null },
})

test('note makes the next project pass tell nothing for the version a write made, and a later one still', async () => {
  let read: ProjectItem[] = [draftAt('2026-11-01T00:00:00Z', 'Todo')]
  const told: Array<{ method: string; params: Record<string, any> }> = []
  const watcher = createWatcher({
    now: () => Date.now(),
    timers: realTimers,
    packData: null,
    closedDays: () => 30,
    repos: () => [],
    projects: () => [FOUND],
    api: () => ({ rateLimit: () => ({}) }) as unknown as ApiClient,
    readRepo: () => Promise.resolve([]),
    taskOf: () => {
      throw new Error('no repo is read')
    },
    readProject: () => Promise.resolve(read),
    overlay: (rest, items) => projectTasks(rest, items, null, undefined),
    fail: (error) => {
      throw error
    },
    recovered: () => {},
  })
  watcher.reset()
  watcher.configure(30, 3600, 10)
  watcher.seed([], read)
  watcher.start((method, params) => void told.push({ method, params: params as Record<string, any> }))
  // The write moved the draft to Done at 11-02: GitHub's answer is noted before any pass reads it.
  read = [draftAt('2026-11-02T00:00:00Z', 'Done')]
  watcher.note(draftTask(draftAt('2026-11-02T00:00:00Z', 'Done'), undefined))
  await vi.advanceTimersByTimeAsync(10_000)
  await watcher.idle()
  expect(told).toEqual([])
  read = [draftAt('2026-11-03T00:00:00Z', 'Todo')]
  await vi.advanceTimersByTimeAsync(10_000)
  await watcher.idle()
  expect(told.map((message) => [message.method, message.params.version])).toEqual([
    ['task.changed', '2026-11-03T00:00:00Z'],
  ])
  watcher.stop()
})

const NOTHING = { items: [], etag: null, notModified: false }

test('note with the item a write made keeps a repo pass from telling the old item back', async () => {
  const told: Array<{ method: string; params: Record<string, any> }> = []
  const watcher = createWatcher({
    now: () => Date.now(),
    timers: realTimers,
    packData: null,
    closedDays: () => 30,
    repos: () => ['acme/edge'],
    projects: () => [FOUND],
    api: () => ({ rateLimit: () => ({}), getAll: () => Promise.resolve(NOTHING) }) as unknown as ApiClient,
    readRepo: () => Promise.resolve([]),
    taskOf: () => {
      throw new Error('no repo is read')
    },
    readProject: () => Promise.resolve([]),
    overlay: (rest, items) => projectTasks(rest, items, null, undefined),
    fail: (error) => {
      throw error
    },
    recovered: () => {},
  })
  watcher.reset()
  // The repos are polled every 10 seconds and the projects every hour: only a repo pass runs in the test.
  watcher.configure(10, 3600, 3600)
  watcher.seed([], [draftAt('2026-11-01T00:00:00Z', 'Todo')])
  watcher.start((method, params) => void told.push({ method, params: params as Record<string, any> }))
  const written = draftAt('2026-11-02T00:00:00Z', 'Done')
  watcher.note(draftTask(written, undefined), { item: written })
  await vi.advanceTimersByTimeAsync(10_000)
  await watcher.idle()
  expect(told).toEqual([])
  watcher.stop()
})

// ts-0312-ge: a source that declared from what it could not read, or whose project gained an option, asks the host to
// declare it again (`source.redeclare`), once for each difference.

const redeclares = () => sent.filter((message) => message.method === 'source.redeclare')
const REVIEW = { name: 'Review', optionId: 'opt_review' }
/** The Edge project gains a `Review` option, which the board's mapping does not list. */
const addReviewOption = () => {
  const status = (edgeBoard().body.fields as { nodes: Array<{ name: string; options?: unknown[] }> }).nodes.find(
    (field) => field.name === 'Status',
  )
  status?.options?.push({ id: 'opt_review', name: 'Review' })
}
/** A pack started with the fake as it is now, as a new process would be: what it declares. */
const declaredBy = async () => {
  const again = githubSource({ env: { PATH: `${gh.bin}:/usr/bin:/bin` }, now: () => Date.now(), packData: dataDir })
  try {
    const result = await again.handlers.initialize(
      {
        config: { apiUrl: fake.url, pollSeconds: POLL, reconcileSeconds: RECONCILE, projectsPollSeconds: PROJECTS },
        root: folder,
        board: { origin: null, repos: [EDGE], projects: [EDGE_BOARD] },
      },
      notify,
    )
    return result.statuses
  } finally {
    again.stop()
  }
}

test('a pack started while GitHub fails asks to be declared again at the first pass that reads', async () => {
  fake = await startFakeGithub({ [EDGE]: publicRepo(edgeIssues()) })
  fake.scopes = 'repo, project'
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  addReviewOption()
  fake.failWith = { status: 500 }
  source = githubSource({ env: { PATH: `${gh.bin}:/usr/bin:/bin` }, now: () => Date.now(), packData: dataDir })
  const config = { apiUrl: fake.url, pollSeconds: POLL, reconcileSeconds: RECONCILE, projectsPollSeconds: PROJECTS }
  const board = { origin: null, repos: [EDGE], projects: [EDGE_BOARD] }
  const first = await source.handlers.initialize({ config, root: folder, board }, notify)
  expect(first.statuses.map((status) => status.name)).not.toContain('Review')
  await expect(source.handlers.list({}, notify)).rejects.toThrow()
  expect(redeclares()).toEqual([])

  // GitHub answers again: the next list checks again, reads the project and finds what the first start could not.
  fake.failWith = null
  await source.handlers.list({}, notify)

  expect(redeclares()).toEqual([{ method: 'source.redeclare', params: {} }])
  // A new pack, started now, declares the option: in backlog, unmapped.
  expect(await declaredBy()).toContainEqual({ name: 'Review', category: 'backlog', unmapped: true })
  // The same pack lists and passes again: it has asked once.
  await source.handlers.list({}, notify)
  await source.handlers.watch?.({ checkouts: [] }, notify)
  await projectPass(2)
  expect(redeclares()).toHaveLength(1)
})

test('an option added to a project while the pack runs is one source.redeclare at the next pass', async () => {
  await boot({ projects: true })
  await startWatch()
  expect(redeclares()).toEqual([])
  addReviewOption()
  setItem('PVTI_item01', { updatedAt: LATER, fieldValueByName: REVIEW })

  await projectPass()
  expect(redeclares()).toEqual([{ method: 'source.redeclare', params: {} }])
  await projectPass(2)
  expect(redeclares()).toHaveLength(1)
  expect(await declaredBy()).toContainEqual({ name: 'Review', category: 'backlog', unmapped: true })
})

test('a pass and a check that find nothing new send no source.redeclare', async () => {
  await boot({ projects: true })
  await startWatch()
  const before = projectReads().length
  await projectPass(3)
  await source?.handlers.list({}, notify)
  expect(projectReads().length - before).toBeGreaterThanOrEqual(3)
  expect(redeclares()).toEqual([])
})
