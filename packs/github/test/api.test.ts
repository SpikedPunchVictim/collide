import { afterEach, beforeEach, expect, test } from 'vitest'
import { ApiError, TooManyPages, checkApiUrl, createClient, scrub } from '../src/api.ts'
import type { ApiClient } from '../src/api.ts'
import { FAKE_TOKEN } from './support/fake-gh.ts'
import { manyIssues, privateRepo, publicRepo, startFakeGithub } from './support/fake-github.ts'
import type { FakeGithub } from './support/fake-github.ts'

let fake: FakeGithub
let client: ApiClient

beforeEach(async () => {
  fake = await startFakeGithub({ 'acme/edge': publicRepo(manyIssues(5)) })
  client = createClient({ apiUrl: fake.url, token: FAKE_TOKEN, timeoutMs: 2000 })
})

afterEach(() => fake.close())

const failure = async (run: Promise<unknown>): Promise<ApiError> => {
  const error = await run.then(
    () => undefined,
    (thrown: unknown) => thrown,
  )
  expect(error).toBeInstanceOf(ApiError)
  return error as ApiError
}

test('a request carries the token, the GitHub media type, the API version and the pack user agent', async () => {
  await client.get('/repos/acme/edge')
  const headers = fake.requests[0]?.headers
  expect(headers).toMatchObject({
    authorization: `Bearer ${FAKE_TOKEN}`,
    accept: 'application/vnd.github+json',
    'user-agent': 'collide-github',
  })
  expect(headers?.['x-github-api-version']).toMatch(/^\d{4}-\d{2}-\d{2}$/)
})

test('a three-page list is followed through Link and comes back whole', async () => {
  const { items } = await client.getAll('/repos/acme/edge/issues?per_page=2')
  expect(items.map((item) => (item as { number: number }).number)).toEqual([5, 4, 3, 2, 1])
  expect(fake.requests.map((request) => request.path)).toEqual([
    '/repos/acme/edge/issues?per_page=2',
    '/repos/acme/edge/issues?per_page=2&page=2',
    '/repos/acme/edge/issues?per_page=2&page=3',
  ])
})

test('a second request with the ETag sends If-None-Match and a 304 is no change', async () => {
  const first = await client.getAll('/repos/acme/edge/issues?per_page=2')
  expect(first.etag).toMatch(/^"/)
  expect(first.notModified).toBe(false)
  const again = await client.getAll('/repos/acme/edge/issues?per_page=2', { etag: first.etag })
  expect(again.notModified).toBe(true)
  expect(again.items).toEqual([])
  const last = fake.requests.at(-1)
  expect(last?.headers['if-none-match']).toBe(first.etag)
  expect(fake.requests).toHaveLength(4)
})

test('the rate-limit headers are read on every answer', async () => {
  await client.get('/repos/acme/edge')
  expect(client.rateLimit()).toEqual({ limit: 5000, remaining: 4999, resetAt: 1893456000 })
})

test('a 401 is auth', async () => {
  const bad = createClient({ apiUrl: fake.url, token: 'some-other-token', timeoutMs: 2000 })
  const error = await failure(bad.get('/repos/acme/edge'))
  expect(error.cls).toBe('auth')
  expect(error.status).toBe(401)
})

test('a 403 with no requests left is rate_limit and carries the reset time', async () => {
  fake.failWith = { status: 403, rateLimited: true }
  const error = await failure(client.get('/repos/acme/edge'))
  expect(error.cls).toBe('rate_limit')
  expect(error.resetAt).toBe(1893456000)
})

test('any other 403 is other, with its status kept', async () => {
  fake.failWith = { status: 403 }
  const error = await failure(client.get('/repos/acme/edge'))
  expect(error.cls).toBe('other')
  expect(error.status).toBe(403)
})

test('a 404 is missing', async () => {
  const error = await failure(client.get('/repos/acme/gone'))
  expect(error.cls).toBe('missing')
})

test.each([
  ['read:org', ['read:org']],
  ['repo, read:org', ['repo', 'read:org']],
  ['', []],
  [null, null],
])('a 404 carries the scopes of its answer (header %j)', async (header, scopes) => {
  fake.scopes = header
  const error = await failure(client.get('/repos/acme/gone'))
  expect(error.cls).toBe('missing')
  expect(error.scopes).toEqual(scopes)
})

test('a private repository asked for by a classic token without repo is a 404 that carries its scopes', async () => {
  fake.repos.set('acme/hidden', privateRepo())
  fake.scopes = 'read:org'
  const error = await failure(client.get('/repos/acme/hidden'))
  expect(error.status).toBe(404)
  expect(error.scopes).toEqual(['read:org'])
})

test('a 500 is other', async () => {
  fake.failWith = { status: 500 }
  expect((await failure(client.get('/repos/acme/edge'))).cls).toBe('other')
})

test('a refused connection is network', async () => {
  const url = fake.url
  await fake.close()
  const error = await failure(createClient({ apiUrl: url, token: FAKE_TOKEN, timeoutMs: 2000 }).get('/repos/acme/edge'))
  expect(error.cls).toBe('network')
})

test('a server that does not answer in time is network', async () => {
  fake.delayMs = 3000
  const client = createClient({ apiUrl: fake.url, token: FAKE_TOKEN, timeoutMs: 100 })
  const error = await failure(client.get('/repos/acme/edge'))
  expect(error.cls).toBe('network')
  expect(error.message).toContain('timed out')
})

test('a redirect to another host is refused and the token is not sent there', async () => {
  const other = await startFakeGithub({ 'acme/edge': publicRepo() })
  try {
    fake.redirectTo = `${other.url}/repos/acme/edge`
    const error = await failure(client.get('/repos/acme/edge'))
    expect(error.cls).toBe('other')
    expect(other.requests).toEqual([])
  } finally {
    await other.close()
  }
})

test('a next link that names another host is refused and the token is not sent there', async () => {
  const other = await startFakeGithub({ 'acme/edge': publicRepo() })
  try {
    const real = fake.requests
    const spy = createClient({
      apiUrl: fake.url,
      token: FAKE_TOKEN,
      timeoutMs: 2000,
      fetch: async (url, init) => {
        const answer = await fetch(url, init)
        const headers = new Headers(answer.headers)
        headers.set('link', `<${other.url}/repos/acme/edge/issues?page=2>; rel="next"`)
        return new Response(await answer.text(), { status: answer.status, headers })
      },
    })
    const error = await failure(spy.getAll('/repos/acme/edge/issues?per_page=2'))
    expect(error.cls).toBe('other')
    expect(other.requests).toEqual([])
    expect(real.length).toBe(1)
  } finally {
    await other.close()
  }
})

test('the token is scrubbed from error text', async () => {
  expect(scrub(`bad ${FAKE_TOKEN} and ${FAKE_TOKEN}`, FAKE_TOKEN)).toBe('bad *** and ***')
  const echoing = createClient({
    apiUrl: fake.url,
    token: FAKE_TOKEN,
    timeoutMs: 2000,
    fetch: () => Promise.reject(new TypeError(`fetch failed for ${FAKE_TOKEN}`)),
  })
  const error = await failure(echoing.get('/repos/acme/edge'))
  expect(error.message).not.toContain(FAKE_TOKEN)
})

test('apiUrl is api.github.com or a loopback address with a port, and nothing else', () => {
  expect(checkApiUrl('https://api.github.com')).toBe('https://api.github.com')
  expect(checkApiUrl('https://api.github.com/')).toBe('https://api.github.com')
  expect(checkApiUrl('http://127.0.0.1:4010')).toBe('http://127.0.0.1:4010')
  expect(checkApiUrl('http://localhost:4010')).toBe('http://localhost:4010')
  for (const bad of [
    'https://example.com',
    'http://api.github.com',
    'https://api.github.com.evil.example',
    'https://user:pw@api.github.com',
    'https://api.github.com/enterprise',
    'http://127.0.0.1',
    'http://localhost.evil.example:4010',
    'http://10.0.0.1:4010',
    'ftp://127.0.0.1:4010',
    'not a url',
    '',
  ]) {
    expect(() => checkApiUrl(bad), bad).toThrow(/apiUrl/)
  }
})

test('after an answer that used up the limit, no request is sent until the reset time', async () => {
  fake.remaining = 0
  const clock = { now: 1893455000_000 }
  const limited = createClient({ apiUrl: fake.url, token: FAKE_TOKEN, timeoutMs: 2000, now: () => clock.now })
  await limited.get('/repos/acme/edge')
  const sent = fake.requests.length
  const error = await failure(limited.get('/repos/acme/edge'))
  expect(error.cls).toBe('rate_limit')
  expect(error.resetAt).toBe(1893456000)
  expect(fake.requests).toHaveLength(sent)
  clock.now = 1893456001_000
  await limited.get('/repos/acme/edge')
  expect(fake.requests).toHaveLength(sent + 1)
})

test('a list longer than maxPages fails as TooManyPages, and one of exactly maxPages is whole', async () => {
  const { items } = await client.getAll('/repos/acme/edge/issues?per_page=2', { maxPages: 3 })
  expect(items).toHaveLength(5)
  const error = await client.getAll('/repos/acme/edge/issues?per_page=2', { maxPages: 2 }).then(
    () => undefined,
    (thrown: unknown) => thrown,
  )
  expect(error).toBeInstanceOf(TooManyPages)
  expect((error as TooManyPages).cls).toBe('other')
  expect((error as TooManyPages).message).toContain('more than 2 pages')
})
