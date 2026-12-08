import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { effectiveRepos, githubProvider, githubSource } from '../src/provider.ts'
import { writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import { fixture, issueOf, projectOf, projectOwner, publicRepo, startFakeGithub } from './support/fake-github.ts'
import type { FakeGithub } from './support/fake-github.ts'

let folder = ''
let gh: FakeGh
let fake: FakeGithub

beforeEach(async () => {
  folder = mkdtempSync(join(tmpdir(), 'github-provider-'))
  gh = writeFakeGh(folder)
  fake = await startFakeGithub({ 'acme/edge': publicRepo() })
})

afterEach(async () => {
  await fake.close()
  rmSync(folder, { recursive: true, force: true })
})

const sent: Array<{ method: string; params: Record<string, unknown> }> = []
const notify = (method: string, params: unknown) =>
    void sent.push({ method, params: params as Record<string, unknown> })
const later = () => new Promise((resolve) => setImmediate(resolve))

const open = () => {
  sent.length = 0
  const handlers = githubProvider({ env: { PATH: `${gh.bin}:/usr/bin:/bin` } })
  const initialize = (board: { origin: string | null; repos: string[] } = { origin: null, repos: ['acme/edge'] }) =>
    handlers.initialize({ config: { apiUrl: fake.url }, root: folder, board }, notify)
  return { handlers, initialize }
}

test('a list after the person signs in again recovers in the same process, with no restart', async () => {
  gh.setMode('expired')
  const { handlers, initialize } = open()
  await initialize()
  await expect(handlers.list({}, notify)).rejects.toThrow('run `gh auth login`')
  gh.setMode('ok')
  const { tasks } = await handlers.list({}, notify)
  expect(tasks).toHaveLength(5)
})

test('the stale notice goes once for one failure and again for a different one', async () => {
  gh.setMode('expired')
  const { handlers, initialize } = open()
  await initialize()
  await handlers.watch?.({ checkouts: [] }, notify)
  await later()
  await expect(handlers.list({}, notify)).rejects.toThrow()
  await expect(handlers.list({}, notify)).rejects.toThrow()
  await later()
  expect(sent.map((message) => message.method)).toEqual(['source.stale'])
  gh.setMode('ok')
  fake.failWith = { status: 403, rateLimited: true }
  await expect(handlers.list({}, notify)).rejects.toThrow('rate limit')
  await later()
  expect(sent.map((message) => message.params.cause)).toEqual(['auth', 'rate_limit'])
})

test('a failing list says why before it fails, with no watch started', async () => {
  gh.setMode('expired')
  const { handlers, initialize } = open()
  await initialize()
  await expect(handlers.list({}, notify)).rejects.toThrow('run `gh auth login`')
  expect(sent).toEqual([
    { method: 'source.stale', params: { reason: expect.stringContaining('gh auth login'), cause: 'auth' } },
  ])
})

test('the notice of a board known only by its origin is quiet, and the later watch does not repeat it', async () => {
  gh.setMode('expired')
  const { handlers, initialize } = open()
  await initialize({ origin: 'acme/edge', repos: [] })
  await expect(handlers.list({}, notify)).rejects.toThrow()
  await handlers.watch?.({ checkouts: [] }, notify)
  await later()
  expect(sent.map((message) => [message.method, message.params.cause, message.params.quiet])).toEqual([
    ['source.stale', 'auth', true],
  ])
})

test('with no repository nothing is checked again by list, watch or get', async () => {
  const handlers = githubProvider({ env: { PATH: `${gh.bin}:/usr/bin:/bin` } })
  await handlers.initialize({ config: { apiUrl: fake.url }, root: folder, board: { origin: null, repos: [] } }, notify)
  await handlers.watch?.({ checkouts: [] }, notify)
  await handlers.list({}, notify)
  await handlers.get({ id: 'acme/edge#1' }, notify)
  expect(gh.calls()).toEqual([])
  expect(fake.requests).toEqual([])
})

const listed = async (handlers: ReturnType<typeof open>['handlers']) => (await handlers.list({}, notify)).tasks

test('a list that fails after a good check says why first, then fails, and the next good list clears it', async () => {
  const { handlers, initialize } = open()
  await initialize()
  fake.failWith = { status: 401 }
  await expect(handlers.list({}, notify)).rejects.toThrow('rejected the token')
  expect(sent.map((message) => message.params.cause)).toEqual(['auth'])
  // The same failure again does not repeat the notice.
  await expect(handlers.list({}, notify)).rejects.toThrow()
  expect(sent).toHaveLength(1)
  fake.failWith = null
  expect(await listed(handlers)).toHaveLength(5)
  // Once it has recovered, the same failure is told again.
  fake.failWith = { status: 401 }
  await expect(handlers.list({}, notify)).rejects.toThrow()
  expect(sent.map((message) => message.params.cause)).toEqual(['auth', 'auth'])
})

test('a server that goes away between the check and the list is cause network', async () => {
  const { handlers, initialize } = open()
  await initialize()
  await fake.close()
  await expect(handlers.list({}, notify)).rejects.toThrow('could not be reached')
  expect(sent.map((message) => message.params.cause)).toEqual(['network'])
  fake = await startFakeGithub({})
})

test('a rate limit seen by one list is refused by the next without asking, until the reset time passes', async () => {
  sent.length = 0
  fake.remaining = 0
  const clock = { now: Date.UTC(2029, 11, 31) }
  const handlers = githubProvider({ env: { PATH: `${gh.bin}:/usr/bin:/bin` }, now: () => clock.now })
  const board = { origin: null, repos: ['acme/edge'] }
  await handlers.initialize({ config: { apiUrl: fake.url }, root: folder, board }, notify)
  const asked = fake.requests.length
  await expect(handlers.list({}, notify)).rejects.toThrow('rate limit')
  expect(fake.requests).toHaveLength(asked)
  expect(sent[0]?.params).toMatchObject({ cause: 'rate_limit', reason: expect.stringContaining('2030-01-01T00:00:00') })
  clock.now = Date.UTC(2030, 0, 1, 0, 0, 1)
  expect(await listed(handlers)).toHaveLength(5)
})

test('a malformed issue fails the whole list, as cause other', async () => {
  fake.repos.set('acme/edge', publicRepo([{ number: 1, state: 'open' }]))
  const { handlers, initialize } = open()
  await initialize()
  await expect(handlers.list({}, notify)).rejects.toThrow('title')
  expect(sent.map((message) => message.params.cause)).toEqual(['other'])
})

test('the closed window starts closedDays before the clock of the provider, on closed_at', async () => {
  const clock = Date.UTC(2026, 11, 7)
  const day = 86_400_000
  const at = (days: number) => new Date(clock - days * day).toISOString().replace(/\.\d{3}Z$/, 'Z')
  fake.repos.set('acme/edge', publicRepo([
    issueOf('acme/edge', 2, { state: 'closed', closed_at: at(29), updated_at: at(29) }),
    issueOf('acme/edge', 1, { state: 'closed', closed_at: at(31), updated_at: at(31) }),
  ]))
  const handlers = githubProvider({ env: { PATH: `${gh.bin}:/usr/bin:/bin` }, now: () => clock })
  const board = { origin: 'acme/edge', repos: [] }
  await handlers.initialize({ config: { apiUrl: fake.url }, root: folder, board }, notify)
  expect((await handlers.list({}, notify)).tasks.map((task) => task.id)).toEqual(['acme/edge#2'])
})

test('the effective set: repos, else the origin, else nothing, and the origin alone is quiet', () => {
  expect(effectiveRepos({ origin: 'acme/a', repos: ['acme/b', 'acme/c'] })).toEqual({
    repos: ['acme/b', 'acme/c'],
    quiet: false,
  })
  expect(effectiveRepos({ origin: 'acme/a', repos: [] })).toEqual({ repos: ['acme/a'], quiet: true })
  expect(effectiveRepos({ origin: null, repos: [] })).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos(undefined)).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos(null)).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos({ origin: null, repos: ['acme/a', 'Acme/A', 'acme/b'] })).toEqual({
    repos: ['acme/a', 'acme/b'],
    quiet: false,
  })
  expect(effectiveRepos({ origin: 'a b/c', repos: ['x/../y', '../x/y'] })).toEqual({ repos: [], quiet: false })
})

test('the effective set with projects: the origin is not added when projects are named and no repos are', () => {
  const projects = [{ owner: 'acme', number: 3 }]
  expect(effectiveRepos({ origin: 'acme/a', repos: [], projects })).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos({ origin: null, repos: [], projects })).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos({ origin: 'acme/a', repos: ['acme/b'], projects })).toEqual({ repos: ['acme/b'], quiet: false })
  expect(effectiveRepos({ origin: 'acme/a', repos: [], projects: [] })).toEqual({ repos: ['acme/a'], quiet: true })
  expect(effectiveRepos({ origin: 'acme/a', repos: [] })).toEqual({ repos: ['acme/a'], quiet: true })
})

const projectSource = () => {
  sent.length = 0
  const source = githubSource({ env: { PATH: `${gh.bin}:/usr/bin:/bin` } })
  const initialize = (projects: Array<{ owner: string; number: number }>, extra: object = {}) =>
    source.handlers.initialize(
      { config: { apiUrl: fake.url }, root: folder, board: { origin: null, repos: [], projects, ...extra } },
      notify,
    )
  return { source, initialize }
}

const seed = (scopes: string | null) => {
  fake.scopes = scopes
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf() }))
  fake.owners.set('octocat', projectOwner('user', { 1: projectOf(fixture('project-user')) }))
}

test('the source keeps what it found of each project: ids, the field, and the options by id and name', async () => {
  seed('repo, project')
  const { source, initialize } = projectSource()
  await initialize([{ owner: 'acme', number: 3 }, { owner: 'octocat', number: 1 }])
  expect(source.projectsFound()).toEqual([
    {
      owner: 'acme',
      number: 3,
      id: 'PVT_kwDOAcme01',
      title: 'Edge board',
      field: {
        id: 'PVTSSF_status01',
        name: 'Status',
        options: [
          { id: 'opt_todo', name: 'Todo' },
          { id: 'opt_doing', name: 'In Progress' },
          { id: 'opt_done', name: 'Done' },
        ],
      },
    },
    {
      owner: 'octocat',
      number: 1,
      id: 'PVT_kwHOUser01',
      title: 'Personal board',
      field: {
        id: 'PVTSSF_ustatus01',
        name: 'Status',
        options: [
          { id: 'uopt_todo', name: 'Todo' },
          { id: 'uopt_done', name: 'Done' },
        ],
      },
    },
  ])
  source.stop()
})

test('a source that is stale keeps nothing, and a recheck after the fix finds the projects again', async () => {
  seed('repo')
  const { source, initialize } = projectSource()
  await initialize([{ owner: 'acme', number: 3 }])
  expect(source.projectsFound()).toEqual([])
  await expect(source.handlers.list({}, notify)).rejects.toThrow('gh auth refresh -s project')
  expect(sent.map((message) => message.params.cause)).toEqual(['auth'])
  fake.scopes = 'repo, project'
  // The project's own items now come with the list: an issue and a draft of the fake's project 3.
  const listed = await source.handlers.list({}, notify)
  expect(listed.tasks.map((task) => task.kind)).toEqual(['issue', 'draft'])
  expect(source.projectsFound().map((project) => project.id)).toEqual(['PVT_kwDOAcme01'])
  source.stop()
})

test('initialize reads the projects again: a changed option shows, and a new board forgets the old one', async () => {
  seed('repo, project')
  const { source, initialize } = projectSource()
  await initialize([{ owner: 'acme', number: 3 }])
  const options = [{ id: 'o9', name: 'New' }]
  const nodes = [{ __typename: 'ProjectV2SingleSelectField', id: 'F2', name: 'Status', options }]
  fake.owners.set('acme', projectOwner('organization', { 3: projectOf({ fields: { nodes } }) }))
  await initialize([{ owner: 'acme', number: 3 }])
  expect(source.projectsFound()[0]?.field).toEqual({ id: 'F2', name: 'Status', options })
  await initialize([])
  expect(source.projectsFound()).toEqual([])
  source.stop()
})

test('a project is named acme/projects/3 in every reason, and the token is in none', async () => {
  seed('repo')
  const { source, initialize } = projectSource()
  await initialize([{ owner: 'acme', number: 3 }])
  await expect(source.handlers.list({}, notify)).rejects.toThrow(/acme\/projects\/3/)
  expect(JSON.stringify(sent)).not.toContain('fake-token-for-tests')
  source.stop()
})

test('a project named twice, with another case, is looked up once', async () => {
  seed('repo, project')
  const { source, initialize } = projectSource()
  await initialize([{ owner: 'acme', number: 3 }, { owner: 'ACME', number: 3 }])
  expect(fake.graphqlCalls('ProjectLookup')).toHaveLength(1)
  expect(source.projectsFound()).toHaveLength(1)
  source.stop()
})
