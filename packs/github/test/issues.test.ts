import { expect, test } from 'vitest'
import { readIssue, taskOf } from '../src/issues.ts'
import { DRAFT_ID, draftTask, joinVersion, projectTasks } from '../src/project-items.ts'
import type { DraftItem, IssueItem, ProjectItem } from '../src/project-items.ts'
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

// Stage 6c: the tasks of the items of a project.

const project = (number: number) => ({
  owner: 'acme',
  number,
  id: `PVT_${number}`,
  title: `Board ${number}`,
  field: { id: 'F', name: 'Status', options: [] },
})

const draftItem = (id: string, status: string | null, updatedAt = '2026-11-05T09:00:00Z'): DraftItem => ({
  id,
  project: project(5),
  updatedAt,
  status,
  content: { kind: 'draft', title: 'Plan', body: null, author: 'octocat' },
})

const issueItem = (raw: Record<string, unknown>, repo: string, number: number, status: string | null, board = 5) =>
  ({
    id: `PVTI_${board}_${number}`,
    project: project(board),
    updatedAt: '2026-11-06T10:00:00Z',
    status,
    content: { kind: 'issue', issue: readIssue(raw), repo },
  }) satisfies IssueItem

test('the version of an issue in a project joins its updated_at and the updatedAt of its item, in that order', () => {
  expect(joinVersion('2026-11-04T08:00:00Z', '2026-11-06T10:00:00Z')).toBe('2026-11-04T08:00:00Z|2026-11-06T10:00:00Z')
})

test('a draft task has the key and id of the project and the item, and the item updatedAt as its version', () => {
  const task = draftTask(draftItem('PVTI_x1', 'Todo'), undefined)
  expect(task).toMatchObject({
    key: 'github:acme/projects/5/draft/PVTI_x1',
    id: 'acme/projects/5/draft/PVTI_x1',
    kind: 'draft',
    version: '2026-11-05T09:00:00Z',
    provenance: { author: 'octocat' },
  })
  expect(task.fields).toMatchObject({ launchable: false, launch_reason: 'A draft item has no issue to launch from' })
})

test('the key of a draft is accepted by the draft pattern, and the key of an issue is not', () => {
  expect(DRAFT_ID.test('acme/projects/5/draft/PVTI_lADOx-1')).toBe(true)
  expect(DRAFT_ID.test('acme/projects/5/draft/')).toBe(false)
  expect(DRAFT_ID.test('acme/edge#7')).toBe(false)
})

test('an issue of a read repo keeps its Stage 5 task and takes the option, the project and the joined version', () => {
  const raw = issueOf('acme/edge', 7, { updated_at: '2026-11-02T10:00:00Z' })
  const rest = [mapped(raw)]
  const [task] = projectTasks(rest, [issueItem(raw, 'acme/edge', 7, 'In Progress')], ORIGIN, undefined)
  expect(task).toMatchObject({
    key: 'github:acme/edge#7',
    state: { status: 'In Progress', category: 'backlog' },
    version: '2026-11-02T10:00:00Z|2026-11-06T10:00:00Z',
    fields: { repo: 'acme/edge', project: 'acme/projects/5', project_status: 'In Progress', launchable: true },
  })
})

test('an issue in two projects takes the option of the first item given, and is one task', () => {
  const raw = issueOf('acme/edge', 7)
  const items = [issueItem(raw, 'Acme/Edge', 7, 'Todo', 6), issueItem(raw, 'acme/edge', 7, 'Done', 5)]
  const tasks = projectTasks([], items, ORIGIN, undefined)
  expect(tasks).toHaveLength(1)
  expect(tasks[0]?.state.status).toBe('Todo')
  expect(tasks[0]?.fields).toMatchObject({ project: 'acme/projects/6', project_status: 'Todo' })
})

test('an issue that no project holds is the Stage 5 task as it was', () => {
  const rest = [mapped(issueOf('acme/edge', 8))]
  expect(projectTasks(rest, [], ORIGIN, undefined)).toEqual(rest)
})

test('a pull request in a project keeps its kind and cannot launch', () => {
  const raw = pullOf('acme/edge', 3)
  const [task] = projectTasks([], [issueItem(raw, 'acme/edge', 3, null)], ORIGIN, undefined)
  expect(task).toMatchObject({ kind: 'pull-request', state: { status: 'No status' } })
  expect(task?.fields).toMatchObject({ launchable: false, launch_reason: 'A pull request is read-only here' })
})
