// A fake GitHub REST API on a loopback `node:http` server. It serves the fixtures, counts requests, speaks ETag,
// `Link`, `X-OAuth-Scopes` and the rate-limit headers, and keeps mutable state. The real API is never reached.
// `POST /graphql` is answered from a table of operations a test fills (see `FakeGithub.operations`); the operation
// `ProjectLookup` (the project and its Status field) is answered from `FakeGithub.owners`, and so are `ProjectItems`
// (a page of a project's items), `ProjectItem` (one item by its node id) and `IssueItems` (an issue and its items).
// `SetStatus` (the mutation that sets an item's Status option) changes the item and is logged in `projectWrites`.
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { IncomingHttpHeaders, Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'
import { FAKE_TOKEN } from './fake-gh.ts'

const fixturesDir = join(import.meta.dirname, '..', 'fixtures')

/** A fixture without its `_follows` key, which only names the REST page the file follows. */
export function fixture(name: string): Record<string, unknown> {
  const { _follows, ...body } = JSON.parse(readFileSync(join(fixturesDir, `${name}.json`), 'utf8'))
  void _follows
  return body
}

export interface FakeRepo {
  /** The body of `GET /repos/<repo>`. */
  body: Record<string, unknown>
  /** The issues (and pull requests) of the repository, newest first. */
  issues: Array<Record<string, unknown>>
  /** What `GET /repos/<repo>/issues` answers instead of the list, as a status. */
  issuesStatus?: 403 | 404
  /**
   * What `GET /repos/<repo>/issues/<n>` answers for the number: 404 (unknown), 410 (deleted), or 301 (transferred, with
   * a `Location` on this server that would answer 200 with an issue if it were followed). A number not here and not in
   * `issues` is a 404.
   */
  answers?: Record<number, 301 | 404 | 410>
}

export interface RequestLog {
  method: string
  path: string
  headers: IncomingHttpHeaders
  /** The parsed JSON body of a write; null for a request that sent none. */
  body: unknown
  /** For a GraphQL request: the operation name in its text (null when it has none), and its variables. */
  operation?: string | null
  variables?: unknown
}

/** One error of a GraphQL `errors` list, in the shape GitHub documents (inferred, to check in the owner's live run). */
export interface GraphqlErrorBody {
  type?: string | null
  message: string
  path?: string[]
}

/** What an operation of the table answers in a 200: `data`, `errors`, or both. */
export interface GraphqlReply {
  data?: unknown
  errors?: GraphqlErrorBody[]
}

/** One project of an owner. `body` is a project fixture (`fields.nodes` are its fields); `refused` is a 403 for it. */
export interface FakeProject {
  body: Record<string, unknown>
  /** The token may not read this project: GitHub answers `FORBIDDEN` (inferred, to check in the owner's live run). */
  refused?: boolean
}

/** A user or an organisation, and the projects it owns by number. */
export interface FakeProjectOwner {
  kind: 'user' | 'organization'
  projects: Map<number, FakeProject>
}

/** A Status write the fake took in, by node ids: the project, the item, the field and the option. */
export interface FakeProjectWrite {
  project: string
  item: string
  field: string
  option: string
}

/** A comment the fake took in. */
export interface FakeComment {
  repo: string
  number: number
  body: string
}

export interface FakeGithub {
  /** `http://127.0.0.1:<port>`. */
  url: string
  requests: RequestLog[]
  /** The repositories by full name. */
  repos: Map<string, FakeRepo>
  /**
   * The `X-OAuth-Scopes` value sent on every answer; null sends no such header (a fine-grained token). A classic token
   * without `repo` gets 404 for a private repository, as on GitHub.
   */
  scopes: string | null
  /** Items per page of a list that does not say `per_page`. */
  pageSize: number
  /** The most items one page holds, whatever `per_page` asks for (GitHub's is 100); a test lowers it to get pages. */
  maxPerPage: number
  /**
   * Whether a GraphQL answer carries `X-OAuth-Scopes` when `scopes` is set. False makes the pack ask `GET /user` for
   * the scopes (GitHub's habit with GraphQL is inferred, to check in the owner's live run).
   */
  graphqlSendsScopes: boolean
  /** The owners of projects by login: what `ProjectLookup` answers from. */
  owners: Map<string, FakeProjectOwner>
  /** The `X-RateLimit-Remaining` value sent on every answer. */
  remaining: number
  /** The `X-RateLimit-Reset` value sent on every answer, in epoch seconds. */
  resetAt: number
  /** Answer every request with this status, for a failure class. 403 with `rateLimited` is a rate limit. */
  failWith: { status: number; rateLimited?: boolean } | null
  /** Answer every PATCH and POST with this status and message, for a write that GitHub refuses. */
  failWrite: { status: number; message: string } | null
  /** Answer every `SetStatus` with this HTTP status and message, for a Status write that GitHub refuses whole. */
  failProjectWrite: { status: number; message: string } | null
  /** The comments POSTed, in order. */
  comments: FakeComment[]
  /** The Status writes of `SetStatus` that took, in order. */
  projectWrites: FakeProjectWrite[]
  /** How many requests came with this method. */
  count(method: string): number
  /** Hold every answer for this many milliseconds (a timeout). */
  delayMs: number
  /**
   * Hold the answers of listings that ask for `state=all` (the watch's poll), and of the reads of one issue, until this
   * settles.
   */
  hold: Promise<void> | null
  /** Redirect `GET /repos/<repo>` to this absolute URL (another host). */
  redirectTo: string | null
  /**
   * The GraphQL answers, by the operation name in the query text (`query <Name>` or `mutation <Name>`): the fake does
   * not parse GraphQL. A request for a name with no entry is a bug in the test: it is answered 500 and `close()`
   * throws, so the test fails.
   */
  operations: Record<string, (variables: Record<string, unknown>) => GraphqlReply>
  /** Hold every GraphQL answer until this settles. */
  holdGraphql: Promise<void> | null
  /** The GraphQL requests seen, all or those of one operation. */
  graphqlCalls(operation?: string): RequestLog[]
  /** Stops the server. It throws when a GraphQL request named an operation with no entry in `operations`. */
  close(): Promise<void>
}

/** `count` issues numbered 1..count; every third one is a pull request. */
export function manyIssues(count: number): Array<Record<string, unknown>> {
  const issue = fixture('issue')
  const pull = fixture('pull-in-issues')
  return Array.from({ length: count }, (_, index) => {
    const number = count - index
    return { ...(number % 3 === 0 ? pull : issue), number, title: `Issue ${number}` }
  })
}

/**
 * An issue of `repo` (`owner/name`), numbered `number`, with its own address; `extra` replaces any field. It is open
 * and was last updated on 2026-11-02 unless `extra` says otherwise.
 */
export function issueOf(repo: string, number: number, extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    ...fixture('issue'),
    id: number,
    number,
    title: `Issue ${number}`,
    html_url: `https://github.com/${repo}/issues/${number}`,
    url: `https://api.github.com/repos/${repo}/issues/${number}`,
    ...extra,
  }
}

/** A pull request of `repo`: what the issues list answers for one. */
export function pullOf(repo: string, number: number, extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    ...fixture('pull-in-issues'),
    id: number,
    number,
    title: `Pull request ${number}`,
    html_url: `https://github.com/${repo}/pull/${number}`,
    url: `https://api.github.com/repos/${repo}/issues/${number}`,
    pull_request: { url: `https://api.github.com/repos/${repo}/pulls/${number}` },
    ...extra,
  }
}

/** A project: the small fixture, with `extra` replacing any key. */
export const projectOf = (
  extra: Record<string, unknown> = {},
  refused = false,
  more: Record<string, unknown> = {},
): FakeProject => ({
  body: { ...fixture('project-small'), ...extra, ...more },
  ...(refused ? { refused } : {}),
})

/** A field of a project that is not a single-select: a text field, say. */
export const textField = (name: string): Record<string, unknown> => ({
  __typename: 'ProjectV2Field',
  id: `PVTF_${name}`,
  name,
  dataType: 'TEXT',
})

/** An owner of projects, by number. */
export const projectOwner = (
  kind: 'user' | 'organization',
  projects: Record<number, FakeProject> = {},
): FakeProjectOwner => ({
  kind,
  projects: new Map(Object.entries(projects).map(([number, project]) => [Number(number), project])),
})

export const publicRepo = (issues: Array<Record<string, unknown>> = manyIssues(5)): FakeRepo => ({
  body: fixture('repo'),
  issues,
})

export const privateRepo = (issues: Array<Record<string, unknown>> = manyIssues(1)): FakeRepo => ({
  body: fixture('repo-private'),
  issues,
})

/** The name of the operation a GraphQL text runs, ignoring comment lines; null when the text names none. */
const operationOf = (query: string): string | null =>
  /\b(?:query|mutation)\s+([A-Za-z_][A-Za-z0-9_]*)/.exec(query.replace(/#.*$/gm, ''))?.[1] ?? null

/** Whether a classic token's scopes let it read Projects: GitHub asks for `project` or `read:project`. */
const readsProjects = (scopes: string | null): boolean =>
  scopes === null || scopes.split(',').some((scope) => ['project', 'read:project'].includes(scope.trim()))

/** The field of a project fixture as a query for `ProjectLookup` gets it: its type, id, name, and options if it has. */
function fieldAnswer(body: Record<string, unknown>, name: string): Record<string, unknown> | null {
  const nodes = ((body.fields as { nodes?: Array<Record<string, unknown>> } | undefined)?.nodes ?? []) as Array<
    Record<string, unknown>
  >
  const node = nodes.find((field) => field.name === name)
  if (node === undefined) return null
  const { __typename, id, options } = node
  return { __typename, id, name, ...(options === undefined ? {} : { options }) }
}

/**
 * `ProjectLookup`: the project `number` of `owner`, asked as a user and as an organisation in one query, as GitHub is
 * (inferred, to check in the owner's live run). The side that does not match is null with a `NOT_FOUND` error; a
 * project the token may not read is null with `FORBIDDEN`; a classic token with no Projects scope gets
 * `INSUFFICIENT_SCOPES`.
 */
function lookupProject(fake: FakeGithub, variables: Record<string, unknown>) {
  const owner = String(variables.owner)
  const number = Number(variables.number)
  const field = String(variables.field)
  const found = [...fake.owners].find(([login]) => login.toLowerCase() === owner.toLowerCase())?.[1]
  const data: Record<string, unknown> = { user: null, organization: null }
  const errors: GraphqlErrorBody[] = []
  if (!readsProjects(fake.scopes)) {
    const message =
      "Your token has not been granted the required scopes to execute this query. The 'title' field requires one " +
      "of the following scopes: ['read:project'], but your token has only been granted the: ['repo'] scopes."
    return { data, errors: [{ type: 'INSUFFICIENT_SCOPES', message, path: ['user'] }] }
  }
  for (const kind of ['user', 'organization'] as const) {
    if (found?.kind !== kind) {
      const what = kind === 'user' ? 'a User' : 'an Organization'
      const message = `Could not resolve to ${what} with the login of '${owner}'.`
      errors.push({ type: 'NOT_FOUND', message, path: [kind] })
      continue
    }
    const project = found.projects.get(number)
    if (project === undefined || project.refused === true) {
      data[kind] = { projectV2: null }
      const refused = project?.refused === true
      errors.push({
        type: refused ? 'FORBIDDEN' : 'NOT_FOUND',
        message: refused
          ? 'Resource not accessible by personal access token'
          : `Could not resolve to a ProjectV2 with the number ${number}.`,
        path: [kind, 'projectV2'],
      })
      continue
    }
    const { id, title } = project.body
    data[kind] = { projectV2: { id, title, field: fieldAnswer(project.body, field) } }
  }
  return { data, errors }
}

/** The items of a project fixture: `items.nodes`, in order. A test adds, removes or changes them. */
export const itemsOf = (project: FakeProject): Array<Record<string, any>> =>
  ((project.body.items as { nodes?: Array<Record<string, any>> } | undefined)?.nodes ?? []) as Array<
    Record<string, any>
  >

/** An item that holds a draft, numbered `n`. `extra` replaces any key of the item. */
export const draftItem = (n: number, extra: Record<string, unknown> = {}): Record<string, unknown> => ({
  id: `PVTI_draft${String(n).padStart(4, '0')}`,
  updatedAt: '2026-11-05T09:00:00Z',
  fieldValueByName: null,
  content: { __typename: 'DraftIssue', title: `Draft ${n}`, body: null, creator: { login: 'octocat' } },
  ...extra,
})

/** `count` items that hold a draft each, numbered 1..count. */
export const manyDrafts = (count: number): Array<Record<string, unknown>> =>
  Array.from({ length: count }, (_, index) => draftItem(index + 1))

/** A project: the fixture of three items, in the organisation `acme` as number 5. */
export const shopProject = (more: Record<string, unknown> = {}): FakeProject =>
  projectOf(fixture('project-items'), false, more)

/** The projects of every owner, with the number and owner kind of each. */
const allProjects = (fake: FakeGithub): FakeProject[] =>
  [...fake.owners.values()].flatMap((owner) => [...owner.projects.values()])

const NOT_FOUND_NODE = (id: string) => ({
  data: { node: null },
  errors: [{ type: 'NOT_FOUND', message: `Could not resolve to a node with the global id '${id}'.`, path: ['node'] }],
})

/** `ProjectItems`: the page of a project's items after the cursor (the cursor is the index to go on from). */
function projectItemsPage(fake: FakeGithub, variables: Record<string, unknown>) {
  const project = allProjects(fake).find((candidate) => candidate.body.id === variables.project)
  if (project === undefined) return NOT_FOUND_NODE(String(variables.project))
  const first = 100
  const start = typeof variables.after === 'string' ? Number(variables.after) : 0
  const all = itemsOf(project)
  const nodes = all.slice(start, start + first).map((node) => ({ ...node, project: { id: project.body.id } }))
  const end = start + nodes.length
  const pageInfo = { hasNextPage: end < all.length, endCursor: String(end) }
  return { data: { node: { items: { pageInfo, nodes } } } }
}

/** `ProjectItem`: one item by its node id, with the project that holds it; null for one that is not there. */
function projectItemOf(fake: FakeGithub, variables: Record<string, unknown>) {
  for (const project of allProjects(fake)) {
    const found = itemsOf(project).find((item) => item.id === variables.item)
    if (found !== undefined) return { data: { node: { ...found, project: { id: project.body.id } } } }
  }
  return NOT_FOUND_NODE(String(variables.item))
}

/** `IssueItems`: an issue or pull request as the items of the projects hold it, and each item that holds it. */
function issueItemsOf(fake: FakeGithub, variables: Record<string, unknown>) {
  const same = (item: Record<string, any>) =>
    item.content?.number === variables.number &&
    String(item.content?.repository?.nameWithOwner).toLowerCase() ===
      `${variables.owner}/${variables.name}`.toLowerCase()
  const held: Array<Record<string, unknown>> = []
  let content: Record<string, any> | null = null
  for (const project of allProjects(fake)) {
    for (const item of itemsOf(project).filter(same)) {
      content = item.content
      const { content: _content, ...head } = item
      void _content
      held.push({ ...head, project: { id: project.body.id } })
    }
  }
  const issueOrPullRequest = content === null ? null : { ...content, projectItems: { nodes: held } }
  return { data: { repository: { issueOrPullRequest } } }
}

/** The time of a write: now, to the second, and later than the one before, so each write is a new version. */
let lastStamp = 0
function stamp(): string {
  lastStamp = Math.max(Date.now(), lastStamp + 1000)
  return new Date(lastStamp).toISOString().replace(/\.\d{3}Z$/, 'Z')
}

/**
 * Changes an item as someone else would, behind the pack's back: `change` replaces keys of the item, and its
 * `updatedAt` is a new version unless `change` gives one. It throws when no project holds the item.
 */
export function changeItem(fake: FakeGithub, id: string, change: Record<string, unknown> = {}): void {
  for (const project of allProjects(fake)) {
    const found = itemsOf(project).find((item) => item.id === id)
    if (found !== undefined) return void Object.assign(found, { updatedAt: stamp() }, change)
  }
  throw new Error(`fake-github has no item ${id}`)
}

/**
 * `SetStatus`: `updateProjectV2ItemFieldValue` with a single-select option, as GitHub documents it (inferred, to check
 * in the owner's live run). The item then holds the option and has a new `updatedAt`. An id that is not there is a
 * `NOT_FOUND` error with no data.
 */
function setStatusOf(fake: FakeGithub, variables: Record<string, unknown>) {
  const project = allProjects(fake).find((candidate) => candidate.body.id === variables.project)
  const item = project === undefined ? undefined : itemsOf(project).find((found) => found.id === variables.item)
  const fields = ((project?.body.fields as { nodes?: Array<Record<string, any>> } | undefined)?.nodes ?? []) as Array<
    Record<string, any>
  >
  const field = fields.find((found) => found.id === variables.field)
  const option = (field?.options as Array<{ id: string; name: string }> | undefined)?.find(
    (found) => found.id === variables.option,
  )
  if (item === undefined || option === undefined) {
    const message = `Could not resolve to a node with the global id '${String(variables.item)}'.`
    return { data: null, errors: [{ type: 'NOT_FOUND', message, path: ['updateProjectV2ItemFieldValue'] }] }
  }
  item.fieldValueByName = { name: option.name, optionId: option.id }
  item.updatedAt = stamp()
  fake.projectWrites.push({
    project: String(variables.project),
    item: String(variables.item),
    field: String(variables.field),
    option: String(variables.option),
  })
  return { data: { updateProjectV2ItemFieldValue: { projectV2Item: { id: item.id } } } }
}

const REPO_PATH =
  /^\/repos\/([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)(?:(\/issues)(?:\/([0-9]+)(\/comments)?)?)?$/
const MOVED_PATH = /^\/repositories\/[0-9]+\/issues\/([0-9]+)$/

/** The issues a list answers: `state` (open by default, or closed or all), `since` (by `updated_at`), and `sort`. */
function selected(issues: Array<Record<string, unknown>>, query: URLSearchParams): Array<Record<string, unknown>> {
  const state = query.get('state') ?? 'open'
  const since = query.get('since')
  const chosen = issues.filter(
    (issue) =>
      (state === 'all' || issue.state === state) &&
      (since === null || String(issue.updated_at) >= since),
  )
  if (query.get('sort') === 'updated') {
    const sign = query.get('direction') === 'asc' ? 1 : -1
    chosen.sort((a, b) => sign * String(a.updated_at).localeCompare(String(b.updated_at)))
  }
  return chosen
}

export async function startFakeGithub(repos: Record<string, FakeRepo> = {}): Promise<FakeGithub> {
  const fake: FakeGithub = {
    url: '',
    requests: [],
    repos: new Map(Object.entries(repos)),
    scopes: 'repo',
    graphqlSendsScopes: true,
    owners: new Map(),
    pageSize: 2,
    maxPerPage: 100,
    remaining: 4999,
    resetAt: 1893456000,
    failWith: null,
    failWrite: null,
    failProjectWrite: null,
    comments: [],
    projectWrites: [],
    count: (method) => fake.requests.filter((logged) => logged.method === method).length,
    delayMs: 0,
    hold: null,
    redirectTo: null,
    operations: {
      ProjectLookup: (variables) => lookupProject(fake, variables),
      ProjectItems: (variables) => projectItemsPage(fake, variables),
      ProjectItem: (variables) => projectItemOf(fake, variables),
      IssueItems: (variables) => issueItemsOf(fake, variables),
      SetStatus: (variables) => setStatusOf(fake, variables),
    },
    holdGraphql: null,
    graphqlCalls: (operation) =>
      fake.requests.filter(
        (logged) => logged.operation !== undefined && (operation === undefined || logged.operation === operation),
      ),
    close: () => Promise.resolve(),
  }
  /** The operations a request named that the table has no entry for: each makes `close()` throw. */
  const unlisted: string[] = []
  const server: Server = createServer((request, response) => {
    const address = server.address() as AddressInfo
    const base = `http://127.0.0.1:${address.port}`
    const target = new URL(request.url ?? '/', base)
    const logged: RequestLog = {
      method: request.method ?? 'GET',
      path: `${target.pathname}${target.search}`,
      headers: request.headers,
      body: null,
    }
    fake.requests.push(logged)
    const answer = (status: number, body: unknown, extra: Record<string, string> = {}) => {
      const headers: Record<string, string> = {
        'content-type': 'application/json; charset=utf-8',
        'x-ratelimit-limit': '5000',
        'x-ratelimit-remaining': String(fake.remaining),
        'x-ratelimit-reset': String(fake.resetAt),
        'x-ratelimit-resource': 'core',
        // One request for each connection: a kept-alive socket stalls under a test's fake timers.
        connection: 'close',
        ...extra,
      }
      const withheld = target.pathname === '/graphql' && !fake.graphqlSendsScopes
      if (fake.scopes !== null && !withheld) headers['x-oauth-scopes'] = fake.scopes
      response.writeHead(status, headers)
      response.end(status === 304 ? undefined : JSON.stringify(body))
    }
    /** A PATCH of an issue or a POST of a comment on it: it changes the issue, which then has a new `updated_at`. */
    const write = (match: RegExpExecArray, repo: FakeRepo, sent: RequestLog) => {
      if (fake.failWrite !== null) return answer(fake.failWrite.status, { message: fake.failWrite.message })
      const number = Number(match[3])
      const found = repo.issues.find((issue) => issue.number === number)
      if (found === undefined || repo.answers?.[number] !== undefined) return answer(404, fixture('error-not-found'))
      const body = (sent.body ?? {}) as Record<string, unknown>
      if (sent.method === 'POST' && match[4] === '/comments') {
        if (typeof body.body !== 'string' || body.body === '') return answer(422, { message: 'Validation Failed' })
        fake.comments.push({ repo: match[1] ?? '', number, body: body.body })
        found.updated_at = stamp()
        return answer(201, { id: fake.comments.length, body: body.body })
      }
      if (sent.method !== 'PATCH' || match[4] !== undefined) return answer(404, fixture('error-not-found'))
      if (body.state !== 'open' && body.state !== 'closed') return answer(422, { message: 'Validation Failed' })
      found.state = body.state
      found.state_reason = body.state === 'closed' ? (body.state_reason ?? 'completed') : (body.state_reason ?? null)
      found.closed_at = body.state === 'closed' ? stamp() : null
      found.updated_at = stamp()
      return answer(200, found)
    }
    /**
     * GitHub hides a private repository from a classic token without `repo`: it answers 404, with the token's scopes in
     * `X-OAuth-Scopes`, for the repository and for everything under it. A fine-grained token (`scopes` null) is not
     * judged by its scopes here.
     */
    const hidden = (repo: FakeRepo): boolean => {
      if (repo.body.private !== true || fake.scopes === null) return false
      return !fake.scopes.split(',').some((scope) => scope.trim() === 'repo')
    }
    /** `POST /graphql`: the entry of the table for the operation named in the text. */
    const graphql = () => {
      const sent = (logged.body ?? {}) as { query?: unknown; variables?: unknown }
      if (logged.method !== 'POST' || typeof sent.query !== 'string') {
        return answer(400, { message: 'Problems parsing JSON' })
      }
      if (fake.redirectTo !== null) {
        response.writeHead(307, { location: fake.redirectTo })
        return response.end()
      }
      const variables = (sent.variables ?? {}) as Record<string, unknown>
      const name = operationOf(sent.query)
      logged.operation = name
      logged.variables = variables
      if (name === 'SetStatus' && fake.failProjectWrite !== null) {
        return answer(fake.failProjectWrite.status, { message: fake.failProjectWrite.message })
      }
      const table = name === null ? undefined : fake.operations[name]
      if (table === undefined) {
        const shown = name ?? '(none)'
        unlisted.push(shown)
        return answer(500, { message: `fake-github has no table for the GraphQL operation "${shown}"` })
      }
      return answer(200, table(variables), { 'x-ratelimit-resource': 'graphql' })
    }
    const respond = () => {
      if (request.headers.authorization !== `Bearer ${FAKE_TOKEN}`) return answer(401, fixture('error-bad-credentials'))
      if (fake.failWith !== null) {
        const { status, rateLimited } = fake.failWith
        const body = fixture(rateLimited ? 'error-rate-limit' : 'error-forbidden')
        return answer(status, body, rateLimited ? { 'x-ratelimit-remaining': '0' } : {})
      }
      if (target.pathname === '/graphql') return graphql()
      if (target.pathname === '/user') return answer(200, { login: 'octocat' })
      const moved = MOVED_PATH.exec(target.pathname)
      if (moved !== null) return answer(200, { ...fixture('issue'), number: Number(moved[1]) })
      const match = REPO_PATH.exec(target.pathname)
      // GitHub names are not case sensitive: `Acme/Edge` is `acme/edge`.
      const repo =
        match?.[1] === undefined
          ? undefined
          : [...fake.repos].find(([name]) => name.toLowerCase() === match[1]?.toLowerCase())?.[1]
      if (match === null || repo === undefined) return answer(404, fixture('error-not-found'))
      if (hidden(repo)) return answer(404, fixture('error-not-found'))
      if (match[2] === undefined) {
        if (fake.redirectTo !== null) {
          response.writeHead(301, { location: fake.redirectTo })
          return response.end()
        }
        return answer(200, repo.body)
      }
      if (repo.issuesStatus !== undefined) {
        return answer(repo.issuesStatus, fixture(repo.issuesStatus === 404 ? 'error-not-found' : 'error-forbidden'))
      }
      if (logged.method === 'PATCH' || logged.method === 'POST') return write(match, repo, logged)
      if (match[3] !== undefined) {
        const number = Number(match[3])
        const said = repo.answers?.[number]
        if (said === 301) {
          response.writeHead(301, { location: `${base}/repositories/1/issues/${number}` })
          return response.end()
        }
        const found = repo.issues.find((issue) => issue.number === number)
        if (said !== undefined || found === undefined) {
          return answer(said ?? 404, fixture(said === 410 ? 'error-gone' : 'error-not-found'))
        }
        return answer(200, found)
      }
      const perPage = Math.min(Number(target.searchParams.get('per_page') ?? fake.pageSize), fake.maxPerPage)
      const page = Number(target.searchParams.get('page') ?? 1)
      const chosen = selected(repo.issues, target.searchParams)
      const items = chosen.slice((page - 1) * perPage, page * perPage)
      const last = Math.max(1, Math.ceil(chosen.length / perPage))
      const link = (n: number, rel: string) => {
        const next = new URL(target)
        next.searchParams.set('page', String(n))
        return `<${next.href}>; rel="${rel}"`
      }
      const links = page < last ? [link(page + 1, 'next'), link(last, 'last')] : []
      const etag = `"${createHash('sha1').update(JSON.stringify(items)).digest('hex')}"`
      if (request.headers['if-none-match'] === etag) return answer(304, null, { etag })
      return answer(200, items, { etag, ...(links.length > 0 ? { link: links.join(', ') } : {}) })
    }
    const dispatch = () => {
      const held = fake.hold !== null && (target.search.includes('state=all') || /\/issues\/\d+$/.test(target.pathname))
      if (fake.holdGraphql !== null && target.pathname === '/graphql') void fake.holdGraphql.then(respond)
      else if (held) void fake.hold?.then(respond)
      else if (fake.delayMs > 0) setTimeout(respond, fake.delayMs).unref()
      else respond()
    }
    const chunks: Buffer[] = []
    request.on('data', (chunk: Buffer) => chunks.push(chunk))
    request.on('end', () => {
      const text = Buffer.concat(chunks).toString('utf8')
      logged.body = text === '' ? null : (JSON.parse(text) as unknown)
      dispatch()
    })
  })
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  fake.url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  fake.close = async () => {
    await new Promise<void>((resolve) => {
      server.closeAllConnections()
      server.close(() => resolve())
    })
    const names = unlisted.splice(0)
    if (names.length > 0) {
      throw new Error(`fake-github had no table for the GraphQL operation "${[...new Set(names)].join('", "')}"`)
    }
  }
  return fake
}
