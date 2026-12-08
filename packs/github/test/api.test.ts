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

// GraphQL. What GitHub answers is not recorded here: the fake's shapes (an `errors` body in a 200, its `type`
// words, the `rateLimit` fields, `X-OAuth-Scopes` on a GraphQL answer) are inferred from GitHub's documentation, and
// the owner's live run (ts-0302-kg, ts-0301-qy) is where they are compared with the real answers.

const PING = 'query Ping($who: String!) { viewer { login } rateLimit { cost limit remaining resetAt } }'

const asked = (operation: string) => fake.requests.filter((request) => request.operation === operation)

test('graphql posts the query and its variables to /graphql and returns the data and the scopes', async () => {
  fake.operations.Ping = (variables) => ({ data: { viewer: { login: String(variables.who) } } })
  const answer = await client.graphql(PING, { who: 'octo' })
  expect(answer.data).toEqual({ viewer: { login: 'octo' } })
  expect(answer.scopes).toEqual(['repo'])
  expect(answer.errors).toEqual([])
  const [sent] = asked('Ping')
  expect(sent?.method).toBe('POST')
  expect(sent?.path).toBe('/graphql')
  expect(sent?.body).toEqual({ query: PING, variables: { who: 'octo' } })
  expect(sent?.headers.authorization).toBe(`Bearer ${FAKE_TOKEN}`)
})

test.each([
  ['read:project, repo', ['read:project', 'repo']],
  ['', []],
  [null, null],
])('graphql reads the scopes of its answer (header %j)', async (header, scopes) => {
  fake.operations.Ping = () => ({ data: { viewer: { login: 'octo' } } })
  fake.scopes = header
  expect((await client.graphql(PING, { who: 'octo' })).scopes).toEqual(scopes)
})

test('graphql refuses a redirect and the token goes nowhere but the apiUrl origin', async () => {
  const other = await startFakeGithub()
  try {
    fake.redirectTo = `${other.url}/graphql`
    const error = await failure(client.graphql(PING, { who: 'octo' }))
    expect(error.cls).toBe('missing')
    expect(error.status).toBe(307)
    expect(other.requests).toEqual([])
    expect(fake.requests.every((request) => request.headers.authorization === `Bearer ${FAKE_TOKEN}`)).toBe(true)
  } finally {
    await other.close()
  }
})

test('graphql keeps the token out of an error, a text GitHub echoes and the request it sent', async () => {
  fake.operations.Ping = () => ({ errors: [{ type: 'OTHER', message: `bad ${FAKE_TOKEN} and ${FAKE_TOKEN}` }] })
  const error = await failure(client.graphql(PING, { who: 'octo' }))
  for (const text of [error.message, error.said, error.stack ?? '']) expect(text).not.toContain(FAKE_TOKEN)
  expect(error.said).toBe('bad *** and ***')
  expect(JSON.stringify(asked('Ping').map((request) => request.body))).not.toContain(FAKE_TOKEN)
  const echoing = createClient({
    apiUrl: fake.url,
    token: FAKE_TOKEN,
    timeoutMs: 2000,
    fetch: () => Promise.reject(new TypeError(`fetch failed for ${FAKE_TOKEN}`)),
  })
  expect((await failure(echoing.graphql(PING, { who: 'octo' }))).message).not.toContain(FAKE_TOKEN)
})

const SCOPE_WORDS = 'Your token has not been granted the required scopes'
const NOT_FOUND_WORDS = "Could not resolve to a User with the login of 'ghost'."
test.each([
  ['an insufficient-scopes type', { type: 'INSUFFICIENT_SCOPES', message: "'items' needs read:project" }, 'auth'],
  ['words that say the token lacks a scope', { type: null, message: SCOPE_WORDS }, 'auth'],
  ['a not-found type', { type: 'NOT_FOUND', message: NOT_FOUND_WORDS }, 'missing'],
  ['words that say it could not resolve', { type: null, message: NOT_FOUND_WORDS }, 'missing'],
  ['a rate-limited type', { type: 'RATE_LIMITED', message: 'API rate limit exceeded for user ID 1.' }, 'rate_limit'],
  ['any other error', { type: 'SERVICE_UNAVAILABLE', message: 'Something went wrong' }, 'other'],
])('a 200 body with %s and no data is an ApiError of class %s', async (_name, error, cls) => {
  fake.operations.Ping = () => ({ errors: [error] })
  const thrown = await failure(client.graphql(PING, { who: 'octo' }))
  expect(thrown.cls).toBe(cls)
  expect(thrown.status).toBe(200)
  expect(thrown.said).toBe(error.message)
  expect(thrown.scopes).toEqual(['repo'])
})

test('a rate-limited body carries the reset time GitHub gave in its headers', async () => {
  fake.operations.Ping = () => ({ errors: [{ type: 'RATE_LIMITED', message: 'API rate limit exceeded' }] })
  expect((await failure(client.graphql(PING, { who: 'octo' }))).resetAt).toBe(1893456000)
})

test('GitHub words in an error are cut to a short text', async () => {
  fake.operations.Ping = () => ({ errors: [{ type: 'OTHER', message: 'x'.repeat(5000) }] })
  const error = await failure(client.graphql(PING, { who: 'octo' }))
  expect(error.said.length).toBeLessThanOrEqual(300)
  expect(error.message.length).toBeLessThan(400)
})

test('graphql with errors and null data is an error; the first words of every error are kept', async () => {
  fake.operations.Ping = () => ({
    data: null,
    errors: [
      { type: 'NOT_FOUND', message: 'first' },
      { type: 'OTHER', message: 'second' },
    ],
  })
  const error = await failure(client.graphql(PING, { who: 'octo' }))
  expect(error.cls).toBe('missing')
  expect(error.said).toBe('first; second')
})

test('graphql with data and errors returns both: the caller decides what a partial answer means', async () => {
  fake.operations.Ping = () => ({
    data: { user: null },
    errors: [{ type: 'NOT_FOUND', message: 'Could not resolve to a User', path: ['user'] }],
  })
  const answer = await client.graphql(PING, { who: 'octo' })
  expect(answer.data).toEqual({ user: null })
  expect(answer.errors).toEqual([{ type: 'NOT_FOUND', message: 'Could not resolve to a User', path: ['user'] }])
})

test('a 200 body with neither data nor errors is other', async () => {
  fake.operations.Ping = () => ({})
  expect((await failure(client.graphql(PING, { who: 'octo' }))).cls).toBe('other')
})

test('graphql: a 401 is auth', async () => {
  const bad = createClient({ apiUrl: fake.url, token: 'some-other-token', timeoutMs: 2000 })
  const error = await failure(bad.graphql(PING, { who: 'octo' }))
  expect(error.cls).toBe('auth')
  expect(error.status).toBe(401)
})

test.each([
  ['a 429', { status: 429 }, null],
  ['a 403 with nothing left', { status: 403, rateLimited: true }, 1893456000],
])('graphql: %s is rate_limit', async (_name, failWith, resetAt) => {
  fake.failWith = failWith
  const error = await failure(client.graphql(PING, { who: 'octo' }))
  expect(error.cls).toBe('rate_limit')
  expect(error.status).toBe(failWith.status)
  if (resetAt !== null) expect(error.resetAt).toBe(resetAt)
})

test('graphql: any other 403 and a 500 are other', async () => {
  for (const status of [403, 500]) {
    fake.failWith = { status }
    const error = await failure(client.graphql(PING, { who: 'octo' }))
    expect(error.cls).toBe('other')
    expect(error.status).toBe(status)
  }
})

test('graphql: a refused connection is network, and so is a server that does not answer in time', async () => {
  fake.delayMs = 3000
  const slow = createClient({ apiUrl: fake.url, token: FAKE_TOKEN, timeoutMs: 100 })
  const timedOut = await failure(slow.graphql(PING, { who: 'octo' }))
  expect(timedOut.cls).toBe('network')
  expect(timedOut.message).toContain('timed out')
  const url = fake.url
  await fake.close()
  expect((await failure(createClient({ apiUrl: url, token: FAKE_TOKEN }).graphql(PING, { who: 'octo' }))).cls).toBe(
    'network',
  )
})

test('graphql reads the cost and the points left from the query and keeps them with the rate limit', async () => {
  fake.operations.Ping = () => ({
    data: {
      viewer: { login: 'octo' },
      rateLimit: { cost: 2, limit: 5000, remaining: 4990, resetAt: '2030-01-02T00:00:00Z' },
    },
  })
  await client.graphql(PING, { who: 'octo' })
  expect(client.rateLimit()).toEqual({ cost: 2, limit: 5000, remaining: 4990, resetAt: 1893542400 })
})

test('a graphql query with no rateLimit leaves the headers as the rate limit, with no cost', async () => {
  fake.operations.Ping = () => ({ data: { viewer: { login: 'octo' } } })
  await client.graphql(PING, { who: 'octo' })
  expect(client.rateLimit()).toEqual({ limit: 5000, remaining: 4999, resetAt: 1893456000 })
})

test('after a graphql answer that used up the points, no request is sent until the reset time', async () => {
  fake.operations.Ping = () => ({
    data: { rateLimit: { cost: 1, limit: 5000, remaining: 0, resetAt: '2030-01-01T00:00:00Z' } },
  })
  const clock = { now: 1893455000_000 }
  const limited = createClient({ apiUrl: fake.url, token: FAKE_TOKEN, timeoutMs: 2000, now: () => clock.now })
  await limited.graphql(PING, { who: 'octo' })
  const error = await failure(limited.graphql(PING, { who: 'octo' }))
  expect(error.cls).toBe('rate_limit')
  expect(error.resetAt).toBe(1893456000)
  expect(asked('Ping')).toHaveLength(1)
  clock.now = 1893456001_000
  await limited.graphql(PING, { who: 'octo' })
  expect(asked('Ping')).toHaveLength(2)
})
