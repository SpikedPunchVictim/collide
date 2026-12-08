import { spawn } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { FAKE_TOKEN, writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import {
  draftItem,
  fixture,
  issueOf,
  itemsOf,
  manyDrafts,
  privateRepo,
  projectOf,
  projectOwner,
  publicRepo,
  pullOf,
  shopProject,
  startFakeGithub,
  textField,
} from './support/fake-github.ts'
import type { FakeGithub } from './support/fake-github.ts'

const main = join(import.meta.dirname, '..', 'src', 'main.ts')

let folder = ''
let gh: FakeGh
let fake: FakeGithub

beforeEach(async () => {
  folder = mkdtempSync(join(tmpdir(), 'github-stdio-'))
  gh = writeFakeGh(folder, ['octocat', 'hubot'])
  fake = await startFakeGithub({ 'acme/edge': publicRepo(), 'acme/hidden': privateRepo() })
})

afterEach(async () => {
  await fake.close()
  rmSync(folder, { recursive: true, force: true })
})

type Message = Record<string, any>

/**
 * Runs `node src/main.ts` with a cleared environment (the fake `gh` first on its PATH, unless `path` says otherwise),
 * writes the requests to its stdin, closes it, and returns every stdout message and the stderr text.
 */
async function run(
  requests: object[],
  path: string = `${gh.bin}:/usr/bin:/bin`,
): Promise<{ messages: Message[]; stderr: string }> {
  const child = spawn(process.execPath, [main], {
    cwd: folder,
    env: { PATH: path, HOME: folder },
    stdio: ['pipe', 'pipe', 'pipe'],
  })
  let stdout = ''
  let stderr = ''
  child.stdout.setEncoding('utf8').on('data', (chunk: string) => (stdout += chunk))
  child.stderr.setEncoding('utf8').on('data', (chunk: string) => (stderr += chunk))
  const exited = new Promise<number | null>((resolve) => child.on('close', resolve))
  const killer = setTimeout(() => child.kill('SIGKILL'), 20_000)
  try {
    child.stdin.end(requests.map((request) => `${JSON.stringify(request)}\n`).join(''))
    expect(await exited).toBe(0)
  } finally {
    clearTimeout(killer)
    child.kill('SIGKILL')
  }
  const messages = stdout.trimEnd().split('\n').filter((line) => line !== '').map((line) => JSON.parse(line) as Message)
  // The token is in no output of the provider.
  expect(stdout).not.toContain(FAKE_TOKEN)
  expect(stderr).not.toContain(FAKE_TOKEN)
  return { messages, stderr }
}

const request = (id: number, method: string, params: object = {}) => ({ jsonrpc: '2.0', id, method, params })

const board = (origin: string | null, repos: string[] = []) => ({ origin, repos })

const initialize = (options: { board?: object | null; config?: object } = {}) =>
  request(1, 'initialize', {
    config: { apiUrl: fake.url, ...options.config },
    root: folder,
    board: options.board === undefined ? board(null) : options.board,
  })

/** The tasks a `list` answered (the answer with `id`), empty when it answered an error. */
const tasksOf = (messages: Message[], id: number): Array<Record<string, any>> =>
  messages.find((message) => message.id === id)?.result?.tasks ?? []

const DAY = 86_400_000
/** A time `days` ago, as GitHub writes it. */
const ago = (days: number): string => new Date(Date.now() - days * DAY).toISOString().replace(/\.\d{3}Z$/, 'Z')

const watch = request(9, 'watch', { checkouts: [] })

/** The `source.stale` notices in a run. */
const notices = (messages: Message[]): Message[] => messages.filter((message) => message.method === 'source.stale')

test('initialize declares the contract: global scope, issue and pull-request kinds, ops, and watch only', async () => {
  const { messages } = await run([initialize()])
  const result = messages[0]?.result
  expect(result).toMatchObject({
    scope: 'global',
    idPattern: '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#[0-9]+$',
    shortIdPattern: '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#[0-9]+$',
    capabilities: { watch: true },
    categoryStatus: { ready: 'open', done: 'closed', dropped: 'not_planned' },
  })
  expect(result.capabilities.create).toBeFalsy()
  expect(result.capabilities.collections).toBeFalsy()
  expect(result.capabilities.preview).toBeFalsy()
  expect(result.statuses).toEqual([
    { name: 'open', category: 'ready' },
    { name: 'closed', category: 'done' },
    { name: 'not_planned', category: 'dropped' },
  ])
  expect(result.kinds.map((kind: { name: string }) => kind.name)).toEqual(['issue', 'pull-request'])
  expect(result.fields.map((field: { id: string }) => field.id)).toEqual([
    'repo', 'number', 'url', 'state_reason', 'launchable', 'launch_reason',
  ])
  expect(result.ops.map((op: { name: string }) => op.name)).toEqual(['setStatus', 'comment'])
})

test('with no repos and no origin, list is empty, watch says nothing, and no gh and no request runs', async () => {
  const { messages } = await run([initialize(), request(2, 'list'), request(3, 'get', { id: 'acme/edge#1' }), watch])
  expect(messages[1]).toEqual({ jsonrpc: '2.0', id: 2, result: { tasks: [] } })
  expect(messages[2]).toEqual({ jsonrpc: '2.0', id: 3, result: {} })
  expect(notices(messages)).toEqual([])
  expect(gh.calls()).toEqual([])
  expect(fake.requests).toEqual([])
})

test('a board that sends no board facts is the empty set', async () => {
  const { messages } = await run([initialize({ board: null }), request(2, 'list'), watch])
  expect(messages[1]).toMatchObject({ result: { tasks: [] } })
  expect(notices(messages)).toEqual([])
  expect(gh.calls()).toEqual([])
})

test('list answers the issues of a repo that passes, and get one of them, over the same fake API', async () => {
  const { messages } = await run([
    initialize({ board: board(null, ['acme/edge']) }),
    request(2, 'list'),
    request(3, 'get', { id: 'acme/edge#1' }),
  ])
  expect(tasksOf(messages, 2).map((task) => task.key).sort()).toEqual([
    'github:acme/edge#1',
    'github:acme/edge#2',
    'github:acme/edge#3',
    'github:acme/edge#4',
    'github:acme/edge#5',
  ])
  expect(messages.find((message) => message.id === 3)?.result.task).toMatchObject({ key: 'github:acme/edge#1' })
})

test('the effective set is the repos when there are some, and the origin only when there are none', async () => {
  await run([initialize({ board: board('acme/hidden', ['acme/edge']) })])
  expect(fake.requests.map((r) => r.path).filter((p) => p.startsWith('/repos/'))).toEqual(['/repos/acme/edge'])
  fake.requests.length = 0
  await run([initialize({ board: board('acme/hidden') })])
  expect(fake.requests.map((r) => r.path)).toEqual(['/repos/acme/hidden'])
})

test('the token is read with --user when an account is set, and without it when none is', async () => {
  await run([initialize({ board: board('acme/edge'), config: { account: 'hubot' } })])
  await run([initialize({ board: board('acme/edge'), config: {} })])
  expect(gh.calls()).toEqual(['auth token --user hubot', 'auth token'])
  expect(fake.requests[0]?.headers.authorization).toBe(`Bearer ${FAKE_TOKEN}`)
})

test('an apiUrl that is not api.github.com or a loopback address makes initialize fail with the reason', async () => {
  const { messages } = await run([initialize({ config: { apiUrl: 'https://example.com' } }), request(2, 'list')])
  expect(messages[0]).toMatchObject({ id: 1, error: { code: -32603 } })
  expect(messages[0]?.error.message).toContain('apiUrl')
  expect(gh.calls()).toEqual([])
})

test('the default apiUrl is api.github.com, which is accepted', async () => {
  const { messages } = await run([request(1, 'initialize', { config: {}, root: folder, board: board(null) })])
  expect(messages[0]?.result.scope).toBe('global')
})

test('a signed-out gh on an origin-only board sends a quiet stale notice with cause auth', async () => {
  gh.setMode('expired')
  const { messages } = await run([initialize({ board: board('acme/edge') }), watch, request(2, 'list')])
  expect(messages[0]).toMatchObject({ id: 1, result: { scope: 'global' } })
  const [notice] = notices(messages)
  expect(notice?.params).toMatchObject({ cause: 'auth', quiet: true })
  expect(notice?.params.reason).toContain('run `gh auth login`')
  expect(notices(messages)).toHaveLength(1)
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  expect(fake.requests).toEqual([])
})

test('the stale notice is written before the list error, with no watch sent first, as the host asks', async () => {
  gh.setMode('expired')
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'list')])
  const at = (predicate: (message: (typeof messages)[number]) => boolean): number => messages.findIndex(predicate)
  const notice = at((message) => message.method === 'source.stale')
  const answer = at((message) => message.id === 2)
  expect(notice).toBeGreaterThan(0)
  expect(answer).toBe(notice + 1)
  expect(messages[notice]?.params).toMatchObject({ cause: 'auth', quiet: true })
  expect(messages[answer]).toMatchObject({ error: { code: -32603 } })
})

test('a signed-out gh with repos named sends a stale notice that is not quiet', async () => {
  gh.setMode('expired')
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch])
  const [notice] = notices(messages)
  expect(notice?.params.cause).toBe('auth')
  expect(notice?.params.quiet).toBeFalsy()
})

test('an unknown account is stale with cause auth, and names the account', async () => {
  const { messages } = await run([
    initialize({ board: board(null, ['acme/edge']), config: { account: 'nobody' } }),
    watch,
  ])
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'auth', reason: expect.stringContaining('nobody') })
})

test('a gh that is not installed is stale with cause auth and the install words', async () => {
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch], '/usr/bin:/bin')
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'auth', reason: expect.stringContaining('install `gh`') })
})

test('the stale notice comes once, after the watch answer', async () => {
  gh.setMode('expired')
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch])
  const answer = messages.findIndex((message) => message.id === 9)
  const notice = messages.findIndex((message) => message.method === 'source.stale')
  expect(answer).toBeGreaterThan(-1)
  expect(notice).toBeGreaterThan(answer)
  expect(notices(messages)).toHaveLength(1)
})

test('a new process after the person signs in again has no stale notice and answers', async () => {
  gh.setMode('expired')
  const first = await run([initialize({ board: board(null, ['acme/edge']) }), watch, request(2, 'list')])
  expect(first.messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  gh.setMode('ok')
  const again = await run([initialize({ board: board(null, ['acme/edge']) }), watch, request(2, 'list')])
  expect(notices(again.messages)).toEqual([])
  expect(tasksOf(again.messages, 2)).toHaveLength(5)
})

test('a classic token with the repo scope passes on a private repo', async () => {
  fake.scopes = 'repo, read:org'
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.map((r) => r.path)).toEqual(['/repos/acme/hidden'])
})

const GONE_WORDS =
  'acme/gone was not found: it may be renamed or deleted, or the token needs Issues: read and write on acme/gone'

/** The private repository's answer to a classic token without `repo`: 404 with the token's scopes in the header. */
test.each([
  ['read:org', 'read:org'],
  ['no scopes at all', ''],
])('a classic token with %s on a private repo is stale with cause auth and the fix', async (_name, scopes) => {
  fake.scopes = scopes
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch, request(2, 'list')])
  const [notice] = notices(messages)
  expect(notice?.params).toMatchObject({
    cause: 'auth',
    reason: expect.stringContaining('gh auth refresh -s repo'),
  })
  expect(notice?.params.reason).toContain('`repo` scope')
  expect(notice?.params.reason).toContain('acme/hidden')
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  // The check, and the list's check again: nothing under the repository is asked for.
  expect(new Set(fake.requests.map((r) => r.path))).toEqual(new Set(['/repos/acme/hidden']))
})

test('the fake answers a private repo to a classic token without repo as 404 with the scopes header', async () => {
  fake.scopes = 'read:org'
  const answer = await fetch(`${fake.url}/repos/acme/hidden`, { headers: { authorization: `Bearer ${FAKE_TOKEN}` } })
  expect(answer.status).toBe(404)
  expect(answer.headers.get('x-oauth-scopes')).toBe('read:org')
})

test('a classic token without repo, on a repo that is not there, says it may be missing or private', async () => {
  fake.scopes = 'read:org'
  const { messages } = await run([initialize({ board: board(null, ['acme/gone']) }), watch])
  const [notice] = notices(messages)
  expect(notice?.params.cause).toBe('auth')
  expect(notice?.params.reason).toContain('acme/gone')
  expect(notice?.params.reason).toContain('not found')
  expect(notice?.params.reason).toContain('private')
  expect(notice?.params.reason).toContain('gh auth refresh -s repo')
})

test('a classic token with the repo scope that gets 404 is stale with cause missing, as before', async () => {
  fake.scopes = 'repo, read:org'
  const { messages } = await run([initialize({ board: board(null, ['acme/gone']) }), watch])
  expect(notices(messages)[0]?.params).toMatchObject({
    cause: 'missing',
    reason: GONE_WORDS,
  })
})

test('a fine-grained token (no scopes header) that gets 404 is stale with cause missing, as before', async () => {
  fake.scopes = null
  const { messages } = await run([initialize({ board: board(null, ['acme/gone']) }), watch])
  expect(notices(messages)[0]?.params).toMatchObject({
    cause: 'missing',
    reason: GONE_WORDS,
  })
})

test('a classic token without the repo scope passes on a public repo', async () => {
  fake.scopes = ''
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch])
  expect(notices(messages)).toEqual([])
})

test('a fine-grained token (no scopes header) is judged by the issues list, and passes', async () => {
  fake.scopes = null
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.map((r) => r.path)).toEqual(['/repos/acme/hidden', '/repos/acme/hidden/issues?per_page=1'])
})

test('a fine-grained token that gets 404 on the issues names the permission it needs', async () => {
  fake.scopes = null
  fake.repos.get('acme/hidden')!.issuesStatus = 404
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch])
  expect(notices(messages)[0]?.params).toMatchObject({
    cause: 'auth',
    reason: expect.stringContaining('the token needs Issues: read and write on acme/hidden'),
  })
})

test('a fine-grained token that gets 403 on the issues names the permission it needs', async () => {
  fake.scopes = null
  fake.repos.get('acme/hidden')!.issuesStatus = 403
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch])
  expect(notices(messages)[0]?.params.reason).toContain('the token needs Issues: read and write on acme/hidden')
})

test('a repo that is gone is stale with cause missing', async () => {
  const { messages } = await run([initialize({ board: board(null, ['acme/gone']) }), watch])
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'missing', reason: expect.stringContaining('acme/gone') })
})

test('a server that rejects the token is stale with cause auth', async () => {
  fake.failWith = { status: 401 }
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch])
  expect(notices(messages)[0]?.params).toMatchObject({
    cause: 'auth',
    reason: expect.stringContaining('gh auth login'),
  })
})

test('a rate limit is stale with cause rate_limit', async () => {
  fake.failWith = { status: 403, rateLimited: true }
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch])
  expect(notices(messages)[0]?.params.cause).toBe('rate_limit')
})

test('a server that is not there is stale with cause network', async () => {
  const url = fake.url
  await fake.close()
  const { messages } = await run([
    request(1, 'initialize', { config: { apiUrl: url }, root: folder, board: board(null, ['acme/edge']) }),
    watch,
  ])
  expect(notices(messages)[0]?.params.cause).toBe('network')
  fake = await startFakeGithub()
})

test('a name that is not owner/repo never reaches a URL', async () => {
  const { messages } = await run([initialize({ board: board('../../x'), config: {} }), request(2, 'list'), watch])
  expect(messages[1]).toMatchObject({ result: { tasks: [] } })
  expect(notices(messages)).toEqual([])
  expect(gh.calls()).toEqual([])
  expect(fake.requests).toEqual([])
})

test('apply is an error until the write item', async () => {
  const { messages } = await run([initialize(), request(2, 'apply', { id: 'acme/edge#1', op: 'comment', args: {} })])
  expect(messages[1]).toMatchObject({ id: 2, error: { code: -32603 } })
})

test('a token the fake gh would print in its error never appears in the provider output', async () => {
  gh.setMode('leaky')
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), watch, request(2, 'list')])
  expect(JSON.stringify(messages)).not.toContain(FAKE_TOKEN)
  expect(notices(messages)[0]?.params.cause).toBe('auth')
})

const issuePaths = (repo: string): string[] =>
  fake.requests.map((r) => r.path).filter((path) => path.startsWith(`/repos/${repo}/issues`))

test('list reads open issues then closed ones, 100 to a page, and follows the pages', async () => {
  fake.maxPerPage = 2
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'list')])
  expect(tasksOf(messages, 2)).toHaveLength(5)
  const [first, second, third, closed] = issuePaths('acme/edge')
  expect(first).toBe('/repos/acme/edge/issues?state=open&sort=updated&direction=desc&per_page=100')
  expect(second).toBe(`${first}&page=2`)
  expect(third).toBe(`${first}&page=3`)
  expect(closed).toMatch(/^\/repos\/acme\/edge\/issues\?state=closed&since=[0-9T%A-F-]+Z&per_page=100$/i)
  expect(issuePaths('acme/edge')).toHaveLength(4)
})

test('the closed window is closedDays (30 by default): the fake filters by since, the pack by closed_at', async () => {
  const issues = [
    issueOf('acme/edge', 6, { updated_at: ago(1) }),
    issueOf('acme/edge', 5, { state: 'closed', closed_at: ago(5), updated_at: ago(5) }),
    // Closed long ago, then a comment made it recently updated: `since` lets it through, closed_at drops it.
    issueOf('acme/edge', 4, { state: 'closed', closed_at: ago(40), updated_at: ago(2) }),
    issueOf('acme/edge', 3, { state: 'closed', closed_at: ago(35), updated_at: ago(35) }),
    issueOf('acme/edge', 2, { state: 'closed', state_reason: 'not_planned', closed_at: ago(20), updated_at: ago(20) }),
  ]
  fake.repos.set('acme/edge', publicRepo(issues))
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'list')])
  const tasks = tasksOf(messages, 2)
  expect(tasks.map((task) => [task.id, task.state.status])).toEqual([
    ['acme/edge#6', 'open'],
    ['acme/edge#5', 'closed'],
    ['acme/edge#2', 'not_planned'],
  ].sort((a, b) => String(a[0]).localeCompare(String(b[0]))).reverse())
  const since = /since=([^&]+)/.exec(issuePaths('acme/edge').find((path) => path.includes('state=closed')) ?? '')?.[1]
  const sent = Date.parse(decodeURIComponent(since ?? ''))
  expect(Math.abs(sent - (Date.now() - 30 * DAY))).toBeLessThan(60_000)
})

test('closedDays in the config moves the window', async () => {
  const issues = [
    issueOf('acme/edge', 2, { state: 'closed', closed_at: ago(10), updated_at: ago(10) }),
    issueOf('acme/edge', 1, { state: 'closed', closed_at: ago(2), updated_at: ago(2) }),
  ]
  fake.repos.set('acme/edge', publicRepo(issues))
  const { messages } = await run([
    initialize({ board: board('acme/edge'), config: { closedDays: 3 } }),
    request(2, 'list'),
  ])
  expect(tasksOf(messages, 2).map((task) => task.id)).toEqual(['acme/edge#1'])
})

test('a task carries provenance, fields, labels, owners and version; a pull request is read-only', async () => {
  const raw = pullOf('acme/edge', 2, { author_association: 'MEMBER' })
  fake.repos.set('acme/edge', publicRepo([raw, issueOf('acme/edge', 1)]))
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'list')])
  const [pull, issue] = tasksOf(messages, 2)
  expect(pull).toMatchObject({
    kind: 'pull-request',
    provenance: { author: 'octocat', association: 'MEMBER' },
    fields: { launchable: false, launch_reason: 'A pull request is read-only here' },
  })
  expect(issue).toMatchObject({ kind: 'issue', fields: { repo: 'acme/edge', number: 1, launchable: true } })
  expect(issue?.version).toMatch(/^\d{4}-\d\d-\d\dT/)
})

test('two repos are read, the board origin is launchable and the other repo says where to launch', async () => {
  fake.repos.set('acme/mobile', publicRepo([issueOf('acme/mobile', 9)]))
  const { messages } = await run([
    initialize({ board: board('acme/edge', ['acme/edge', 'acme/mobile']) }),
    request(2, 'list'),
  ])
  const mobile = tasksOf(messages, 2).find((task) => task.id === 'acme/mobile#9')
  expect(mobile?.fields).toMatchObject({
    launchable: false,
    launch_reason: 'No board here for acme/mobile: launch from a board in that repository',
  })
  // Of the five in acme/edge, #3 is a pull request, which is never launchable.
  expect(tasksOf(messages, 2).filter((task) => task.fields.launchable)).toHaveLength(4)
})

test('a repo named twice with different case is read once, and the origin matches without case', async () => {
  const { messages } = await run([
    initialize({ board: board('ACME/Edge', ['acme/edge', 'Acme/EDGE']) }),
    request(2, 'list'),
  ])
  expect(tasksOf(messages, 2)).toHaveLength(5)
  expect(issuePaths('acme/edge').filter((path) => path.includes('state=open'))).toHaveLength(1)
  expect(tasksOf(messages, 2).every((task) => task.fields.launchable === (task.kind === 'issue'))).toBe(true)
})

test('a board with no origin on GitHub launches nothing, and says why', async () => {
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), request(2, 'list')])
  const issue = tasksOf(messages, 2).find((task) => task.kind === 'issue')
  expect(issue?.fields).toMatchObject({ launchable: false })
  expect(issue?.fields.launch_reason).toContain('no GitHub origin')
})

test('get answers the task of an id, the same one list gives', async () => {
  const { messages } = await run([
    initialize({ board: board('acme/edge') }),
    request(2, 'list'),
    request(3, 'get', { id: 'acme/edge#4' }),
  ])
  const listed = tasksOf(messages, 2).find((task) => task.id === 'acme/edge#4')
  expect(messages.find((message) => message.id === 3)?.result.task).toEqual(listed)
  expect(issuePaths('acme/edge').at(-1)).toBe('/repos/acme/edge/issues/4')
})

test('get of a closed issue outside the window still answers it', async () => {
  const old = issueOf('acme/edge', 8, { state: 'closed', closed_at: ago(90), updated_at: ago(90) })
  fake.repos.set('acme/edge', publicRepo([old]))
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'get', { id: 'acme/edge#8' })])
  expect(messages.find((message) => message.id === 2)?.result.task).toMatchObject({
    id: 'acme/edge#8',
    state: { status: 'closed', category: 'done' },
  })
})

test.each([
  ['not found', 404],
  ['gone', 410],
  ['moved', 301],
] as const)('get of an issue that is %s (%i) answers none, and a redirect is not followed', async (_name, status) => {
  fake.repos.get('acme/edge')!.answers = { 3: status }
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'get', { id: 'acme/edge#3' })])
  expect(messages.find((message) => message.id === 2)).toEqual({ jsonrpc: '2.0', id: 2, result: {} })
  expect(notices(messages)).toEqual([])
  expect(fake.requests.some((r) => r.path.startsWith('/repositories/'))).toBe(false)
})

test('get of a number the repo does not have answers none', async () => {
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'get', { id: 'acme/edge#99' })])
  expect(messages.find((message) => message.id === 2)).toEqual({ jsonrpc: '2.0', id: 2, result: {} })
})

test('get of an id whose repo is not in the set answers none and asks GitHub nothing', async () => {
  fake.repos.set('acme/mobile', publicRepo([issueOf('acme/mobile', 9)]))
  const asked = request(2, 'get', { id: 'acme/mobile#9' })
  const { messages } = await run([initialize({ board: board('acme/edge') }), asked])
  expect(messages.find((message) => message.id === 2)).toEqual({ jsonrpc: '2.0', id: 2, result: {} })
  expect(issuePaths('acme/mobile')).toEqual([])
})

test('get finds the repo without case, and the task keeps the case GitHub sent', async () => {
  fake.repos.set('Acme/Edge', publicRepo([issueOf('Acme/Edge', 7)]))
  fake.repos.delete('acme/edge')
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'get', { id: 'ACME/EDGE#7' })])
  expect(messages.find((message) => message.id === 2)?.result.task).toMatchObject({
    key: 'github:Acme/Edge#7',
    fields: { launchable: true },
  })
})

const manyOpen = (count: number) =>
  Array.from({ length: count }, (_, index) => issueOf('acme/edge', count - index, { updated_at: ago(1) }))

test('a repo of exactly 1000 open issues lists whole', async () => {
  fake.repos.set('acme/edge', publicRepo(manyOpen(1000)))
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'list')])
  expect(tasksOf(messages, 2)).toHaveLength(1000)
  expect(notices(messages)).toEqual([])
})

test('over 1000 open issues the list fails with a quiet notice written first, and sends no short list', async () => {
  fake.repos.set('acme/edge', publicRepo(manyOpen(1001)))
  const { messages } = await run([initialize({ board: board('acme/edge') }), request(2, 'list')])
  const notice = messages.findIndex((message) => message.method === 'source.stale')
  const answer = messages.findIndex((message) => message.id === 2)
  expect(answer).toBe(notice + 1)
  expect(messages[notice]?.params).toMatchObject({ cause: 'other', quiet: true })
  expect(messages[notice]?.params.reason).toContain('acme/edge')
  expect(messages[notice]?.params.reason).toContain('1000')
  expect(messages[answer]).toMatchObject({ error: { code: -32603 } })
  expect(messages[answer]?.result).toBeUndefined()
})

test('over 1000 closed issues in the window says to lower closedDays, and a named repo is not quiet', async () => {
  const closed = Array.from({ length: 1001 }, (_, index) =>
    issueOf('acme/edge', 1001 - index, { state: 'closed', closed_at: ago(1), updated_at: ago(1) }),
  )
  fake.repos.set('acme/edge', publicRepo(closed))
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), request(2, 'list')])
  const [notice] = notices(messages)
  expect(notice?.params).toMatchObject({ cause: 'other', reason: expect.stringContaining('closedDays') })
  expect(notice?.params.quiet).toBeFalsy()
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
})

test('a repo whose issues cannot be read fails the whole list, though the other repo is fine', async () => {
  fake.repos.set('acme/mobile', { ...publicRepo([issueOf('acme/mobile', 9)]), issuesStatus: 404 })
  const { messages } = await run([initialize({ board: board(null, ['acme/edge', 'acme/mobile']) }), request(2, 'list')])
  expect(tasksOf(messages, 2)).toEqual([])
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  const reason = expect.stringContaining('acme/mobile')
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'missing', reason })
})

test('a 403 on the issues of one repo is cause auth and names the permission', async () => {
  fake.repos.set('acme/mobile', { ...publicRepo([issueOf('acme/mobile', 9)]), issuesStatus: 403 })
  const { messages } = await run([initialize({ board: board(null, ['acme/edge', 'acme/mobile']) }), request(2, 'list')])
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'auth', reason: expect.stringContaining('Issues') })
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
})

test('at zero requests left the list fails with rate_limit and the reset time, before it asks again', async () => {
  fake.remaining = 0
  const { messages } = await run([initialize({ board: board(null, ['acme/edge']) }), request(2, 'list')])
  expect(notices(messages)[0]?.params).toMatchObject({
    cause: 'rate_limit',
    reason: expect.stringContaining('2030-01-01T00:00:00.000Z'),
  })
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  expect(issuePaths('acme/edge')).toEqual([])
})

/** Waits for `done` to hold, up to `ms`; the failure names `what`. */
async function until(done: () => boolean, what: string, ms = 10_000): Promise<void> {
  const deadline = Date.now() + ms
  while (!done()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`)
    await new Promise((resolve) => setTimeout(resolve, 25))
  }
}

test('watch with pollSeconds 1 tells an edit, keeps its time in the data folder, and ends with stdin', async () => {
  const data = join(folder, 'pack-data')
  const repo = publicRepo([issueOf('acme/edge', 1, { updated_at: ago(2) })])
  fake.repos.set('acme/edge', repo)
  const child = spawn(process.execPath, [main], {
    cwd: folder,
    env: { PATH: `${gh.bin}:/usr/bin:/bin`, HOME: folder, COLLIDE_PACK_DATA: data },
    stdio: ['pipe', 'pipe', 'pipe'],
  })
  let stdout = ''
  child.stdout.setEncoding('utf8').on('data', (chunk: string) => (stdout += chunk))
  child.stderr.resume()
  const exited = new Promise<number | null>((resolve) => child.on('close', resolve))
  const messages = (): Message[] =>
    stdout.split('\n').filter((line) => line !== '').map((line) => JSON.parse(line) as Message)
  try {
    const config = { apiUrl: fake.url, pollSeconds: 1, reconcileSeconds: 3600 }
    const params = { config, root: folder, board: board(null, ['acme/edge']) }
    child.stdin.write(`${JSON.stringify(request(1, 'initialize', params))}\n`)
    child.stdin.write(`${JSON.stringify(request(2, 'list'))}\n`)
    child.stdin.write(`${JSON.stringify(watch)}\n`)
    await until(() => messages().some((message) => message.id === 9), 'the answer to watch')
    repo.issues = repo.issues.map((issue) => ({ ...issue, title: 'Renamed', updated_at: ago(0) }))
    await until(() => messages().some((message) => message.method === 'task.changed'), 'a task.changed')
    const changed = messages().find((message) => message.method === 'task.changed')
    expect(changed?.params).toMatchObject({
      key: 'github:acme/edge#1',
      cause: 'remote',
      diff: { title: { from: 'Issue 1', to: 'Renamed' } },
    })
    expect(changed?.params.actor).toBeUndefined()
    expect(Number(readFileSync(join(data, 'last-reconcile'), 'utf8'))).toBeGreaterThan(0)
    // The loop's timers do not keep the process alive: closing stdin ends it.
    child.stdin.end()
    const code = await Promise.race([
      exited,
      new Promise<string>((resolve) => setTimeout(() => resolve('still running 10 s after stdin closed'), 10_000)),
    ])
    expect(code).toBe(0)
  } finally {
    child.kill('SIGKILL')
  }
}, 40_000)

// Stage 6c: a board that names projects. `initialize` checks the token for Projects and finds each project and its
// Status field. The GraphQL shapes behind the fake are inferred, to be checked in the owner's live run.

const ORG = { owner: 'acme', number: 3 }
const USER = { owner: 'octocat', number: 1 }
const StaleCauses = ['auth', 'missing', 'rate_limit', 'network', 'other']

/** The fake's owners: the organisation `acme` (project 3), the user `octocat` (project 1), and a token that reads. */
function seedProjects(scopes: string | null = 'repo, project') {
  fake.scopes = scopes
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  fake.owners.set('octocat', projectOwner('user', { 1: projectOf(fixture('project-user')) }))
}

const projectBoard = (projects: object[], rest: object = {}) => ({ origin: null, repos: [], projects, ...rest })

const lookups = () => fake.graphqlCalls('ProjectLookup')

/** The one stale notice of a run: its params. */
async function staleOf(board: object, config: object = {}): Promise<Record<string, any>> {
  const { messages } = await run([initialize({ board, config }), watch])
  expect(notices(messages)).toHaveLength(1)
  const { cause } = notices(messages)[0]?.params ?? {}
  expect(StaleCauses).toContain(cause)
  return notices(messages)[0]?.params
}

test('a board that names a project is checked for it: one lookup, and no notice when it passes', async () => {
  seedProjects()
  const { messages } = await run([initialize({ board: projectBoard([ORG]) }), watch])
  expect(notices(messages)).toEqual([])
  expect(lookups().map((call) => call.variables)).toEqual([{ owner: 'acme', number: 3, field: 'Status' }])
})

test('a classic token with repo and no project is stale with cause auth, and the reason has the fix', async () => {
  seedProjects('repo')
  const params = await staleOf(projectBoard([ORG]))
  expect(params.cause).toBe('auth')
  expect(params.reason).toContain('`project` scope')
  expect(params.reason).toContain('run `gh auth refresh -s project`')
  expect(params.reason).toContain('acme/projects/3')
})

test('the same token with the project scope passes', async () => {
  seedProjects('repo, project')
  const { messages } = await run([initialize({ board: projectBoard([ORG]) }), watch])
  expect(notices(messages)).toEqual([])
})

test('a classic token with only read:project is stale, until the live run says it reads (inferred)', async () => {
  seedProjects('read:project')
  const params = await staleOf(projectBoard([ORG]))
  expect(params).toMatchObject({ cause: 'auth', reason: expect.stringContaining('gh auth refresh -s project') })
})

test('a project the fake does not know is stale with cause missing, in words that say both', async () => {
  seedProjects()
  const params = await staleOf(projectBoard([{ owner: 'acme', number: 99 }]))
  expect(params.cause).toBe('missing')
  expect(params.reason).toContain('acme/projects/99 was not found')
  expect(params.reason).toContain('not there')
  expect(params.reason).toContain('cannot see')
})

test('an owner the fake does not know is stale with cause missing', async () => {
  seedProjects()
  const params = await staleOf(projectBoard([{ owner: 'nobody', number: 1 }]))
  expect(params).toMatchObject({ cause: 'missing', reason: expect.stringContaining('nobody/projects/1') })
})

test('a project with no Status field is stale with cause other, and names the field', async () => {
  seedProjects()
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({ fields: { nodes: [textField('Title')] } }) }))
  const params = await staleOf(projectBoard([ORG]))
  expect(params.cause).toBe('other')
  expect(params.reason).toContain('acme/projects/3')
  expect(params.reason).toContain('"Status"')
})

test('a Status field that is a text field is stale with cause other, and names the field', async () => {
  seedProjects()
  const fields = { nodes: [textField('Status')] }
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({ fields }) }))
  const params = await staleOf(projectBoard([ORG]))
  expect(params.cause).toBe('other')
  expect(params.reason).toContain('"Status"')
  expect(params.reason).toContain('single-select')
})

test('a custom status_field is looked up by its name, and a project that has only Status then lacks it', async () => {
  seedProjects()
  const stage = { __typename: 'ProjectV2SingleSelectField', id: 'PVTSSF_stage', name: 'Stage', options: [] }
  const fields = { nodes: [textField('Status'), stage] }
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({ fields }) }))
  const mapped = { status_mapping: { status_field: 'Stage' } }
  const { messages } = await run([initialize({ board: projectBoard([ORG], mapped) }), watch])
  expect(notices(messages)).toEqual([])
  expect(lookups().map((call) => (call.variables as { field: string }).field)).toEqual(['Stage'])
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  const params = await staleOf(projectBoard([ORG], mapped))
  expect(params).toMatchObject({ cause: 'other', reason: expect.stringContaining('"Stage"') })
})

test('a user project and an organisation project both resolve', async () => {
  seedProjects()
  const { messages } = await run([initialize({ board: projectBoard([ORG, USER]) }), watch])
  expect(notices(messages)).toEqual([])
  expect(lookups().map((call) => (call.variables as { owner: string }).owner)).toEqual(['acme', 'octocat'])
})

test('a board with projects and no repos reads no repository and does not add the origin', async () => {
  seedProjects()
  const { messages } = await run([initialize({ board: projectBoard([ORG], { origin: 'acme/edge' }) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.filter((r) => r.path.startsWith('/repos/'))).toEqual([])
  expect(lookups()).toHaveLength(1)
})

test('a board with repos and projects checks the repos first, then the projects', async () => {
  seedProjects()
  const board = projectBoard([ORG], { origin: 'acme/hidden', repos: ['acme/edge'] })
  const { messages } = await run([initialize({ board }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.map((r) => r.path)).toEqual(['/repos/acme/edge', '/graphql'])
})

test('a repo that fails is told before a project is looked at', async () => {
  seedProjects()
  const board = projectBoard([ORG], { repos: ['acme/gone'] })
  const params = await staleOf(board)
  expect(params).toMatchObject({ cause: 'missing', reason: expect.stringContaining('acme/gone') })
  expect(lookups()).toEqual([])
})

test('a board with neither repos nor projects checks nothing, and an origin alone is checked as before', async () => {
  const { messages } = await run([initialize({ board: projectBoard([]) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests).toEqual([])
  await run([initialize({ board: projectBoard([], { origin: 'acme/edge' }) })])
  expect(fake.requests.map((r) => r.path)).toEqual(['/repos/acme/edge'])
})

test('one project that fails makes the whole source stale, and names it', async () => {
  seedProjects()
  const params = await staleOf(projectBoard([ORG, { owner: 'octocat', number: 7 }]))
  expect(params).toMatchObject({ cause: 'missing', reason: expect.stringContaining('octocat/projects/7') })
  expect(lookups()).toHaveLength(2)
})

test('the scopes come from the first GraphQL answer: GET /user is not asked', async () => {
  seedProjects()
  await run([initialize({ board: projectBoard([ORG, USER]) })])
  expect(fake.requests.filter((r) => r.path === '/user')).toEqual([])
})

test('with no scopes on the GraphQL answer, one GET /user supplies them, once for all the projects', async () => {
  seedProjects('repo')
  fake.graphqlSendsScopes = false
  const params = await staleOf(projectBoard([ORG, USER]))
  expect(params).toMatchObject({ cause: 'auth', reason: expect.stringContaining('gh auth refresh -s project') })
  expect(fake.requests.filter((r) => r.path === '/user')).toHaveLength(1)
  fake.requests.length = 0
  seedProjects('repo, project')
  fake.graphqlSendsScopes = false
  const { messages } = await run([initialize({ board: projectBoard([ORG, USER]) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.filter((r) => r.path === '/user')).toHaveLength(1)
})

test('a fine-grained token that reads the project passes, with one GET /user for its missing scopes', async () => {
  seedProjects(null)
  const { messages } = await run([initialize({ board: projectBoard([ORG, USER]) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.filter((r) => r.path === '/user')).toHaveLength(1)
})

test('a fine-grained token refused a project says it needs access, and names no classic scope', async () => {
  seedProjects(null)
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({}, true) }))
  const params = await staleOf(projectBoard([ORG]))
  expect(params.cause).toBe('auth')
  expect(params.reason).toContain('the token needs access to the project acme/projects/3')
  expect(params.reason).not.toContain('gh auth refresh')
  expect(params.reason).not.toContain('scope')
})

test('a classic token with project that GitHub refuses the project for says so, with what GitHub said', async () => {
  seedProjects('repo, project')
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({}, true) }))
  const params = await staleOf(projectBoard([ORG]))
  expect(params.cause).toBe('auth')
  expect(params.reason).toContain('acme/projects/3')
  expect(params.reason).toContain('Resource not accessible')
})

test('a server that rejects the token, and a used-up rate limit, are the causes of the repo pass', async () => {
  seedProjects()
  fake.failWith = { status: 401 }
  expect(await staleOf(projectBoard([ORG]))).toMatchObject({
    cause: 'auth',
    reason: expect.stringContaining('gh auth login'),
  })
  fake.failWith = { status: 403, rateLimited: true }
  expect((await staleOf(projectBoard([ORG]))).cause).toBe('rate_limit')
})

test('a GraphQL answer with errors of a kind nobody knows is stale with cause other, with what it said', async () => {
  seedProjects()
  fake.operations.ProjectLookup = () => ({ data: { user: null, organization: null }, errors: [{ message: 'boom' }] })
  const params = await staleOf(projectBoard([ORG]))
  expect(params.cause).toBe('other')
  expect(params.reason).toContain('acme/projects/3')
  expect(params.reason).toContain('boom')
})

test('the token is in no reason, whatever the failure', async () => {
  seedProjects('repo')
  const params = await staleOf(projectBoard([ORG]))
  expect(JSON.stringify(params)).not.toContain(FAKE_TOKEN)
  expect(JSON.stringify(fake.graphqlCalls().map((call) => call.variables))).not.toContain(FAKE_TOKEN)
})

test('a stale Projects-only board says why first, then refuses list, instead of answering empty', async () => {
  seedProjects('repo')
  const { messages } = await run([initialize({ board: projectBoard([ORG]) }), request(2, 'list')])
  const notice = messages.findIndex((message) => message.method === 'source.stale')
  const answer = messages.findIndex((message) => message.id === 2)
  expect(messages[notice]?.params).toMatchObject({
    cause: 'auth',
    reason: expect.stringContaining('refresh -s project'),
  })
  expect(messages[answer]).toMatchObject({ error: { code: -32603 } })
  expect(answer).toBe(notice + 1)
})

test('a Projects-only board that passes reads no repository: its tasks are the items of the project', async () => {
  seedProjects()
  const { messages } = await run([initialize({ board: projectBoard([ORG]) }), request(2, 'list')])
  const keys = tasksOf(messages, 2).map((task) => task.key)
  expect(keys).toEqual(['github:acme/edge#1', 'github:acme/projects/3/draft/PVTI_item02'])
  expect(fake.requests.filter((r) => r.path.startsWith('/repos/'))).toEqual([])
})

// Stage 6c: the Status options are the source's statuses. What the pack declares in `initialize` is built per board,
// after the check. The GraphQL shapes behind the fake are inferred, to be checked in the owner's live run.

/** A project whose status field has exactly these options. */
const projectWith = (...names: string[]) => {
  const status = {
    __typename: 'ProjectV2SingleSelectField',
    id: 'PVTSSF_x',
    name: 'Status',
    options: names.map((name, index) => ({ id: `opt_${index}`, name })),
  }
  return projectOf({ fields: { nodes: [textField('Title'), status] } })
}

const STAGE_FIVE = [
  { name: 'open', category: 'ready' },
  { name: 'closed', category: 'done' },
  { name: 'not_planned', category: 'dropped' },
]
const NO_STATUS = { name: 'No status', category: 'backlog' }
const unmapped = (name: string) => ({ name, category: 'backlog', unmapped: true })
const categories = (mapped: Record<string, string[]>) => ({ status_mapping: { categories: mapped } })

/** The `initialize` result of a run over `board`. */
async function declared(board: object): Promise<Record<string, any>> {
  const { messages } = await run([initialize({ board })])
  return messages[0]?.result
}

const statusNames = (result: Record<string, any>, kind?: string): string[] =>
  (kind === undefined ? result.statuses : result.kinds.find((k: { name: string }) => k.name === kind).statuses).map(
    (status: { name: string }) => status.name,
  )

test('a project of Todo, In Progress and Done with a mapping for each declares them in those categories', async () => {
  seedProjects()
  const mapped = categories({ ready: ['Todo'], active: ['In Progress'], done: ['Done'] })
  const result = await declared(projectBoard([ORG], mapped))
  expect(result.statuses).toEqual([
    ...STAGE_FIVE,
    { name: 'Todo', category: 'ready' },
    { name: 'In Progress', category: 'active' },
    { name: 'Done', category: 'done' },
    NO_STATUS,
  ])
  expect(result.statuses.filter((status: { unmapped?: boolean }) => status.unmapped)).toEqual([])
})

test('with the mapping omitted, every option is declared in backlog and marked unmapped', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG]))
  expect(result.statuses).toEqual([
    ...STAGE_FIVE,
    unmapped('Todo'),
    unmapped('In Progress'),
    unmapped('Done'),
    NO_STATUS,
  ])
})

test('a mapping with no categories, and one for another status field, leave every option unmapped', async () => {
  seedProjects()
  const none = await declared(projectBoard([ORG], { status_mapping: {} }))
  expect(none.statuses.slice(3, 6)).toEqual([unmapped('Todo'), unmapped('In Progress'), unmapped('Done')])
  const empty = await declared(projectBoard([ORG], categories({})))
  expect(empty.statuses.slice(3, 6)).toEqual([unmapped('Todo'), unmapped('In Progress'), unmapped('Done')])
})

test('an option the mapping does not list is unmapped, and the others keep their categories', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG], categories({ done: ['Done'] })))
  expect(result.statuses.slice(3)).toEqual([
    unmapped('Todo'),
    unmapped('In Progress'),
    { name: 'Done', category: 'done' },
    NO_STATUS,
  ])
})

test('names are compared exactly: a mapping for `todo` does not map the option `Todo`', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG], categories({ ready: ['todo'] })))
  expect(result.statuses[3]).toEqual(unmapped('Todo'))
  expect(statusNames(result)).not.toContain('todo')
})

test('the options are declared in the project order, whatever order the mapping lists them in', async () => {
  seedProjects()
  const mapped = categories({ done: ['Done'], ready: ['In Progress', 'Todo'] })
  const result = await declared(projectBoard([ORG], mapped))
  expect(statusNames(result)).toEqual(['open', 'closed', 'not_planned', 'Todo', 'In Progress', 'Done', 'No status'])
})

test('a mapping of Done and Shipped over a project that has only Done declares Done, and not Shipped', async () => {
  seedProjects()
  fake.owners.set('acme', projectOwner('organization', { 3: projectWith('Done') }))
  const result = await declared(projectBoard([ORG], categories({ done: ['Done', 'Shipped'] })))
  expect(result.statuses).toEqual([...STAGE_FIVE, { name: 'Done', category: 'done' }, NO_STATUS])
})

test('a stale source declares the Stage 5 three and every status the mapping lists', async () => {
  seedProjects('repo')
  const mapped = categories({ ready: ['Todo'], done: ['Done', 'Shipped'], dropped: ['open', 'Won\'t do'] })
  const result = await declared(projectBoard([ORG], mapped))
  expect(result.statuses).toEqual([
    ...STAGE_FIVE,
    { name: 'Todo', category: 'ready' },
    { name: 'Done', category: 'done' },
    { name: 'Shipped', category: 'done' },
    { name: 'Won\'t do', category: 'dropped' },
    NO_STATUS,
  ])
})

test('a stale source with no mapping declares the Stage 5 three and No status, and no unmapped status', async () => {
  seedProjects('repo')
  const result = await declared(projectBoard([ORG]))
  expect(result.statuses).toEqual([...STAGE_FIVE, NO_STATUS])
})

test('two projects with overlapping options declare each name once, in the first project\'s order', async () => {
  seedProjects()
  fake.owners.set('acme', projectOwner('organization', { 3: projectWith('Todo', 'In Progress', 'Done') }))
  fake.owners.set('octocat', projectOwner('user', { 1: projectWith('Done', 'Blocked', 'Todo') }))
  const result = await declared(projectBoard([ORG, USER]))
  expect(statusNames(result)).toEqual([
    'open', 'closed', 'not_planned', 'Todo', 'In Progress', 'Done', 'Blocked', 'No status',
  ])
})

test('an option named like a Stage 5 status makes the source stale with cause other, naming it', async () => {
  seedProjects()
  fake.owners.set('acme', projectOwner('organization', { 3: projectWith('Todo', 'closed', 'Done') }))
  const board = projectBoard([ORG], categories({ done: ['Done'] }))
  const params = await staleOf(board)
  expect(params.cause).toBe('other')
  expect(params.reason).toContain('"closed"')
  expect(params.reason).toContain('acme/projects/3')
  const result = await declared(board)
  expect(result.statuses).toEqual([...STAGE_FIVE, { name: 'Done', category: 'done' }, NO_STATUS])
})

test('an option named open or not_planned is stale the same way, and one project of two is enough', async () => {
  seedProjects()
  fake.owners.set('octocat', projectOwner('user', { 1: projectWith('Todo', 'not_planned') }))
  const params = await staleOf(projectBoard([ORG, USER]))
  expect(params).toMatchObject({ cause: 'other', reason: expect.stringContaining('"not_planned"') })
  fake.owners.set('octocat', projectOwner('user', { 1: projectWith('open') }))
  expect(await staleOf(projectBoard([ORG, USER]))).toMatchObject({ reason: expect.stringContaining('"open"') })
})

test('a mapping that lists a status named No status moves it to that category, and it is not unmapped', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG], categories({ ready: ['No status'] })))
  expect(result.statuses.filter((status: { name: string }) => status.name === 'No status')).toEqual([
    { name: 'No status', category: 'ready' },
  ])
})

test('the kinds hold the options: issue, pull-request and draft, with a transition between any two', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG], categories({ done: ['Done'] })))
  const names = ['open', 'closed', 'not_planned', 'Todo', 'In Progress', 'Done', 'No status']
  expect(result.kinds.map((kind: { name: string }) => kind.name)).toEqual(['issue', 'pull-request', 'draft'])
  for (const kind of ['issue', 'pull-request']) expect(statusNames(result, kind)).toEqual(names)
  expect(statusNames(result, 'draft')).toEqual(['Todo', 'In Progress', 'Done', 'No status'])
  const draft = result.kinds.find((kind: { name: string }) => kind.name === 'draft')
  expect(draft.statuses[2]).toEqual({ name: 'Done', category: 'done' })
  expect(draft.statuses[0]).toEqual(unmapped('Todo'))
  for (const kind of result.kinds) {
    const own: string[] = kind.statuses.map((status: { name: string }) => status.name)
    const pairs = own.flatMap((from) => own.filter((to) => to !== from).map((to) => ({ from, to })))
    expect(kind.transitions).toEqual(expect.arrayContaining(pairs))
    expect(kind.transitions).toHaveLength(pairs.length)
  }
})

test('with projects the result declares the fields project and project_status, filterable strings', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG]))
  expect(result.fields.map((field: { id: string }) => field.id)).toEqual([
    'repo', 'number', 'url', 'state_reason', 'launchable', 'launch_reason', 'project', 'project_status',
  ])
  expect(result.fields.slice(-2)).toEqual([
    { id: 'project', type: 'string', filterable: true },
    { id: 'project_status', type: 'string', filterable: true },
  ])
})

test('categoryStatus keeps its Stage 5 form with projects, and setStatus also takes the option names', async () => {
  seedProjects()
  const plain = await declared(board('acme/edge'))
  const result = await declared(projectBoard([ORG], categories({ ready: ['Todo'] })))
  expect(result.categoryStatus).toEqual({ ready: 'open', done: 'closed', dropped: 'not_planned' })
  type Op = { name: string; args: any }
  const statusEnum = (ops: Op[]) => ops.find((op) => op.name === 'setStatus')?.args.properties.status.enum
  expect(statusEnum(result.ops)).toEqual([...statusEnum(plain.ops), 'Todo', 'In Progress', 'Done'])
  expect(result.ops.find((op: { name: string }) => op.name === 'comment')).toEqual(
    plain.ops.find((op: { name: string }) => op.name === 'comment'),
  )
})

test('a Stage 5 board gives the same result with a mapping and no projects as with neither', async () => {
  const plain = await declared(board('acme/edge'))
  expect(statusNames(plain)).toEqual(['open', 'closed', 'not_planned'])
  expect(plain.kinds.map((kind: { name: string }) => kind.name)).toEqual(['issue', 'pull-request'])
  expect(plain.kinds[0].transitions).toHaveLength(6)
  expect(plain.fields).toHaveLength(6)
  expect(await declared({ ...board('acme/edge'), ...categories({ ready: ['Todo'] }) })).toEqual(plain)
  expect(await declared({ ...board('acme/edge'), projects: [] })).toEqual(plain)
})

test('a board with repos and projects declares the options too', async () => {
  seedProjects()
  const result = await declared(projectBoard([ORG], { origin: 'acme/edge', repos: ['acme/edge'] }))
  expect(statusNames(result)).toEqual(['open', 'closed', 'not_planned', 'Todo', 'In Progress', 'Done', 'No status'])
})

test('each initialize declares afresh: a project that changed its options declares the new ones', async () => {
  seedProjects()
  expect(statusNames(await declared(projectBoard([ORG])))).toContain('In Progress')
  fake.owners.set('acme', projectOwner('organization', { 3: projectWith('Todo', 'Shipped') }))
  expect(statusNames(await declared(projectBoard([ORG])))).toEqual([
    'open', 'closed', 'not_planned', 'Todo', 'Shipped', 'No status',
  ])
})

// Stage 6c: the items of the named projects are tasks. `list` pages each project's items by GraphQL; a draft is a task
// of its own, and an issue or pull request in a project is the Stage 5 task with the project's Status option as its
// status.
// The GraphQL shapes behind the fake are inferred, to be checked in the owner's live run.

const SHOP = { owner: 'acme', number: 5 }
const SECOND = { owner: 'acme', number: 6 }
const DRAFT_ID = 'acme/projects/5/draft/PVTI_draft01'
const DRAFT_REASON = 'A draft item has no issue to launch from'

/** The fake's owners: `acme` with the Stage 6c project (3) and the shop project of three items (5). */
function seedShop(): void {
  seedProjects()
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf(), 5: shopProject() }))
}

/** A second project of `acme`, number 6, that holds the shop issue 12 with the Status `Todo`. */
function addSecond(): void {
  const twelve = itemsOf(shopProject())[1] ?? {}
  const item = { ...twelve, id: 'PVTI_second12', fieldValueByName: { name: 'Todo', optionId: 'opt_todo' } }
  const second = shopProject({ id: 'PVT_kwDOAcme06', number: 6, items: { nodes: [item] } })
  const owner = fake.owners.get('acme')
  owner?.projects.set(6, second)
}

const shopBoard = (rest: object = {}) => projectBoard([SHOP], { origin: 'acme/shop', ...rest })

/** The tasks a `list` of `board` answered, by key. */
async function listed(board: object): Promise<Record<string, Record<string, any>>> {
  const { messages } = await run([initialize({ board }), request(2, 'list')])
  expect(messages.find((message) => message.id === 2)?.error).toBeUndefined()
  return Object.fromEntries(tasksOf(messages, 2).map((task) => [task.key, task]))
}

test('a project of a draft, an origin-repo issue and an other-repo issue lists three tasks', async () => {
  seedShop()
  const tasks = await listed(shopBoard())
  expect(Object.keys(tasks)).toEqual([
    'github:acme/projects/5/draft/PVTI_draft01',
    'github:acme/shop#12',
    'github:acme/api#7',
  ])
})

test('a draft is a task of kind draft: the option is its status, it cannot launch, it has no association', async () => {
  seedShop()
  const draft = (await listed(shopBoard()))[`github:${DRAFT_ID}`]
  expect(draft).toMatchObject({
    key: `github:${DRAFT_ID}`,
    id: DRAFT_ID,
    kind: 'draft',
    title: 'Plan the sale',
    body: 'Not an issue yet',
    state: { status: 'Todo', category: 'backlog' },
    version: '2026-11-05T09:00:00Z',
    fields: { project: 'acme/projects/5', project_status: 'Todo', launchable: false, launch_reason: DRAFT_REASON },
    provenance: { author: 'octocat' },
  })
  expect('association' in draft.provenance).toBe(false)
})

test('a draft with no Status value is No status, and the board mapping gives a status its category', async () => {
  seedShop()
  const item = draftItem(1)
  fake.owners.set('acme', projectOwner('organization', { 5: shopProject({ items: { nodes: [item] } }) }))
  const draft = Object.values(await listed(shopBoard()))[0]
  expect(draft?.state).toEqual({ status: 'No status', category: 'backlog' })
  expect(draft?.fields.project_status).toBe('No status')
  const mapped = categories({ ready: ['No status'], active: ['In Progress'] })
  expect(Object.values(await listed(shopBoard(mapped)))[0]?.state).toEqual({ status: 'No status', category: 'ready' })
})

test('a draft with no creator has no provenance', async () => {
  seedShop()
  const item = draftItem(1, { content: { __typename: 'DraftIssue', title: 'Ghost', body: null, creator: null } })
  fake.owners.set('acme', projectOwner('organization', { 5: shopProject({ items: { nodes: [item] } }) }))
  const draft = Object.values(await listed(shopBoard()))[0]
  expect(draft).toBeDefined()
  expect('provenance' in (draft ?? {})).toBe(false)
})

test('an issue of the origin repo in a project is the Stage 5 task, with the project and its option', async () => {
  seedShop()
  const issue = (await listed(shopBoard()))['github:acme/shop#12']
  expect(issue).toMatchObject({
    key: 'github:acme/shop#12',
    id: 'acme/shop#12',
    kind: 'issue',
    title: 'Checkout fails on a empty cart',
    labels: ['bug'],
    owners: ['octocat'],
    state: { status: 'In Progress', category: 'backlog' },
    version: '2026-11-04T08:00:00Z|2026-11-06T10:00:00Z',
    provenance: { author: 'hubot', association: 'MEMBER' },
    fields: {
      repo: 'acme/shop',
      number: 12,
      url: 'https://github.com/acme/shop/issues/12',
      state_reason: null,
      launchable: true,
      launch_reason: null,
      project: 'acme/projects/5',
      project_status: 'In Progress',
    },
  })
})

test('an issue of another repo is read from the project, and cannot launch unless its repo is the origin', async () => {
  seedShop()
  const issue = (await listed(shopBoard()))['github:acme/api#7']
  expect(issue).toMatchObject({
    kind: 'issue',
    state: { status: 'No status', category: 'backlog' },
    version: '2026-11-03T12:00:00Z|2026-11-07T11:00:00Z',
    fields: {
      repo: 'acme/api',
      number: 7,
      state_reason: 'completed',
      launchable: false,
      launch_reason: 'No board here for acme/api: launch from a board in that repository',
      project: 'acme/projects/5',
      project_status: 'No status',
    },
  })
  expect(fake.requests.filter((r) => r.path.startsWith('/repos/'))).toEqual([])
})

test('a board with no origin names it in the launch reason of an issue in a project', async () => {
  seedShop()
  const issue = (await listed(shopBoard({ origin: null })))['github:acme/shop#12']
  expect(issue?.fields).toMatchObject({ launchable: false })
  expect(issue?.fields.launch_reason).toContain('no GitHub origin')
})

test('an issue in two named projects takes its status from the first project listed', async () => {
  seedShop()
  addSecond()
  const first = (await listed(projectBoard([SHOP, SECOND], { origin: 'acme/shop' })))['github:acme/shop#12']
  expect(first?.state.status).toBe('In Progress')
  expect(first?.fields).toMatchObject({ project: 'acme/projects/5', project_status: 'In Progress' })
  const flipped = (await listed(projectBoard([SECOND, SHOP], { origin: 'acme/shop' })))['github:acme/shop#12']
  expect(flipped?.state.status).toBe('Todo')
  expect(flipped?.fields).toMatchObject({ project: 'acme/projects/6', project_status: 'Todo' })
  expect(flipped?.version).toBe('2026-11-04T08:00:00Z|2026-11-06T10:00:00Z')
})

test('an issue in no project keeps open or closed, and one in a project of a read repo is one task', async () => {
  seedProjects()
  const edge = fake.repos.get('acme/edge')
  const closed = { state: 'closed', state_reason: 'completed', closed_at: ago(1), updated_at: ago(1) }
  edge?.issues.push(issueOf('acme/edge', 9, closed))
  const tasks = await listed(projectBoard([ORG], { origin: 'acme/edge', repos: ['acme/edge'] }))
  const rest = edge?.issues.find((issue) => issue.number === 1)
  expect(tasks['github:acme/edge#2']?.state).toEqual({ status: 'open', category: 'ready' })
  expect(tasks['github:acme/edge#2']?.version).toBe(edge?.issues.find((issue) => issue.number === 2)?.updated_at)
  expect(tasks['github:acme/edge#9']?.state).toEqual({ status: 'closed', category: 'done' })
  // The issue the project holds is the REST task with the option and the joined version, once.
  expect(tasks['github:acme/edge#1']).toMatchObject({
    state: { status: 'In Progress' },
    version: `${rest?.updated_at}|2026-11-02T10:00:00Z`,
    fields: { project: 'acme/projects/3', project_status: 'In Progress', repo: 'acme/edge', number: 1 },
  })
  expect(Object.keys(tasks).filter((key) => key.startsWith('github:acme/edge#1'))).toEqual(['github:acme/edge#1'])
})

test('a project of 250 items is read in three pages and each item comes once', async () => {
  seedShop()
  fake.owners.set('acme', projectOwner('organization', { 5: shopProject({ items: { nodes: manyDrafts(250) } }) }))
  const tasks = await listed(shopBoard())
  expect(Object.keys(tasks)).toHaveLength(250)
  expect(fake.graphqlCalls('ProjectItems').map((call) => (call.variables as { after: unknown }).after)).toEqual([
    null,
    '100',
    '200',
  ])
})

test('a project of exactly 1000 items is read whole; one of 1001 is a stale source, with no partial list', async () => {
  seedShop()
  fake.owners.set('acme', projectOwner('organization', { 5: shopProject({ items: { nodes: manyDrafts(1000) } }) }))
  expect(Object.keys(await listed(shopBoard()))).toHaveLength(1000)
  fake.owners.set('acme', projectOwner('organization', { 5: shopProject({ items: { nodes: manyDrafts(1001) } }) }))
  const { messages } = await run([initialize({ board: shopBoard() }), request(2, 'list')])
  expect(notices(messages)).toHaveLength(1)
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'other', reason: expect.stringContaining('1000') })
  expect(notices(messages)[0]?.params.reason).toContain('acme/projects/5')
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  expect(tasksOf(messages, 2)).toEqual([])
})

test.each([
  ['a token that lacks the scope', { type: 'INSUFFICIENT_SCOPES', message: 'needs read:project' }, 'auth'],
  ['a project that is gone', { type: 'NOT_FOUND', message: 'Could not resolve to a node' }, 'missing'],
  ['the rate limit', { type: 'RATE_LIMITED', message: 'API rate limit exceeded' }, 'rate_limit'],
  ['an error of GitHub', { type: 'INTERNAL', message: 'Something went wrong' }, 'other'],
])('%s in the read of a project fails the whole list with the cause of Stage 5', async (_name, error, cause) => {
  seedShop()
  fake.operations.ProjectItems = () => ({ errors: [error] })
  const { messages } = await run([initialize({ board: shopBoard() }), request(2, 'list')])
  const notice = messages.findIndex((message) => message.method === 'source.stale')
  const answer = messages.findIndex((message) => message.id === 2)
  expect(messages[notice]?.params.cause).toBe(cause)
  expect(messages[notice]?.params.reason).toContain('acme/projects/5')
  expect(messages[answer]).toMatchObject({ error: { code: -32603 } })
  expect(answer).toBe(notice + 1)
})

test('a second project that cannot be read fails the list, and the first one is not answered alone', async () => {
  seedShop()
  addSecond()
  const items = fake.operations.ProjectItems
  fake.operations.ProjectItems = (variables) =>
    variables.project === 'PVT_kwDOAcme06'
      ? { errors: [{ type: 'NOT_FOUND', message: 'gone' }] }
      : (items?.(variables) ?? {})
  const { messages } = await run([initialize({ board: projectBoard([SHOP, SECOND]) }), request(2, 'list')])
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
  const reason = expect.stringContaining('acme/projects/6')
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'missing', reason })
})

test('get answers what list answered for a draft and an issue in a project, its repo read or not', async () => {
  seedShop()
  fake.repos.set('acme/shop', publicRepo([issueOf('acme/shop', 12, { updated_at: '2026-11-04T08:00:00Z' })]))
  for (const board of [shopBoard(), shopBoard({ repos: ['acme/shop'] })]) {
    const ids = [DRAFT_ID, 'acme/shop#12', 'acme/api#7']
    const asked = ids.map((id, index) => request(3 + index, 'get', { id }))
    const { messages } = await run([initialize({ board }), request(2, 'list'), ...asked])
    for (const [index, id] of ids.entries()) {
      const task = tasksOf(messages, 2).find((candidate) => candidate.id === id)
      expect(task).toBeDefined()
      expect(messages.find((message) => message.id === 3 + index)?.result).toEqual({ task })
    }
  }
})

test('get reads a draft by one GraphQL read of its item', async () => {
  seedShop()
  const { messages } = await run([initialize({ board: shopBoard() }), request(3, 'get', { id: DRAFT_ID })])
  expect(messages.find((message) => message.id === 3)?.result.task.id).toBe(DRAFT_ID)
  expect(fake.graphqlCalls('ProjectItem').map((call) => (call.variables as { item: string }).item)).toEqual([
    'PVTI_draft01',
  ])
  expect(fake.graphqlCalls('ProjectItems')).toEqual([])
  expect(fake.requests.filter((r) => r.path.startsWith('/repos/'))).toEqual([])
})

test('get answers none for a removed item, an unknown id, a draft of a project the board does not name', async () => {
  seedShop()
  const owner = fake.owners.get('acme')
  const gone = itemsOf(owner?.projects.get(5) ?? shopProject())
  gone.splice(0, 1)
  const asked = [
    DRAFT_ID,
    'acme/projects/5/draft/PVTI_nobody',
    'acme/projects/9/draft/PVTI_draft01',
    // an item that holds an issue is no draft
    'acme/projects/5/draft/PVTI_shop12',
    'acme/shop#99',
    'acme/else#1',
  ]
  const requests = asked.map((id, index) => request(3 + index, 'get', { id }))
  const { messages } = await run([initialize({ board: shopBoard() }), ...requests])
  for (const index of asked.keys()) {
    expect(messages.find((message) => message.id === 3 + index)).toEqual({ jsonrpc: '2.0', id: 3 + index, result: {} })
  }
})

test('get fails with the cause of a project that cannot be read', async () => {
  seedShop()
  fake.operations.ProjectItem = () => ({ errors: [{ type: 'INSUFFICIENT_SCOPES', message: 'needs read:project' }] })
  const { messages } = await run([initialize({ board: shopBoard() }), request(3, 'get', { id: DRAFT_ID })])
  expect(notices(messages)[0]?.params).toMatchObject({ cause: 'auth' })
  expect(messages.find((message) => message.id === 3)).toMatchObject({ error: { code: -32603 } })
})

test('a board of projects accepts a draft key and an issue key; a Stage 5 board keeps the issue key only', async () => {
  seedShop()
  const result = await declared(shopBoard())
  for (const pattern of [result.idPattern, result.shortIdPattern]) {
    const accepts = (id: string) => new RegExp(pattern).test(id)
    expect(accepts(DRAFT_ID)).toBe(true)
    expect(accepts('acme/shop#12')).toBe(true)
    expect(accepts('acme/projects/5/draft/')).toBe(false)
    expect(accepts('acme/projects/five/draft/PVTI_x')).toBe(false)
    expect(accepts('acme/shop')).toBe(false)
    expect(accepts(`x ${DRAFT_ID}`)).toBe(false)
    expect(accepts(`${DRAFT_ID} x`)).toBe(false)
  }
  const plain = await declared(board('acme/edge'))
  expect(new RegExp(plain.idPattern).test(DRAFT_ID)).toBe(false)
  expect(new RegExp(plain.idPattern).test('acme/shop#12')).toBe(true)
})

test('a comment on a draft is refused in words that say a draft has no comments, and writes nothing', async () => {
  seedShop()
  const apply = request(3, 'apply', { id: DRAFT_ID, op: 'comment', args: { body: 'Hello' } })
  const { messages } = await run([initialize({ board: shopBoard() }), apply])
  const result = messages.find((message) => message.id === 3)?.result
  expect(result).toMatchObject({ outcome: 'refused', message: expect.stringContaining('has no comments') })
  expect(fake.requests.filter((r) => ['PATCH', 'POST'].includes(r.method) && r.path !== '/graphql')).toEqual([])
})

// Stage 6d (ts-0296-av): `watch` reads the named projects on their own interval, `projectsPollSeconds`.

test('watch with projectsPollSeconds 1 tells a Status change of a project item, repo poll an hour away', async () => {
  seedProjects()
  const repo = publicRepo([issueOf('acme/edge', 1, { updated_at: '2026-11-02T10:00:00Z' })])
  fake.repos.set('acme/edge', repo)
  const child = spawn(process.execPath, [main], {
    cwd: folder,
    env: { PATH: `${gh.bin}:/usr/bin:/bin`, HOME: folder, COLLIDE_PACK_DATA: join(folder, 'pack-data') },
    stdio: ['pipe', 'pipe', 'pipe'],
  })
  let stdout = ''
  child.stdout.setEncoding('utf8').on('data', (chunk: string) => (stdout += chunk))
  child.stderr.resume()
  const exited = new Promise<number | null>((resolve) => child.on('close', resolve))
  const messages = (): Message[] =>
    stdout.split('\n').filter((line) => line !== '').map((line) => JSON.parse(line) as Message)
  try {
    const config = { apiUrl: fake.url, pollSeconds: 3600, reconcileSeconds: 3600, projectsPollSeconds: 1 }
    const params = { config, root: folder, board: projectBoard([ORG], { repos: ['acme/edge'] }) }
    child.stdin.write(`${JSON.stringify(request(1, 'initialize', params))}\n`)
    child.stdin.write(`${JSON.stringify(request(2, 'list'))}\n`)
    child.stdin.write(`${JSON.stringify(watch)}\n`)
    await until(() => messages().some((message) => message.id === 9), 'the answer to watch')
    const nodes = itemsOf(fake.owners.get('acme')?.projects.get(3) ?? projectOf())
    nodes[0] = {
      ...nodes[0],
      updatedAt: ago(0),
      fieldValueByName: { name: 'Done', optionId: 'opt_done' },
    }
    await until(() => messages().some((message) => message.method === 'task.changed'), 'a task.changed')
    const changed = messages().find((message) => message.method === 'task.changed')
    expect(changed?.params).toMatchObject({
      key: 'github:acme/edge#1',
      cause: 'remote',
      from: { status: 'In Progress' },
      to: { status: 'Done' },
    })
    expect(fake.graphqlCalls('ProjectItems').length).toBeGreaterThan(1)
    child.stdin.end()
    const code = await Promise.race([
      exited,
      new Promise<string>((resolve) => setTimeout(() => resolve('still running 10 s after stdin closed'), 10_000)),
    ])
    expect(code).toBe(0)
  } finally {
    child.kill('SIGKILL')
  }
}, 40_000)
