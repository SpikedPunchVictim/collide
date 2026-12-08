// The writes of the GitHub pack (ts-0175-gz): `setStatus` and `comment`, over stdio against the fake API, which counts
// its requests by method. GitHub has no conditional write, so the version check is a read before the write: no test
// here claims to catch a change that lands between that read and the PATCH. The last part (ts-0297-jv) is the write
// of a Projects item's Status field: its GraphQL shapes are the fake's, inferred from GitHub's documentation.
import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, test } from 'vitest'
import { FAKE_TOKEN, writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'
import {
  changeItem,
  issueOf,
  itemsOf,
  privateRepo,
  projectOf,
  projectOwner,
  publicRepo,
  pullOf,
  shopProject,
  startFakeGithub,
} from './support/fake-github.ts'
import type { FakeGithub, FakeProject, FakeRepo } from './support/fake-github.ts'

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

// A Status write on a Projects item (ts-0297-jv). The board reads `acme/edge` and names `acme` project 3:
// acme/edge#1 is In Progress there, and a draft has no Status value. The two halves of an issue's version differ
// on purpose.
const ORG3 = { owner: 'acme', number: 3 }
const DRAFT = 'acme/projects/3/draft/PVTI_item02'
const DRAFT_AT = '2026-11-03T10:00:00Z'
const ISSUE_AT = '2026-11-04T08:00:00Z'
const ITEM_AT = '2026-11-02T10:00:00Z'
const JOINED = `${ISSUE_AT}|${ITEM_AT}`
const PROJECT_ID = 'PVT_kwDOAcme01'
const FIELD_ID = 'PVTSSF_status01'

/** The fake's project 3 of `acme` for a token that reads and writes it, with issue 1 as GitHub and the item say. */
function seedProject(scopes: string | null = 'repo, project'): FakeProject {
  fake.scopes = scopes
  const project = projectOf()
  fake.owners.set('acme', projectOwner('organization', { 3: project }))
  issue(edge, 1).updated_at = ISSUE_AT
  itemsOf(project)[0]!.content.updatedAt = ISSUE_AT
  return project
}

/** Adds an option to the Status field of the fixture project. */
function addOption(project: FakeProject, id: string, name: string): void {
  const field = (project.body.fields as { nodes: Array<Record<string, any>> }).nodes[1]
  field?.options.push({ id, name })
}

const categories = (mapped: Record<string, string[]>) => ({ status_mapping: { categories: mapped } })

const startOn = (board: object) =>
  request(1, 'initialize', { config: { apiUrl: fake.url }, root: folder, board })

/** One `apply` after `initialize` of a board that reads acme/edge and names project 3. */
async function appliedOn(
  mapped: Record<string, string[]>,
  op: string,
  id: string,
  args: object,
  version: string | null,
  board: object = { origin: null, repos: ['acme/edge'], projects: [ORG3], ...categories(mapped) },
): Promise<{ result: Message; messages: Message[] }> {
  const messages = await run([startOn(board), apply(op, id, args, version ?? undefined)])
  const answer = messages.find((message) => message.id === 2)
  expect(answer?.error).toBeUndefined()
  return { result: answer?.result, messages }
}

/** The writes to the REST API: a GraphQL write is a POST too, but it is in `fake.projectWrites`. */
const restWrites = () => writes().filter((logged) => logged.path !== '/graphql')

describe('a Status write on a draft', () => {
  test('category done sets the first mapped status, and the task has the new status and version', async () => {
    const project = seedProject()
    const { result } = await appliedOn({ done: ['Done', 'Todo'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    expect(result.outcome).toBe('ok')
    expect(fake.projectWrites).toEqual([
      { project: PROJECT_ID, item: 'PVTI_item02', field: FIELD_ID, option: 'opt_done' },
    ])
    const item = itemsOf(project)[1]
    expect(item?.fieldValueByName).toEqual({ name: 'Done', optionId: 'opt_done' })
    expect(result.task).toMatchObject({ key: `github:${DRAFT}`, state: { status: 'Done', category: 'done' } })
    expect(result.task.version).toBe(item?.updatedAt)
    expect(result.task.version).not.toBe(DRAFT_AT)
    expect(result.version).toBe(result.task.version)
    expect(result.files).toEqual([])
    expect(result.items).toEqual([
      {
        key: `github:${DRAFT}`,
        version: result.version,
        from: { status: 'No status', category: 'backlog' },
        to: { status: 'Done', category: 'done' },
      },
    ])
    expect(restWrites()).toEqual([])
  })

  test('a stale item version is a conflict with the current task, and the fake saw no write', async () => {
    const project = seedProject()
    changeItem(fake, 'PVTI_item02')
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    expect(result.outcome).toBe('conflict')
    expect(result.current).toMatchObject({ key: `github:${DRAFT}`, version: itemsOf(project)[1]?.updatedAt })
    expect(result.current.version).not.toBe(DRAFT_AT)
    expect(fake.projectWrites).toEqual([])
    expect(restWrites()).toEqual([])
    expect(fake.graphqlCalls('SetStatus')).toEqual([])
  })

  test('the item is read again before the write, by GraphQL', async () => {
    seedProject()
    await appliedOn({ done: ['Done'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    // One read to check the version, one after the write for the new one.
    expect(fake.graphqlCalls('ProjectItem').map((call) => (call.variables as { item: string }).item)).toEqual([
      'PVTI_item02',
      'PVTI_item02',
    ])
    expect(fake.graphqlCalls('SetStatus')).toHaveLength(1)
  })

  test('a category the mapping has no status for is refused with words that name board.yaml', async () => {
    const project = seedProject()
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', DRAFT, { status: 'review' }, DRAFT_AT)
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('map a status for `review` in `board.yaml`')
    expect(fake.projectWrites).toEqual([])
    expect(itemsOf(project)[1]?.fieldValueByName).toBeNull()
  })

  test('a category op never writes an unmapped option, though the project has one', async () => {
    const project = seedProject()
    addOption(project, 'opt_blocked', 'Blocked')
    const mapped = { active: ['In Progress'] }
    const refused = await appliedOn(mapped, 'setStatus', DRAFT, { status: 'review' }, DRAFT_AT)
    expect(refused.result.outcome).toBe('refused')
    expect(fake.projectWrites).toEqual([])
    const written = await appliedOn(mapped, 'setStatus', DRAFT, { status: 'active' }, DRAFT_AT)
    expect(written.result.outcome).toBe('ok')
    expect(fake.projectWrites.map((write) => write.option)).toEqual(['opt_doing'])
  })

  test('a write by an unmapped option\'s own name succeeds', async () => {
    const project = seedProject()
    addOption(project, 'opt_blocked', 'Blocked')
    const { result } = await appliedOn({ active: ['In Progress'] }, 'setStatus', DRAFT, { status: 'Blocked' }, DRAFT_AT)
    expect(result.outcome).toBe('ok')
    expect(fake.projectWrites.map((write) => write.option)).toEqual(['opt_blocked'])
    expect(result.task.state).toEqual({ status: 'Blocked', category: 'backlog' })
  })

  test('an option the project no longer has is refused with its name, by category or by its own name', async () => {
    const project = seedProject()
    const gone = await appliedOn({ done: ['Shipped'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    expect(gone.result.outcome).toBe('refused')
    expect(gone.result.message).toContain('Shipped')
    const own = await appliedOn({}, 'setStatus', DRAFT, { status: 'Vanished' }, DRAFT_AT)
    expect(own.result.outcome).toBe('refused')
    expect(own.result.message).toContain('Vanished')
    expect(fake.projectWrites).toEqual([])
    expect(itemsOf(project)[1]?.fieldValueByName).toBeNull()
  })

  test('a draft already in that status answers ok with no write', async () => {
    const project = seedProject()
    changeItem(fake, 'PVTI_item02', { fieldValueByName: { name: 'Todo', optionId: 'opt_todo' }, updatedAt: DRAFT_AT })
    const { result } = await appliedOn({ ready: ['Todo'] }, 'setStatus', DRAFT, { status: 'ready' }, DRAFT_AT)
    expect(result.outcome).toBe('ok')
    expect(result.items).toEqual([])
    expect(result.task.state).toEqual({ status: 'Todo', category: 'ready' })
    expect(result.version).toBe(DRAFT_AT)
    expect(fake.projectWrites).toEqual([])
    expect(itemsOf(project)[1]?.updatedAt).toBe(DRAFT_AT)
  })

  test('No status cannot be written, and a draft that is gone is refused', async () => {
    seedProject()
    const clear = await appliedOn({}, 'setStatus', DRAFT, { status: 'No status' }, DRAFT_AT)
    expect(clear.result.outcome).toBe('refused')
    const nope = 'acme/projects/3/draft/PVTI_nope'
    const gone = await appliedOn({ done: ['Done'] }, 'setStatus', nope, { status: 'done' }, null)
    expect(gone.result).toEqual({ outcome: 'refused', message: 'the item no longer exists' })
    expect(fake.projectWrites).toEqual([])
  })

  test('a draft of a project the board does not name is refused, and nothing is asked of GitHub for it', async () => {
    seedProject()
    const { result } = await appliedOn({}, 'setStatus', 'acme/projects/9/draft/PVTI_item02', { status: 'Done' }, null)
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('acme/projects/9')
    expect(fake.graphqlCalls('ProjectItem')).toEqual([])
  })

  test('a comment on a draft is refused: a draft has no comments', async () => {
    seedProject()
    const { result } = await appliedOn({}, 'comment', DRAFT, { body: 'hi' }, null)
    expect(result).toEqual({ outcome: 'refused', message: 'a draft item has no comments' })
    expect(fake.comments).toEqual([])
    expect(fake.graphqlCalls('ProjectItem')).toEqual([])
  })

  test('state_reason goes only with closed, for a Status write too', async () => {
    seedProject()
    const { result } = await appliedOn({}, 'setStatus', DRAFT, { status: 'Done', state_reason: 'completed' }, null)
    expect(result.outcome).toBe('refused')
    expect(fake.projectWrites).toEqual([])
  })
})

describe('a Status write on an issue in a project', () => {
  test('category done sets the Status and does not close the issue', async () => {
    const project = seedProject()
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', 'acme/edge#1', { status: 'done' }, JOINED)
    expect(result.outcome).toBe('ok')
    expect(fake.projectWrites).toEqual([
      { project: PROJECT_ID, item: 'PVTI_item01', field: FIELD_ID, option: 'opt_done' },
    ])
    const item = itemsOf(project)[0]
    expect(item?.fieldValueByName).toEqual({ name: 'Done', optionId: 'opt_done' })
    expect(restWrites()).toEqual([])
    expect(issue(edge, 1).state).toBe('open')
    expect(result.task).toMatchObject({
      key: 'github:acme/edge#1',
      state: { status: 'Done', category: 'done' },
      version: `${ISSUE_AT}|${item?.updatedAt}`,
    })
    expect(result.version).toBe(result.task.version)
    expect(result.items).toEqual([
      {
        key: 'github:acme/edge#1',
        version: result.version,
        from: { status: 'In Progress', category: 'backlog' },
        to: { status: 'Done', category: 'done' },
      },
    ])
  })

  test('a Status write checks the item half of the version, and the issue half is not its business', async () => {
    seedProject()
    const stale = `old|${ITEM_AT}`
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', 'acme/edge#1', { status: 'done' }, stale)
    expect(result.outcome).toBe('ok')
    expect(fake.projectWrites).toHaveLength(1)
  })

  test('a stale item half is a conflict with the current task, and the fake saw no write', async () => {
    const project = seedProject()
    changeItem(fake, 'PVTI_item01')
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', 'acme/edge#1', { status: 'done' }, JOINED)
    expect(result.outcome).toBe('conflict')
    expect(result.current).toMatchObject({
      key: 'github:acme/edge#1',
      state: { status: 'In Progress', category: 'backlog' },
      version: `${ISSUE_AT}|${itemsOf(project)[0]?.updatedAt}`,
    })
    expect(fake.projectWrites).toEqual([])
    expect(restWrites()).toEqual([])
  })

  test('a category with no mapped status is refused naming board.yaml, and the issue is not closed', async () => {
    seedProject()
    for (const status of ['review', 'done']) {
      const { result } = await appliedOn({ active: ['In Progress'] }, 'setStatus', 'acme/edge#1', { status }, JOINED)
      expect(result.outcome).toBe('refused')
      expect(result.message).toContain(`map a status for \`${status}\` in \`board.yaml\``)
    }
    expect(fake.projectWrites).toEqual([])
    expect(restWrites()).toEqual([])
  })

  test('a write by an option\'s own name succeeds, mapped or not', async () => {
    const project = seedProject()
    addOption(project, 'opt_blocked', 'Blocked')
    const { result } = await appliedOn({}, 'setStatus', 'acme/edge#1', { status: 'Blocked' }, JOINED)
    expect(result.outcome).toBe('ok')
    expect(fake.projectWrites.map((write) => write.option)).toEqual(['opt_blocked'])
    expect(restWrites()).toEqual([])
  })

  test('an issue already in that status answers ok with no write', async () => {
    seedProject()
    const { result } = await appliedOn({}, 'setStatus', 'acme/edge#1', { status: 'In Progress' }, JOINED)
    expect(result.outcome).toBe('ok')
    expect(result.items).toEqual([])
    expect(result.task.version).toBe(JOINED)
    expect(fake.projectWrites).toEqual([])
  })

  test('closed goes by REST as in Stage 5: the version it checks is the issue half', async () => {
    const project = seedProject()
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', 'acme/edge#1', { status: 'closed' }, JOINED)
    expect(result.outcome).toBe('ok')
    expect(restWrites().map((logged) => `${logged.method} ${logged.path}`)).toEqual(['PATCH /repos/acme/edge/issues/1'])
    expect(fake.projectWrites).toEqual([])
    expect(issue(edge, 1)).toMatchObject({ state: 'closed' })
    // The issue changed and the item did not: the version has the new issue half and the same item half.
    expect(result.task.version).toBe(`${issue(edge, 1).updated_at}|${itemsOf(project)[0]?.updatedAt}`)
    expect(result.task.state.status).toBe('In Progress')
  })

  test('a stale issue half is a conflict for an issue write, whatever the item half', async () => {
    seedProject()
    const { result } = await appliedOn({}, 'setStatus', 'acme/edge#1', { status: 'closed' }, `old|${ITEM_AT}`)
    expect(result.outcome).toBe('conflict')
    expect(result.current.version).toBe(JOINED)
    expect(restWrites()).toEqual([])
  })

  test('a comment posts as in Stage 5, and the answer holds the new joined version', async () => {
    const project = seedProject()
    const { result } = await appliedOn({}, 'comment', 'acme/edge#1', { body: 'Looks fine.' }, 'whatever')
    expect(result.outcome).toBe('ok')
    expect(fake.comments).toEqual([{ repo: 'acme/edge', number: 1, body: 'Looks fine.' }])
    expect(result.task.version).toBe(`${issue(edge, 1).updated_at}|${itemsOf(project)[0]?.updatedAt}`)
    expect(result.task.state.status).toBe('In Progress')
  })

  test('an issue the project does not hold still goes by Stage 5: REST for done, no review status', async () => {
    seedProject()
    const done = await appliedOn({ done: ['Done'] }, 'setStatus', 'acme/edge#2', { status: 'ready' }, OLD)
    expect(done.result.outcome).toBe('ok')
    expect(restWrites().map((logged) => logged.path)).toEqual(['/repos/acme/edge/issues/2'])
    expect(fake.projectWrites).toEqual([])
    const review = await appliedOn({ done: ['Done'] }, 'setStatus', 'acme/edge#1', { status: 'review' }, JOINED)
    expect(review.result.outcome).toBe('refused')
  })

  test('an issue of an unread repository held by a project takes a Status write and nothing else', async () => {
    fake.scopes = 'repo, project'
    fake.owners.set('acme', projectOwner('organization', { 5: shopProject() }))
    const projects = [{ owner: 'acme', number: 5 }]
    const board = { origin: null, repos: [], projects, ...categories({ done: ['Done'] }) }
    const version = '2026-11-04T08:00:00Z|2026-11-06T10:00:00Z'
    const wrote = await appliedOn({}, 'setStatus', 'acme/shop#12', { status: 'done' }, version, board)
    expect(wrote.result.outcome).toBe('ok')
    expect(fake.projectWrites.map((write) => write.item)).toEqual(['PVTI_shop12'])
    const closed = await appliedOn({}, 'setStatus', 'acme/shop#12', { status: 'closed' }, version, board)
    expect(closed.result.outcome).toBe('refused')
    expect(closed.result.message).toContain('acme/shop')
    expect(fake.requests.some((logged) => logged.path.startsWith('/repos/'))).toBe(false)
  })
})

describe('what GitHub says to a Status write', () => {
  const refusing = (message: string, type = 'FORBIDDEN') => {
    fake.operations.SetStatus = () => ({ data: null, errors: [{ type, message }] as never })
  }

  test('a classic token without project names the scope to add', async () => {
    const project = seedProject()
    // The token had `project` when the source checked it and lost it since: the answer to the write has the scopes.
    fake.operations.SetStatus = () => {
      fake.scopes = 'repo'
      const message = 'Resource not accessible by personal access token'
      return { data: null, errors: [{ type: 'FORBIDDEN', message }] }
    }
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('gh auth refresh -s project')
    expect(result.message).toContain('acme/projects/3')
    expect(itemsOf(project)[1]?.fieldValueByName).toBeNull()
  })

  test('a fine-grained token gets the words of the project check: it needs access to the project', async () => {
    seedProject(null)
    refusing('Resource not accessible by personal access token')
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('the token needs access to the project acme/projects/3')
  })

  test('another refusal is worded as GitHub said it, cut short, and the token is not in it', async () => {
    seedProject()
    refusing(`Field is locked ${'x'.repeat(2000)} ${FAKE_TOKEN}`, 'UNPROCESSABLE')
    const { result } = await appliedOn({ done: ['Done'] }, 'setStatus', DRAFT, { status: 'done' }, DRAFT_AT)
    expect(result.outcome).toBe('refused')
    expect(result.message).toContain('Field is locked')
    expect(result.message.length).toBeLessThan(400)
    expect(result.message).not.toContain(FAKE_TOKEN)
  })

  test('a 401 of the write is the source\'s auth failure, told before the refusal', async () => {
    seedProject()
    fake.failProjectWrite = { status: 401, message: 'Bad credentials' }
    const messages = await run([
      startOn({ origin: null, repos: ['acme/edge'], projects: [ORG3], ...categories({ done: ['Done'] }) }),
      apply('setStatus', DRAFT, { status: 'done' }, DRAFT_AT),
    ])
    const notice = messages.findIndex((message) => message.method === 'source.stale')
    expect(notice).toBeGreaterThan(-1)
    expect(messages[notice]?.params).toMatchObject({ cause: 'auth' })
    expect(messages.find((message) => message.id === 2)?.result).toMatchObject({ outcome: 'refused' })
  })
})
