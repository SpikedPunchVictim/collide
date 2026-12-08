// The items of a named GitHub project, read by GraphQL, and the tasks they make: a draft is a task of its own, and an
// issue or pull request in a project is the Stage 5 task with the project's Status option as its status. The shapes of
// GitHub's answers (`node(id:)`, `items`, `fieldValueByName`, the content's `__typename`, `issueOrPullRequest`,
// `projectItems`) are inferred from its documentation, to be checked in the owner's live run (`ts-0302-kg`).
import type { TaskInput } from '@collide/pack-sdk'
import { ApiError, classOfErrors } from './api.ts'
import type { ApiClient, GraphqlAnswer } from './api.ts'
import { taskOf } from './issues.ts'
import type { Issue } from './issues.ts'
import { isRecord, projectName, shapeError } from './projects.ts'
import type { ProjectFound, ProjectRef } from './projects.ts'
import { NO_STATUS, categoryOf } from './statuses.ts'
import type { Mapping } from './statuses.ts'

const OWNER_PATTERN = '[A-Za-z0-9_.-]+'

/** The id of a draft: `<owner>/projects/<n>/draft/<id>`, the id being the node id of the item that holds it. */
export const DRAFT_PATTERN = `${OWNER_PATTERN}/projects/[0-9]+/draft/[A-Za-z0-9_-]+`
export const DRAFT_ID = new RegExp(`^(${OWNER_PATTERN})/projects/([0-9]+)/draft/([A-Za-z0-9_-]+)$`)

export const DRAFT_REASON = 'A draft item has no issue to launch from'

/** Stage 5's number, for the items of a project: more than this is a stale source, not a short list. */
export const MAX_ITEMS = 1000
const PAGE_SIZE = 100

/** A project that holds more than `MAX_ITEMS` items. The list would be cut, so it is not used. */
export class ProjectCapped extends Error {
  readonly project: ProjectRef
  constructor(project: ProjectRef) {
    super(`${projectName(project)} has more than ${MAX_ITEMS} items`)
    this.project = project
  }
}

/** An item as a project holds it: where, when it changed, and its Status option (null for an item with no value). */
export interface Held {
  id: string
  project: ProjectFound
  updatedAt: string
  status: string | null
}

export interface DraftContent {
  kind: 'draft'
  title: string
  body: string | null
  author: string | null
}

/** An issue or pull request as the project reads it, and the repo as GitHub spells it. */
export interface IssueContent {
  kind: 'issue'
  issue: Issue
  repo: string
}

export type DraftItem = Held & { content: DraftContent }
export type IssueItem = Held & { content: IssueContent }
export type ProjectItem = DraftItem | IssueItem

/** What a write made a task of, so that the loop's own copies follow it: the issue's plain task, and its item. */
export interface Made {
  plain?: TaskInput
  item?: ProjectItem
}

export const isDraft = (item: ProjectItem): item is DraftItem => item.content.kind === 'draft'

// What is asked. A fragment that no query uses is an error to GitHub, so each query carries the ones it needs.
const contentParts = (type: string, extra: string): string => `fragment ${type}Parts on ${type} {
  number title body state ${extra} updatedAt closedAt url
  author { login } authorAssociation
  labels(first: 50) { nodes { name } }
  assignees(first: 20) { nodes { login } }
  repository { nameWithOwner }
}`
const ISSUE_PARTS = contentParts('Issue', 'stateReason')
const PULL_PARTS = contentParts('PullRequest', '')
const ITEM_HEAD = `fragment ItemHead on ProjectV2Item {
  id updatedAt
  project { id }
  fieldValueByName(name: $field) { ... on ProjectV2ItemFieldSingleSelectValue { name optionId } }
}`
const ITEM_PARTS = `fragment ItemParts on ProjectV2Item {
  ...ItemHead
  content {
    __typename
    ... on DraftIssue { title body creator { login } }
    ... on Issue { ...IssueParts }
    ... on PullRequest { ...PullRequestParts }
  }
}`
const WHOLE_ITEM = [ITEM_PARTS, ITEM_HEAD, ISSUE_PARTS, PULL_PARTS].join('\n')

/** One page of a project's items. */
export const PROJECT_ITEMS = `query ProjectItems($project: ID!, $field: String!, $after: String) {
  node(id: $project) {
    ... on ProjectV2 {
      items(first: ${PAGE_SIZE}, after: $after) { pageInfo { hasNextPage endCursor } nodes { ...ItemParts } }
    }
  }
}
${WHOLE_ITEM}`

/** One item by its node id. */
export const PROJECT_ITEM = `query ProjectItem($item: ID!, $field: String!) {
  node(id: $item) { ... on ProjectV2Item { ...ItemParts } }
}
${WHOLE_ITEM}`

/** One issue or pull request by its repository and number, and the items that hold it. */
export const ISSUE_ITEMS = `query IssueItems($owner: String!, $name: String!, $number: Int!, $field: String!) {
  repository(owner: $owner, name: $name) {
    issueOrPullRequest(number: $number) {
      __typename
      ... on Issue { ...IssueParts projectItems(first: 100) { nodes { ...ItemHead } } }
      ... on PullRequest { ...PullRequestParts projectItems(first: 100) { nodes { ...ItemHead } } }
    }
  }
}
${[ISSUE_PARTS, PULL_PARTS, ITEM_HEAD].join('\n')}`

const SAID_MAX = 300

/**
 * Refuses an answer that has errors beside its data: a list that GitHub could not give whole is no list. `absentOk`
 * lets the errors that say only that a node is not there pass, for a read of one item (the answer is then none).
 */
function refuseErrors(answer: GraphqlAnswer, absentOk: boolean): void {
  const errors = absentOk ? answer.errors.filter((error) => error.type !== 'NOT_FOUND') : answer.errors
  if (errors.length === 0) return
  const said = errors.map((error) => error.message).join('; ').slice(0, SAID_MAX)
  const message = `GitHub's GraphQL answer had errors (${said})`
  throw new ApiError(classOfErrors(errors), message, 200, null, said, answer.scopes)
}

const text = (value: unknown, what: string): string => {
  if (typeof value !== 'string') throw shapeError(what)
  return value
}
const textOrNull = (value: unknown): string | null => (typeof value === 'string' ? value : null)

/** The `name`s or `login`s of a GraphQL connection of nodes. */
const namesOf = (connection: unknown, key: 'name' | 'login'): string[] => {
  const nodes = isRecord(connection) && Array.isArray(connection.nodes) ? connection.nodes : []
  return nodes.map((node: unknown) => (isRecord(node) ? node[key] : null)).filter((name) => typeof name === 'string')
}

const loginOf = (actor: unknown): string | null => (isRecord(actor) ? textOrNull(actor.login) : null)

/** The head of an item: where it is not (that is the caller's), when it changed and its Status option. */
function headOf(raw: Record<string, unknown>, what: string): { id: string; updatedAt: string; status: string | null } {
  const value = raw.fieldValueByName
  return {
    id: text(raw.id, what),
    updatedAt: text(raw.updatedAt, what),
    status: isRecord(value) ? textOrNull(value.name) : null,
  }
}

/** An issue or pull request as the GraphQL content has it, in the shape of an entry of the issues endpoint. */
function issueOf(raw: Record<string, unknown>, what: string): IssueContent {
  const number = raw.number
  if (typeof number !== 'number' || !Number.isInteger(number) || number < 1) throw shapeError(what)
  const state = raw.state
  if (state !== 'OPEN' && state !== 'CLOSED' && state !== 'MERGED') throw shapeError(what)
  const repository = raw.repository
  if (!isRecord(repository)) throw shapeError(what)
  const reason = textOrNull(raw.stateReason)
  const issue: Issue = {
    number,
    title: text(raw.title, what),
    body: textOrNull(raw.body),
    state: state === 'OPEN' ? 'open' : 'closed',
    stateReason: reason === null ? null : reason.toLowerCase(),
    updatedAt: text(raw.updatedAt, what),
    closedAt: textOrNull(raw.closedAt),
    labels: namesOf(raw.labels, 'name'),
    assignees: namesOf(raw.assignees, 'login'),
    url: text(raw.url, what),
    author: loginOf(raw.author),
    association: textOrNull(raw.authorAssociation),
    pullRequest: raw.__typename === 'PullRequest',
  }
  return { kind: 'issue', issue, repo: text(repository.nameWithOwner, what) }
}

/** The content of an item. Null is content the token cannot see (GitHub's `REDACTED`): the item is not read. */
function contentOf(raw: unknown, what: string): DraftContent | IssueContent | null {
  if (raw === null || raw === undefined) return null
  if (!isRecord(raw)) throw shapeError(what)
  switch (raw.__typename) {
    case 'DraftIssue':
      return { kind: 'draft', title: text(raw.title, what), body: textOrNull(raw.body), author: loginOf(raw.creator) }
    case 'Issue':
    case 'PullRequest':
      return issueOf(raw, what)
    default:
      throw shapeError(what)
  }
}

/** The item of a node of a project, or null for one that holds nothing the token can see. */
function itemOf(raw: unknown, project: ProjectFound, what: string): ProjectItem | null {
  if (!isRecord(raw)) throw shapeError(what)
  const held: Held = { ...headOf(raw, what), project }
  const read = contentOf(raw.content, what)
  if (read === null) return null
  // Two branches of one shape: the union of the item follows the kind of its content.
  return read.kind === 'draft' ? { ...held, content: read } : { ...held, content: read }
}

/**
 * Every item of one project, page by page. More than `MAX_ITEMS` is a `ProjectCapped`: nothing is returned. An answer
 * with errors, or in a shape not known, is an `ApiError`.
 */
export async function readProjectItems(api: ApiClient, project: ProjectFound, field: string): Promise<ProjectItem[]> {
  const what = `the items of ${projectName(project)}`
  const items: ProjectItem[] = []
  let after: string | null = null
  for (let page = 1; ; page += 1) {
    const answer = await api.graphql(PROJECT_ITEMS, { project: project.id, field, after })
    refuseErrors(answer, false)
    const connection = isRecord(answer.data.node) ? answer.data.node.items : undefined
    if (!isRecord(connection) || !Array.isArray(connection.nodes) || !isRecord(connection.pageInfo)) {
      throw shapeError(what)
    }
    for (const raw of connection.nodes) {
      const item = itemOf(raw, project, what)
      if (item !== null) items.push(item)
    }
    if (connection.pageInfo.hasNextPage !== true) return items
    if (page >= MAX_ITEMS / PAGE_SIZE) throw new ProjectCapped(project)
    after = text(connection.pageInfo.endCursor, what)
  }
}

/** One item of `project` by its node id: null for one that is gone, is in another project, or holds nothing visible. */
export async function readItem(
  api: ApiClient,
  project: ProjectFound,
  id: string,
  field: string,
): Promise<ProjectItem | null> {
  const answer = await api.graphql(PROJECT_ITEM, { item: id, field })
  refuseErrors(answer, true)
  const node = answer.data.node
  // A node of another kind answers as `{}`: it is no item.
  if (!isRecord(node) || node.id === undefined) return null
  const what = `the item ${id}`
  const holder = node.project
  if (!isRecord(holder)) throw shapeError(what)
  if (holder.id !== project.id) return null
  return itemOf(node, project, what)
}

/** An issue or pull request as the projects hold it, and each item of a named project that holds it, in their order. */
export interface IssueRead {
  content: IssueContent
  held: Held[]
}

/** The issue `repo#number` and its items in `projects`: null when there is no such issue. */
export async function readIssueItems(
  api: ApiClient,
  projects: ProjectFound[],
  repo: string,
  number: number,
  field: string,
): Promise<IssueRead | null> {
  const [owner = '', name = ''] = repo.split('/')
  const answer = await api.graphql(ISSUE_ITEMS, { owner, name, number, field })
  refuseErrors(answer, true)
  const found = isRecord(answer.data.repository) ? answer.data.repository.issueOrPullRequest : null
  if (!isRecord(found)) return null
  const what = `the issue ${repo}#${number}`
  const read = contentOf(found, what)
  if (read === null || read.kind !== 'issue') throw shapeError(what)
  const nodes = isRecord(found.projectItems) && Array.isArray(found.projectItems.nodes) ? found.projectItems.nodes : []
  const held: Held[] = []
  for (const raw of nodes) {
    if (!isRecord(raw) || !isRecord(raw.project)) throw shapeError(what)
    const project = projects.find((candidate) => candidate.id === (raw.project as { id?: unknown }).id)
    if (project !== undefined) held.push({ ...headOf(raw, what), project })
  }
  held.sort((a, b) => projects.indexOf(a.project) - projects.indexOf(b.project))
  return { content: read, held }
}

/**
 * The version of an issue in a project: the issue's `updated_at` and the item's `updatedAt`, so that a change of either
 * is a new version. Core treats a version as text; `splitVersion` takes it apart for a write to check its own half.
 */
export const joinVersion = (issueUpdatedAt: string, itemUpdatedAt: string): string =>
  `${issueUpdatedAt}|${itemUpdatedAt}`

/** The two halves of a version: the issue's and the item's. A version with no `|` is whole for both (a draft's). */
export function splitVersion(version: string): { issue: string; item: string } {
  const at = version.indexOf('|')
  return at === -1 ? { issue: version, item: version } : { issue: version.slice(0, at), item: version.slice(at + 1) }
}

/** The status of an item: its option, or `No status`, in the category the board's mapping gives it. */
const stateOf = (held: Held, mapping: Mapping | null | undefined): TaskInput['state'] => {
  const status = held.status ?? NO_STATUS
  return { status, category: categoryOf(mapping, status) }
}

/** The task of a draft: it has an author and no association (core counts it untrusted), and it cannot launch. */
export function draftTask(item: DraftItem, mapping: Mapping | null | undefined): TaskInput {
  const name = projectName(item.project)
  const id = `${name}/draft/${item.id}`
  const state = stateOf(item, mapping)
  const { title, body, author } = item.content
  return {
    key: `github:${id}`,
    id,
    title,
    ...(body === null ? {} : { body }),
    state,
    version: item.updatedAt,
    kind: 'draft',
    links: [],
    owners: [],
    labels: [],
    fields: { project: name, project_status: state.status, launchable: false, launch_reason: DRAFT_REASON },
    ...(author === null ? {} : { provenance: { author } }),
  }
}

/** The Stage 5 task of an issue, as the project that holds it says: its option, its name, and the joined version. */
export function heldTask(task: TaskInput, held: Held, mapping: Mapping | null | undefined): TaskInput {
  const state = stateOf(held, mapping)
  return {
    ...task,
    state,
    version: joinVersion(task.version, held.updatedAt),
    fields: { ...task.fields, project: projectName(held.project), project_status: state.status },
  }
}

const issueKey = (item: IssueItem): string => `${item.content.repo}#${item.content.issue.number}`.toLowerCase()

/**
 * The tasks of a board: `rest` (the issues of the repos it reads) with the project's option on each that a project
 * holds, then, in the order of `items`, the drafts and the issues of other repos. An issue in more than one project
 * takes the first item given; `items` goes by the order of the board's projects.
 */
export function projectTasks(
  rest: TaskInput[],
  items: ProjectItem[],
  origin: string | null,
  mapping: Mapping | null | undefined,
): TaskInput[] {
  const held = new Map<string, IssueItem>()
  for (const item of items) {
    if (isDraft(item)) continue
    const key = issueKey(item)
    if (!held.has(key)) held.set(key, item)
  }
  const read = new Set(rest.map((task) => task.id.toLowerCase()))
  const tasks = rest.map((task) => {
    const item = held.get(task.id.toLowerCase())
    return item === undefined ? task : heldTask(task, item, mapping)
  })
  for (const item of items) {
    if (isDraft(item)) {
      tasks.push(draftTask(item, mapping))
    } else if (held.get(issueKey(item)) === item && !read.has(issueKey(item))) {
      tasks.push(heldTask(taskOf(item.content.issue, item.content.repo, origin), item, mapping))
    }
  }
  return tasks
}
