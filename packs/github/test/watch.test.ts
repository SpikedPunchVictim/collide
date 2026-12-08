// The poll and the reconcile of `watch` (ts-0174-wf), against the fake API with fake timers. Only the timers and
// `Date` are faked: the fake server and `fetch` run in real time, so each step waits for the loop to go idle.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { githubSource } from '../src/provider.ts'
import type { GithubSource } from '../src/provider.ts'
import { writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import { issueOf, publicRepo, startFakeGithub } from './support/fake-github.ts'
import type { FakeGithub, FakeRepo } from './support/fake-github.ts'

const NOW = '2026-11-10T12:00:00Z'
const EDGE = 'acme/edge'
const OTHER = 'acme/other'
const POLL = 30
const RECONCILE = 120
const LAST_FILE = 'last-reconcile'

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
  const config = { apiUrl: fake.url, pollSeconds: POLL, reconcileSeconds: RECONCILE, ...options.config }
  await source.handlers.initialize({ config, root: folder, board: { origin: null, repos: Object.keys(repos) } }, notify)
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
