import { afterEach, beforeEach, expect, test } from 'vitest'
import { FAKE_TOKEN } from './support/fake-gh.ts'
import { fixture, startFakeGithub } from './support/fake-github.ts'
import type { FakeGithub } from './support/fake-github.ts'

// The GraphQL half of the fake API. Its answers are hand-written from GitHub's documented shapes (inferred, to be
// compared with GitHub's real answers in the owner's live run).

let fake: FakeGithub

beforeEach(async () => {
  fake = await startFakeGithub()
})

afterEach(() => fake.close())

const send = (query: string, variables: object = {}, token = FAKE_TOKEN): Promise<Response> =>
  fetch(`${fake.url}/graphql`, {
    method: 'POST',
    headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
    body: JSON.stringify({ query, variables }),
  })

test('it answers a named operation from the table, with the variables of the request', async () => {
  fake.operations.ReadProject = (variables) => ({ data: { project: { number: variables.number } } })
  const answer = await send('query ReadProject($number: Int!) { project(number: $number) { number } }', { number: 3 })
  expect(answer.status).toBe(200)
  expect(await answer.json()).toEqual({ data: { project: { number: 3 } } })
})

test('it answers by the operation name in the text, not by what else the text says', async () => {
  fake.operations.First = () => ({ data: { which: 'first' } })
  fake.operations.Second = () => ({ data: { which: 'second' } })
  const answer = await send('# query Second\nmutation First { x }')
  expect(await answer.json()).toEqual({ data: { which: 'first' } })
})

test('it logs the operation and the variables of each request', async () => {
  fake.operations.Ping = () => ({ data: {} })
  await send('query Ping($a: Int) { x }', { a: 1 })
  const [logged] = fake.requests
  expect(logged?.operation).toBe('Ping')
  expect(logged?.variables).toEqual({ a: 1 })
  expect(fake.graphqlCalls('Ping')).toHaveLength(1)
  expect(fake.graphqlCalls('Other')).toHaveLength(0)
})

test('a test can make it answer an error body in a 200', async () => {
  fake.operations.Ping = () => ({ errors: [{ type: 'NOT_FOUND', message: 'gone', path: ['x'] }] })
  const answer = await send('query Ping { x }')
  expect(answer.status).toBe(200)
  expect(await answer.json()).toEqual({ errors: [{ type: 'NOT_FOUND', message: 'gone', path: ['x'] }] })
})

test('an operation with no table fails the test loudly: the answer is a 500 and closing the fake throws', async () => {
  const answer = await send('query Unlisted { x }')
  expect(answer.status).toBe(500)
  expect(JSON.stringify(await answer.json())).toContain('Unlisted')
  await expect(fake.close()).rejects.toThrow(/no table for the GraphQL operation "Unlisted"/)
})

test('a query with no operation name is also an operation with no table', async () => {
  expect((await send('{ viewer { login } }')).status).toBe(500)
  await expect(fake.close()).rejects.toThrow(/no table for the GraphQL operation "\(none\)"/)
})

test('it sends the scopes of the token as for REST, and none when the token has none', async () => {
  fake.operations.Ping = () => ({ data: {} })
  fake.scopes = 'read:project'
  expect((await send('query Ping { x }')).headers.get('x-oauth-scopes')).toBe('read:project')
  fake.scopes = null
  expect((await send('query Ping { x }')).headers.get('x-oauth-scopes')).toBeNull()
})

test('a request with another token is a 401, as for REST', async () => {
  fake.operations.Ping = () => ({ data: {} })
  expect((await send('query Ping { x }', {}, 'some-other-token')).status).toBe(401)
})

test('failWith answers a GraphQL request with its HTTP status', async () => {
  fake.operations.Ping = () => ({ data: {} })
  fake.failWith = { status: 502 }
  expect((await send('query Ping { x }')).status).toBe(502)
})

test('a held GraphQL answer waits for its release, and a REST answer does not', async () => {
  fake.operations.Ping = () => ({ data: { done: true } })
  let release = () => {}
  fake.holdGraphql = new Promise<void>((resolve) => {
    release = resolve
  })
  const pending = send('query Ping { x }')
  const rest = await fetch(`${fake.url}/repos/acme/none`, { headers: { authorization: `Bearer ${FAKE_TOKEN}` } })
  expect(rest.status).toBe(404)
  const wait = new Promise((resolve) => setTimeout(() => resolve('held'), 200))
  const settled = await Promise.race([pending.then(() => 'answered'), wait])
  expect(settled).toBe('held')
  release()
  expect(await (await pending).json()).toEqual({ data: { done: true } })
})

test('the small project fixture is served by an operation, and no fixture key leaks', async () => {
  fake.operations.ReadProject = () => ({ data: { project: fixture('project-small') } })
  const body = (await (await send('query ReadProject { project { id } }')).json()) as {
    data: { project: { number: number; title: string; items: { nodes: unknown[] } } }
  }
  expect(body.data.project).toMatchObject({ number: 3, title: 'Edge board' })
  expect(body.data.project.items.nodes).toHaveLength(2)
  expect(JSON.stringify(body)).not.toContain('_follows')
})
