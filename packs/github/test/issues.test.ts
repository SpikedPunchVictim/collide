import { expect, test } from 'vitest'
import { readIssue, taskOf } from '../src/issues.ts'
import { fixture, issueOf, pullOf } from './support/fake-github.ts'

const ORIGIN = 'acme/edge'

/** The task of a raw issue of `repo`, on a board whose origin is `origin`. */
const mapped = (raw: Record<string, unknown>, repo = 'acme/edge', origin: string | null = ORIGIN) =>
  taskOf(readIssue(raw), repo, origin)

test('an open issue maps to open and ready, with its key, id, title, version, labels, assignees and fields', () => {
  const task = mapped(
    issueOf('acme/edge', 7, {
      title: 'Found a bug',
      updated_at: '2026-11-02T10:00:00Z',
      labels: [{ name: 'bug' }, { name: 'p1' }],
      assignees: [{ login: 'octocat' }, { login: 'hubot' }],
    }),
  )
  expect(task).toMatchObject({
    key: 'github:acme/edge#7',
    id: 'acme/edge#7',
    title: 'Found a bug',
    version: '2026-11-02T10:00:00Z',
    kind: 'issue',
    labels: ['bug', 'p1'],
    owners: ['octocat', 'hubot'],
    links: [],
    state: { status: 'open', category: 'ready' },
    fields: {
      repo: 'acme/edge',
      number: 7,
      url: 'https://github.com/acme/edge/issues/7',
      state_reason: null,
      launchable: true,
      launch_reason: null,
    },
  })
})

test.each([
  ['completed', 'closed', 'done'],
  [null, 'closed', 'done'],
  ['reopened', 'closed', 'done'],
  ['not_planned', 'not_planned', 'dropped'],
])('a closed issue with state_reason %s is %s, category %s', (reason, status, category) => {
  const closed = { state: 'closed', state_reason: reason, closed_at: '2026-11-02T10:00:00Z' }
  const task = mapped(issueOf('acme/edge', 1, closed))
  expect(task.state).toEqual({ status, category })
  expect(task.fields?.state_reason).toBe(reason)
})

test('a null body is no body, and a body is kept whole', () => {
  expect(mapped(issueOf('acme/edge', 1, { body: null })).body).toBeUndefined()
  expect(mapped(issueOf('acme/edge', 1, { body: 'Closes #4.\n\nMore.' })).body).toBe('Closes #4.\n\nMore.')
})

test('labels that are plain strings, no labels, and no assignees read as lists', () => {
  expect(mapped(issueOf('acme/edge', 1, { labels: ['old-style'] })).labels).toEqual(['old-style'])
  expect(mapped(issueOf('acme/edge', 1, { labels: [], assignees: [] }))).toMatchObject({ labels: [], owners: [] })
  expect(mapped(issueOf('acme/edge', 1, { assignees: null })).owners).toEqual([])
})

test('a pull request is a pull-request task, read-only, whatever repo it is in', () => {
  const reason = 'A pull request is read-only here'
  const here = mapped(pullOf('acme/edge', 2))
  expect(here).toMatchObject({ kind: 'pull-request', fields: { launchable: false, launch_reason: reason } })
  expect(here.fields?.url).toBe('https://github.com/acme/edge/pull/2')
  const there = mapped(pullOf('acme/mobile', 2), 'acme/mobile')
  expect(there.fields).toMatchObject({ launchable: false, launch_reason: reason })
  expect(mapped(pullOf('acme/edge', 2), 'acme/edge', null).fields?.launch_reason).toBe(reason)
})

test('an issue of the origin repo is launchable and says nothing', () => {
  expect(mapped(issueOf('acme/edge', 1)).fields).toMatchObject({ launchable: true, launch_reason: null })
})

test('an issue of another repo is not launchable, and says which repo and what to do', () => {
  const task = mapped(issueOf('acme/mobile', 3), 'acme/mobile')
  expect(task.fields).toMatchObject({
    launchable: false,
    launch_reason: 'No board here for acme/mobile: launch from a board in that repository',
  })
})

test('with no origin no issue is launchable, and the reason says the checkout has no GitHub origin', () => {
  const task = mapped(issueOf('acme/edge', 1), 'acme/edge', null)
  expect(task.fields?.launchable).toBe(false)
  expect(task.fields?.launch_reason).toContain('no GitHub origin')
})

test('repo names compare without case: the origin, the key and the id keep the case GitHub sent', () => {
  const raw = issueOf('Acme/Edge', 5)
  const task = mapped(raw, 'acme/edge', 'ACME/edge')
  expect(task).toMatchObject({
    key: 'github:Acme/Edge#5',
    id: 'Acme/Edge#5',
    fields: { repo: 'Acme/Edge', launchable: true },
  })
  // An address that names some other repo does not rename the task: the repo it was asked for stands.
  const odd = mapped(issueOf('other/place', 5), 'acme/edge', 'acme/edge')
  expect(odd.id).toBe('acme/edge#5')
})

test('provenance carries the author login and the association; neither is made up', () => {
  expect(mapped(issueOf('acme/edge', 1, { author_association: 'MEMBER' })).provenance).toEqual({
    author: 'octocat',
    association: 'MEMBER',
  })
  expect(mapped(issueOf('acme/edge', 1, { user: null, author_association: undefined })).provenance).toBeUndefined()
})

test('every association of the fixtures reaches provenance.association', () => {
  const { trusted, untrusted } = fixture('associations') as { trusted: string[]; untrusted: string[] }
  expect(trusted).toHaveLength(3)
  expect(untrusted).toHaveLength(5)
  for (const value of [...trusted, ...untrusted]) {
    expect(mapped(issueOf('acme/edge', 1, { author_association: value })).provenance?.association).toBe(value)
  }
})

test('an entry that is not an issue is refused whole, with what is wrong', () => {
  expect(() => readIssue(null)).toThrow('issue')
  expect(() => readIssue({ number: 'one' })).toThrow('number')
  expect(() => readIssue({ ...issueOf('acme/edge', 1), state: 'merged' })).toThrow('state')
  expect(() => readIssue({ ...issueOf('acme/edge', 1), title: 4 })).toThrow('title')
})
