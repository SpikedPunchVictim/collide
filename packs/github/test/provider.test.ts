import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { effectiveRepos, githubProvider } from '../src/provider.ts'
import { writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import { publicRepo, startFakeGithub } from './support/fake-github.ts'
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
  await expect(handlers.list({}, notify)).resolves.toEqual({ tasks: [] })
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

test('the effective set: repos, else the origin, else nothing, and the origin alone is quiet', () => {
  expect(effectiveRepos({ origin: 'acme/a', repos: ['acme/b', 'acme/c'] })).toEqual({
    repos: ['acme/b', 'acme/c'],
    quiet: false,
  })
  expect(effectiveRepos({ origin: 'acme/a', repos: [] })).toEqual({ repos: ['acme/a'], quiet: true })
  expect(effectiveRepos({ origin: null, repos: [] })).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos(undefined)).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos(null)).toEqual({ repos: [], quiet: false })
  expect(effectiveRepos({ origin: 'a b/c', repos: ['x/../y', '../x/y'] })).toEqual({ repos: [], quiet: false })
})
