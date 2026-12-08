import { afterEach, beforeEach, expect, test } from 'vitest'
import { FAKE_TOKEN } from './support/fake-gh.ts'
import { fixture, projectOf, projectOwner, startFakeGithub, textField } from './support/fake-github.ts'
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

const LOOKUP = 'query ProjectLookup($owner: String!, $number: Int!, $field: String!) { x }'

const lookup = async (owner: string, number: number, field = 'Status') => {
  return (await (await send(LOOKUP, { owner, number, field })).json()) as {
    data: Record<string, any>
    errors?: Array<{ type: string; path: string[] }>
  }
}

test('ProjectLookup answers a project of an organisation, with its Status field and the options', async () => {
  fake.scopes = 'repo, project'
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  const body = await lookup('acme', 3)
  expect(body.data.user).toBeNull()
  expect(body.data.organization.projectV2).toEqual({
    id: 'PVT_kwDOAcme01',
    title: 'Edge board',
    field: {
      __typename: 'ProjectV2SingleSelectField',
      id: 'PVTSSF_status01',
      name: 'Status',
      options: [
        { id: 'opt_todo', name: 'Todo' },
        { id: 'opt_doing', name: 'In Progress' },
        { id: 'opt_done', name: 'Done' },
      ],
    },
  })
  expect(body.errors).toEqual([expect.objectContaining({ type: 'NOT_FOUND', path: ['user'] })])
})

test('ProjectLookup answers a project of a user on the other side, whatever the case of the login', async () => {
  fake.scopes = 'repo, project'
  fake.owners.set('octocat', projectOwner('user', { 1: projectOf(fixture('project-user')) }))
  const body = await lookup('OctoCat', 1)
  expect(body.data.organization).toBeNull()
  expect(body.data.user.projectV2.title).toBe('Personal board')
  expect(body.errors).toEqual([expect.objectContaining({ type: 'NOT_FOUND', path: ['organization'] })])
})

test('ProjectLookup of a number the owner lacks is NOT_FOUND, and of no owner is null both ways', async () => {
  fake.scopes = 'repo, project'
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  const missing = await lookup('acme', 9)
  expect(missing.data.organization).toEqual({ projectV2: null })
  expect(missing.errors?.map((error) => error.type)).toEqual(['NOT_FOUND', 'NOT_FOUND'])
  const nobody = await lookup('nobody', 1)
  expect(nobody.data).toEqual({ user: null, organization: null })
})

test('ProjectLookup of a field the project lacks is null; of a text field it is a field with no options', async () => {
  const nodes = [textField('Status'), textField('Notes')]
  fake.scopes = 'repo, project'
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({ fields: { nodes } }) }))
  expect((await lookup('acme', 3, 'Missing')).data.organization.projectV2.field).toBeNull()
  expect((await lookup('acme', 3)).data.organization.projectV2.field).toEqual({
    __typename: 'ProjectV2Field',
    id: 'PVTF_Status',
    name: 'Status',
  })
})

test('ProjectLookup refuses a classic token with no Projects scope, and a project marked refused', async () => {
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf(), 4: projectOf({}, true) }))
  fake.scopes = 'repo'
  expect((await lookup('acme', 3)).errors?.[0]?.type).toBe('INSUFFICIENT_SCOPES')
  fake.scopes = 'repo, read:project'
  expect((await lookup('acme', 3)).data.organization.projectV2.id).toBe('PVT_kwDOAcme01')
  fake.scopes = null
  const refused = await lookup('acme', 4)
  expect(refused.data.organization.projectV2).toBeNull()
  expect(refused.errors?.some((error) => error.type === 'FORBIDDEN')).toBe(true)
})

test('graphqlSendsScopes false leaves the scopes off a GraphQL answer only, and GET /user carries them', async () => {
  fake.scopes = 'repo, project'
  fake.graphqlSendsScopes = false
  expect((await send(LOOKUP, { owner: 'a', number: 1, field: 'Status' })).headers.get('x-oauth-scopes')).toBeNull()
  const user = await fetch(`${fake.url}/user`, { headers: { authorization: `Bearer ${FAKE_TOKEN}` } })
  expect(user.status).toBe(200)
  expect(user.headers.get('x-oauth-scopes')).toBe('repo, project')
})
