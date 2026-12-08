import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { FAKE_TOKEN, writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import { privateRepo, publicRepo, startFakeGithub } from './support/fake-github.ts'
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

test('list answers an empty list and get answers none, for a repo that passes', async () => {
  const { messages } = await run([
    initialize({ board: board(null, ['acme/edge']) }),
    request(2, 'list'),
    request(3, 'get', { id: 'acme/edge#1' }),
  ])
  expect(messages[1]).toEqual({ jsonrpc: '2.0', id: 2, result: { tasks: [] } })
  expect(messages[2]).toEqual({ jsonrpc: '2.0', id: 3, result: {} })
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
  expect(again.messages.find((message) => message.id === 2)).toMatchObject({ result: { tasks: [] } })
})

test('a classic token with the repo scope passes on a private repo', async () => {
  fake.scopes = 'repo, read:org'
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch])
  expect(notices(messages)).toEqual([])
  expect(fake.requests.map((r) => r.path)).toEqual(['/repos/acme/hidden'])
})

test('a classic token without the repo scope on a private repo is stale with cause auth and the fix', async () => {
  fake.scopes = 'read:org'
  const { messages } = await run([initialize({ board: board(null, ['acme/hidden']) }), watch, request(2, 'list')])
  const [notice] = notices(messages)
  expect(notice?.params).toMatchObject({ cause: 'auth', reason: expect.stringContaining('gh auth refresh -s repo') })
  expect(messages.find((message) => message.id === 2)).toMatchObject({ error: { code: -32603 } })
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
