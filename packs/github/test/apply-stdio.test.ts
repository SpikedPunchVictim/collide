// The writes of the GitHub pack (ts-0175-gz): `setStatus` and `comment`, over stdio against the fake API, which counts
// its requests by method. GitHub has no conditional write, so the version check is a read before the write: no test
// here claims to catch a change that lands between that read and the PATCH.
import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, test } from 'vitest'
import { FAKE_TOKEN, writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import { issueOf, privateRepo, publicRepo, pullOf, startFakeGithub } from './support/fake-github.ts'
import type { FakeGithub, FakeRepo } from './support/fake-github.ts'

const main = join(import.meta.dirname, '..', 'src', 'main.ts')
const OLD = '2026-11-02T10:00:00Z'

let folder = ''
let gh: FakeGh
let fake: FakeGithub
let edge: FakeRepo

beforeEach(async () => {
  folder = mkdtempSync(join(tmpdir(), 'github-apply-'))
  gh = writeFakeGh(folder, ['octocat'])
  edge = publicRepo([
    issueOf('acme/edge', 1, { updated_at: OLD }),
    issueOf('acme/edge', 2, { state: 'closed', state_reason: 'completed', closed_at: OLD, updated_at: OLD }),
    issueOf('acme/edge', 3, { state: 'closed', state_reason: 'not_planned', closed_at: OLD, updated_at: OLD }),
    pullOf('acme/edge', 4, { updated_at: OLD }),
  ])
  edge.answers = { 5: 410, 6: 404 }
  fake = await startFakeGithub({ 'acme/edge': edge, 'acme/other': publicRepo([issueOf('acme/other', 1)]) })
})

afterEach(async () => {
  await fake.close()
  rmSync(folder, { recursive: true, force: true })
})

type Message = Record<string, any>

/** Runs `node src/main.ts` with a cleared environment, writes the requests, closes stdin, returns every message. */
async function run(requests: object[]): Promise<Message[]> {
  const child = spawn(process.execPath, [main], {
    cwd: folder,
    env: { PATH: `${gh.bin}:/usr/bin:/bin`, HOME: folder },
    stdio: ['pipe', 'pipe', 'pipe'],
  })
  let stdout = ''
  let stderr = ''
  child.stdout.setEncoding('utf8').on('data', (chunk: string) => (stdout += chunk))
  child.stderr.setEncoding('utf8').on('data', (chunk: string) => (stderr += chunk))
  const exited = new Promise<number | null>((resolve) => child.on('close', resolve))
  const killer = setTimeout(() => child.kill('SIGKILL'), 20_000)
  try {
    child.stdin.end(requests.map((line) => `${JSON.stringify(line)}\n`).join(''))
    expect(await exited).toBe(0)
  } finally {
    clearTimeout(killer)
    child.kill('SIGKILL')
  }
  // The token is in no output of the provider.
  expect(stdout).not.toContain(FAKE_TOKEN)
  expect(stderr).not.toContain(FAKE_TOKEN)
  return stdout
    .trimEnd()
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => JSON.parse(line) as Message)
}

const request = (id: number, method: string, params: object = {}) => ({ jsonrpc: '2.0', id, method, params })

const start = () =>
  request(1, 'initialize', {
    config: { apiUrl: fake.url },
    root: folder,
    board: { origin: null, repos: ['acme/edge'] },
  })

const apply = (op: string, id: string, args: object, version?: string) =>
  request(2, 'apply', { op, id, args, ...(version === undefined ? {} : { version }) })

/** The result of one `apply` run alone after `initialize`, and the messages around it. */
async function applied(
  op: string,
  id: string,
  args: object,
  version: string | undefined = OLD,
): Promise<{ result: Message; messages: Message[] }> {
  const messages = await run([start(), apply(op, id, args, version)])
  const answer = messages.find((message) => message.id === 2)
  expect(answer?.error).toBeUndefined()
  return { result: answer?.result, messages }
}

/** Requests to a single issue's address, which `initialize` never makes. */
const issueRequests = () => fake.requests.filter((logged) => /\/issues\/[0-9]+/.test(logged.path))
const writes = () => fake.requests.filter((logged) => logged.method !== 'GET')
const issue = (repo: FakeRepo, number: number) => repo.issues.find((found) => found.number === number) ?? {}

describe('setStatus by category or status name', () => {
  test.each([
    ['done', 'completed'],
    ['closed', 'completed'],
    ['dropped', 'not_planned'],
    ['not_planned', 'not_planned'],
  ])('%s closes an open issue as %s with one PATCH', async (status, reason) => {
    const { result } = await applied('setStatus', 'acme/edge#1', { status })
    expect(result.outcome).toBe('ok')
    expect(writes().map((logged) => `${logged.method} ${logged.path}`)).toEqual(['PATCH /repos/acme/edge/issues/1'])
    expect(writes()[0]?.body).toEqual({ state: 'closed', state_reason: reason })
    expect(issue(edge, 1)).toMatchObject({ state: 'closed', state_reason: reason })
  })

  test.each(['ready', 'open'])('%s reopens a closed issue', async (status) => {
    const { result } = await applied('setStatus', 'acme/edge#2', { status })
    expect(result.outcome).toBe('ok')
    expect(writes()).toHaveLength(1)
    expect(writes()[0]?.body).toMatchObject({ state: 'open' })
    expect(issue(edge, 2)).toMatchObject({ state: 'open' })
    expect(result.task.state).toEqual({ status: 'open', category: 'ready' })
  })

  test.each(['backlog', 'active', 'review'])('%s is refused in plain words, asking GitHub nothing', async (status) => {
    const { result } = await applied('setStatus', 'acme/edge#1', { status })
    expect(result).toEqual({ outcome: 'refused', message: `GitHub Issues have no ${status} status` })
    expect(issueRequests()).toEqual([])
    expect(writes()).toEqual([])
  })

  test('closed may carry state_reason, completed or not_planned', async () => {
    const first = await applied('setStatus', 'acme/edge#1', { status: 'closed', state_reason: 'not_planned' })
    expect(first.result.outcome).toBe('ok')
    expect(first.result.task.state).toEqual({ status: 'not_planned', category: 'dropped' })
    const second = await applied('setStatus', 'acme/edge#2', { status: 'open' })
    expect(second.result.outcome).toBe('ok')
    const version = issue(edge, 2).updated_at as string
    const third = await applied('setStatus', 'acme/edge#2', { status: 'closed', state_reason: 'completed' }, version)
    expect(third.result.task.state).toEqual({ status: 'closed', category: 'done' })
    expect(writes().map((logged) => logged.body)).toEqual([
      { state: 'closed', state_reason: 'not_planned' },
      expect.objectContaining({ state: 'open' }),
      { state: 'closed', state_reason: 'completed' },
    ])
  })

  test('a state_reason on another status, or one GitHub has no word for, is refused before any request', async () => {
    for (const args of [
      { status: 'done', state_reason: 'not_planned' },
      { status: 'open', state_reason: 'completed' },
      { status: 'closed', state_reason: 'duplicate' },
    ]) {
      const { result } = await applied('setStatus', 'acme/edge#1', args)
      expect(result.outcome).toBe('refused')
    }
    expect(issueRequests()).toEqual([])
  })
})

describe('the version check', () => {
  test('a stale version answers conflict with the current task and writes nothing', async () => {
    issue(edge, 1).updated_at = '2026-11-05T09:00:00Z'
    const { result } = await applied('setStatus', 'acme/edge#1', { status: 'done' }, OLD)
    expect(result.outcome).toBe('conflict')
    expect(result.current).toMatchObject({ key: 'github:acme/edge#1', version: '2026-11-05T09:00:00Z' })
    expect(writes()).toEqual([])
    expect(issue(edge, 1).state).toBe('open')
  })

  test('the current version is written: ok, the new version, and one item with the change', async () => {
    const { result } = await applied('setStatus', 'acme/edge#1', { status: 'done' }, OLD)
    expect(result.outcome).toBe('ok')
    expect(result.files).toEqual([])
    expect(result.version).toBe(issue(edge, 1).updated_at)
    expect(result.version).not.toBe(OLD)
    expect(result.task).toMatchObject({ key: 'github:acme/edge#1', version: result.version })
    expect(result.items).toEqual([
      {
        key: 'github:acme/edge#1',
        version: result.version,
        from: { status: 'open', category: 'ready' },
        to: { status: 'closed', category: 'done' },
      },
    ])
    expect(fake.count('GET') - 1).toBe(1)
    expect(fake.count('PATCH')).toBe(1)
  })

  test('a status the issue already has writes nothing and answers ok', async () => {
    const { result } = await applied('setStatus', 'acme/edge#2', { status: 'done' })
    expect(result.outcome).toBe('ok')
    expect(result.items).toEqual([])
    expect(result.task.state).toEqual({ status: 'closed', category: 'done' })
    expect(writes()).toEqual([])
  })

  test('a closed issue asked to close for the other reason is a change, not a repeat', async () => {
    const { result } = await applied('setStatus', 'acme/edge#2', { status: 'dropped' })
    expect(result.outcome).toBe('ok')
    expect(fake.count('PATCH')).toBe(1)
    expect(result.task.state).toEqual({ status: 'not_planned', category: 'dropped' })
  })
})

describe('what is read-only or out of reach', () => {
  test.each([
    ['setStatus', { status: 'done' }],
    ['comment', { body: 'hello' }],
  ])('%s on a pull request is refused and writes nothing', async (op, args) => {
    const { result } = await applied(op, 'acme/edge#4', args)
    expect(result).toEqual({ outcome: 'refused', message: 'A pull request is read-only here' })
    expect(writes()).toEqual([])
  })

  test.each([
    ['setStatus', { status: 'done' }],
    ['comment', { body: 'hello' }],
  ])('%s on a repository that is not in the effective set is refused with no request at all', async (op, args) => {
    const { result } = await applied(op, 'acme/other#1', args)
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('acme/other')
    // Only `initialize`'s check of acme/edge went out.
    expect(fake.requests.some((logged) => logged.path.includes('other'))).toBe(false)
  })

  test('an op the source does not have, and an id that is not one, are refused', async () => {
    const unknown = await applied('assign', 'acme/edge#1', {})
    expect(unknown.result.outcome).toBe('refused')
    const bad = await applied('setStatus', 'not an id', { status: 'done' })
    expect(bad.result.outcome).toBe('refused')
    expect(writes()).toEqual([])
  })
})

describe('comment', () => {
  test('posts the body, skips the version check, and answers the issue read again', async () => {
    const old = '2000-01-01T00:00:00Z'
    const { result } = await applied('comment', 'acme/edge#1', { body: 'Looks like a duplicate.' }, old)
    expect(result.outcome).toBe('ok')
    expect(fake.comments).toEqual([{ repo: 'acme/edge', number: 1, body: 'Looks like a duplicate.' }])
    expect(writes().map((logged) => `${logged.method} ${logged.path}`)).toEqual([
      'POST /repos/acme/edge/issues/1/comments',
    ])
    expect(result.task.version).toBe(issue(edge, 1).updated_at)
    expect(result.task.version).not.toBe(OLD)
    expect(result.version).toBe(result.task.version)
    // The issue is read once to see what it is, and again after the comment.
    expect(issueRequests().filter((logged) => logged.method === 'GET')).toHaveLength(2)
  })

  test('an empty body is refused and nothing is posted', async () => {
    const { result } = await applied('comment', 'acme/edge#1', { body: '' })
    expect(result.outcome).toBe('refused')
    expect(fake.comments).toEqual([])
  })
})

describe('an issue that is gone', () => {
  test.each([
    [5, 'deleted (410)'],
    [6, 'not found (404)'],
  ])('number %i, %s, is refused as no longer existing', async (number) => {
    const { result } = await applied('setStatus', `acme/edge#${number}`, { status: 'done' })
    expect(result).toEqual({ outcome: 'refused', message: 'the issue no longer exists' })
    expect(writes()).toEqual([])
  })
})

describe('what GitHub says to a write', () => {
  test('a 401 sends source.stale with cause auth before the refusal, which has the sign-in words', async () => {
    fake.failWrite = { status: 401, message: 'Bad credentials' }
    const messages = await run([start(), apply('setStatus', 'acme/edge#1', { status: 'done' }, OLD)])
    const notice = messages.findIndex((message) => message.method === 'source.stale')
    const answer = messages.findIndex((message) => message.id === 2)
    expect(notice).toBeGreaterThan(-1)
    expect(answer).toBe(notice + 1)
    expect(messages[notice]?.params).toMatchObject({ cause: 'auth' })
    expect(messages[answer]?.result).toMatchObject({ outcome: 'refused' })
    expect(messages[answer]?.result.message).toContain('run `gh auth login`')
  })

  test('a 403 from a classic token without public_repo or repo names the scope to add', async () => {
    fake.scopes = 'read:org'
    fake.failWrite = { status: 403, message: 'Resource not accessible by personal access token' }
    const { result } = await applied('setStatus', 'acme/edge#1', { status: 'done' })
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('gh auth refresh -s public_repo')
  })

  test('a 404 from a classic token without public_repo or repo names the scope to add', async () => {
    fake.scopes = 'read:org'
    fake.failWrite = { status: 404, message: 'Not Found' }
    const { result } = await applied('comment', 'acme/edge#1', { body: 'hi' })
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('gh auth refresh -s public_repo')
  })

  test('a private repo a classic token without repo cannot see refuses with the scope, writing nothing', async () => {
    fake.repos.set('acme/hidden', privateRepo([issueOf('acme/hidden', 1, { updated_at: OLD })]))
    fake.scopes = 'read:org'
    const messages = await run([
      request(1, 'initialize', {
        config: { apiUrl: fake.url },
        root: folder,
        board: { origin: null, repos: ['acme/hidden'] },
      }),
      apply('setStatus', 'acme/hidden#1', { status: 'done' }, OLD),
    ])
    const result = messages.find((message) => message.id === 2)?.result
    expect(result).toMatchObject({ outcome: 'refused' })
    expect(result.message).toContain('gh auth refresh -s repo')
    expect(messages.find((message) => message.method === 'source.stale')?.params).toMatchObject({ cause: 'auth' })
    expect(writes()).toEqual([])
    expect(issueRequests()).toEqual([])
  })

  test.each([403, 404])('a %i from a fine-grained token names the permission on the repository', async (status) => {
    fake.scopes = null
    fake.failWrite = { status, message: 'Not Found' }
    const { result } = await applied('comment', 'acme/edge#1', { body: 'hi' })
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('Issues: read and write on acme/edge')
  })

  test('a 422 is refused with the words GitHub gave, cut short, as plain text', async () => {
    fake.failWrite = { status: 422, message: `Validation Failed ${'x'.repeat(2000)}\u001b[31m` }
    const { result } = await applied('setStatus', 'acme/edge#1', { status: 'done' })
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('Validation Failed')
    expect(result.message.length).toBeLessThan(400)
    expect(result.message).not.toContain('\u001b')
  })

  test('the token is never in a refusal, even when GitHub repeats it', async () => {
    fake.failWrite = { status: 422, message: `bad request for ${FAKE_TOKEN}` }
    const { result } = await applied('setStatus', 'acme/edge#1', { status: 'done' })
    expect(result.outcome).toBe('refused')
    expect(result.message).not.toContain(FAKE_TOKEN)
  })

  test('a write that fails sends no task.changed', async () => {
    fake.failWrite = { status: 422, message: 'Validation Failed' }
    const { messages } = await applied('setStatus', 'acme/edge#1', { status: 'done' })
    expect(messages.filter((message) => message.method === 'task.changed')).toEqual([])
  })
})
