import { defineProvider } from '@collide/pack-sdk'
import type {
  ApplyParamsOutput,
  ApplyResultInput,
  BoardInfoOutput,
  GetResultInput,
  InitializeParamsOutput,
  InitializeResultInput,
  ListResultInput,
  Notify,
  ProviderHandlers,
  StaleCauseOutput,
  TaskInput,
} from '@collide/pack-sdk'
import { applyOp } from './apply.ts'
import { ApiError, TooManyPages, checkApiUrl, createClient } from './api.ts'
import type { Answer, ApiClient } from './api.ts'
import { GhError, readToken } from './gh.ts'
import { STATUSES, closedBefore, readIssue, sameRepo, taskOf, windowStart } from './issues.ts'
import type { Issue } from './issues.ts'
import {
  DRAFT_ID,
  DRAFT_PATTERN,
  MAX_ITEMS,
  ProjectCapped,
  draftTask,
  heldTask,
  isDraft,
  projectTasks,
  readIssueItems,
  readItem,
  readProjectItems,
} from './project-items.ts'
import type { Made, ProjectItem } from './project-items.ts'
import { lacksProjectScope, lookupProject, projectAccess, projectName, sameProject } from './projects.ts'
import type { ProjectFound, ProjectRef } from './projects.ts'
import { NO_STATUS, anyToAny, collidingOptions, namesOf, projectStatuses } from './statuses.ts'
import type { Mapping, StatusDecl } from './statuses.ts'
import { createWatcher, realTimers } from './watch.ts'
import type { Timers } from './watch.ts'

const REPO_PATTERN = '[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+'
const ID_PATTERN = `^${REPO_PATTERN}#[0-9]+$`
const PROJECT_ID_PATTERN = `^(?:${REPO_PATTERN}#[0-9]+|${DRAFT_PATTERN})$`

/** GitHub lets an item go from any state to any other: close as done, close as not planned, reopen. */
const TRANSITIONS = [
  { from: 'open', to: 'closed' },
  { from: 'open', to: 'not_planned' },
  { from: 'closed', to: 'open' },
  { from: 'closed', to: 'not_planned' },
  { from: 'not_planned', to: 'open' },
  { from: 'not_planned', to: 'closed' },
]

/** The statuses `setStatus` takes: the three names and every category (those GitHub has no status for are refused). */
const SET_STATUS_NAMES = [
  ...STATUSES.map((status) => status.name),
  'backlog',
  'ready',
  'active',
  'review',
  'done',
  'dropped',
]

/** The ops; their writes are in `apply.ts`. `names` is what `setStatus` takes. */
const opsOf = (names: string[]) => [
  {
    name: 'setStatus',
    args: {
      type: 'object',
      properties: {
        status: { enum: names },
        // For `closed` alone: why the issue closed.
        state_reason: { enum: ['completed', 'not_planned'] },
      },
      required: ['status'],
      additionalProperties: false,
    },
  },
  {
    name: 'comment',
    args: {
      type: 'object',
      properties: { body: { type: 'string', minLength: 1 } },
      required: ['body'],
      additionalProperties: false,
    },
  },
]
const OPS = opsOf(SET_STATUS_NAMES)

/** What a board with no project declares: the three statuses of an issue, and nothing of Projects. */
export const INITIALIZE_RESULT: InitializeResultInput = {
  scope: 'global',
  idPattern: ID_PATTERN,
  // A GitHub item is named by its repository and number whole: the key is `github:acme/edge#212`.
  shortIdPattern: ID_PATTERN,
  statuses: [...STATUSES],
  categoryStatus: { ready: 'open', done: 'closed', dropped: 'not_planned' },
  kinds: [
    { name: 'issue', statuses: [...STATUSES], transitions: TRANSITIONS },
    { name: 'pull-request', statuses: [...STATUSES], transitions: TRANSITIONS },
  ],
  fields: [
    { id: 'repo', type: 'string', filterable: true },
    { id: 'number', type: 'number' },
    { id: 'url', type: 'string' },
    { id: 'state_reason', type: 'string', filterable: true },
    { id: 'launchable', type: 'boolean', filterable: true },
    { id: 'launch_reason', type: 'string' },
  ],
  ops: OPS,
  capabilities: { watch: true },
}

/**
 * What a board that names projects declares. The Stage 5 statuses come first, then the options (see
 * `projectStatuses`). Each kind holds them all, so the status of a Projects item is valid for its kind; a draft has the
 * options and `No status` alone. `found` null: the check failed, the options are not known.
 */
export function projectsResult(board: BoardInfoOutput | null | undefined, found: ProjectFound[] | null) {
  const added = projectStatuses(board?.status_mapping, found)
  const statuses: StatusDecl[] = [...INITIALIZE_RESULT.statuses, ...added]
  const everything = statuses.map((status) => status.name)
  const optionNames = added.map((status) => status.name).filter((name) => name !== NO_STATUS)
  const result: InitializeResultInput = {
    ...INITIALIZE_RESULT,
    // A board of projects holds drafts too: an id is an issue's or a draft's.
    idPattern: PROJECT_ID_PATTERN,
    shortIdPattern: PROJECT_ID_PATTERN,
    statuses,
    // A Status write by an option's own name: the names of the options are what `setStatus` takes besides the rest.
    ops: opsOf([...new Set([...SET_STATUS_NAMES, ...optionNames])]),
    kinds: [
      ...(INITIALIZE_RESULT.kinds ?? []).map((kind) => ({ ...kind, statuses, transitions: anyToAny(everything) })),
      { name: 'draft', statuses: added, transitions: anyToAny(added.map((status) => status.name)) },
    ],
    fields: [
      ...(INITIALIZE_RESULT.fields ?? []),
      { id: 'project', type: 'string', filterable: true },
      { id: 'project_status', type: 'string', filterable: true },
    ],
  }
  return result
}

const REPO = new RegExp(`^${REPO_PATTERN}$`)

/** A name that is `owner/repo` and cannot climb a path: a URL is built from it. */
const isRepoName = (name: string): boolean =>
  REPO.test(name) && !name.split('/').some((part) => part === '.' || part === '..')

/** The projects the board names, each once (a login is not case sensitive), as it was first spelled. */
export function namedProjects(board: BoardInfoOutput | null | undefined): ProjectRef[] {
  const named: ProjectRef[] = []
  for (const { owner, number } of board?.projects ?? []) {
    if (typeof owner !== 'string' || owner === '' || !Number.isInteger(number) || number < 1) continue
    if (!named.some((seen) => seen.number === number && seen.owner.toLowerCase() === owner.toLowerCase())) {
      named.push({ owner, number })
    }
  }
  return named
}

/**
 * The repositories the source reads: `board.repos` when there are some, otherwise the `origin` repository, otherwise
 * none. A board that names projects and no repos reads no repository: the origin is not added. `quiet` is true for the
 * origin alone: a board that never asked for GitHub is not told that it is signed out.
 */
export function effectiveRepos(board: BoardInfoOutput | null | undefined): { repos: string[]; quiet: boolean } {
  const named: string[] = []
  for (const repo of (board?.repos ?? []).filter(isRepoName)) {
    // GitHub names are not case sensitive: a repo named twice is read once, as it was first spelled.
    if (!named.some((seen) => sameRepo(seen, repo))) named.push(repo)
  }
  if (named.length > 0) return { repos: named, quiet: false }
  if (namedProjects(board).length > 0) return { repos: [], quiet: false }
  const origin = board?.origin
  if (origin !== null && origin !== undefined && isRepoName(origin)) return { repos: [origin], quiet: true }
  return { repos: [], quiet: false }
}

/** Why the source cannot read GitHub, in the words of `source.stale`. */
interface Stale {
  cause: StaleCauseOutput
  reason: string
}

const SIGN_IN_FIX = 'run `gh auth login`'
const SCOPE_FIX = 'run `gh auth refresh -s repo`'

/** A classic token without `repo` is told 404 for a private repository: GitHub hides what the token cannot read. */
const hiddenOrMissing = (repo: string): string =>
  `${repo} was not found: it is not there, or it is private and the token has no \`repo\` scope: ${SCOPE_FIX}`

const needsIssues = (repo: string): string => `the token needs Issues: read and write on ${repo}`

/** What an API failure means for the source: the cause and the words that name the fix. */
function staleOf(error: ApiError, repo: string): Stale {
  switch (error.cls) {
    case 'auth':
      return { cause: 'auth', reason: `${error.message}: ${SIGN_IN_FIX}` }
    case 'missing':
      return {
        cause: 'missing',
        reason: `${repo} was not found: it may be renamed or deleted, or ${needsIssues(repo)}`,
      }
    case 'rate_limit': {
      const until = error.resetAt === null ? '' : ` until ${new Date(error.resetAt * 1000).toISOString()}`
      return { cause: 'rate_limit', reason: `GitHub's rate limit is used up${until}` }
    }
    case 'network':
      return { cause: 'network', reason: error.message }
    case 'other':
      return { cause: 'other', reason: `${error.message} for ${repo}` }
  }
}

const projectNotFound = (project: string): string =>
  `${project} was not found: it is not there, or the token cannot see it`

/** What an API failure of a project's lookup means for the source. The other classes read as those of a repo. */
function staleOfProject(error: ApiError, project: string): Stale {
  switch (error.cls) {
    case 'missing':
      return { cause: 'missing', reason: projectNotFound(project) }
    case 'other':
      return { cause: 'other', reason: `${error.message} for ${project}` }
    default:
      return staleOf(error, project)
  }
}

/** A project over the cap is a stale source of cause `other`: the list would be short, so none is given. */
const projectCapped = (error: ProjectCapped): Stale => ({
  cause: 'other',
  reason: `${error.message}, more than Collide reads (${MAX_ITEMS} for each project)`,
})

/** The stale cause of a failure of a read: of the project it was reading, else of the repo. */
function failureHere(
  error: ApiError | Capped | ProjectCapped,
  repo: string,
  project: ProjectRef | null,
  days: number,
): Stale {
  if (error instanceof ProjectCapped) return projectCapped(error)
  if (project !== null && error instanceof ApiError) {
    const name = projectName(project)
    const stale = staleOfProject(error, name)
    return stale.reason.includes(name) ? stale : { ...stale, reason: `${stale.reason} (reading the items of ${name})` }
  }
  return failureOf(error, repo, days)
}

/** The token's scopes as the Projects check knows them: `undefined` until read, null for a token that has none. */
interface TokenScopes {
  scopes: string[] | null | undefined
}

/** Issues one listing may hold: GitHub's own limit on how far a list can be followed is not what is meant here. */
const MAX_PER_LISTING = 1000
const PER_PAGE = 100
const DEFAULT_CLOSED_DAYS = 30

/** A listing that holds more than `MAX_PER_LISTING` issues. The list is cut, so it is not used. */
class Capped extends Error {
  readonly repo: string
  readonly closed: boolean
  constructor(repo: string, closed: boolean) {
    super(`${repo} has more than ${MAX_PER_LISTING} ${closed ? 'closed' : 'open'} issues`)
    this.repo = repo
    this.closed = closed
  }
}

/** The cause and words of a failure of `list` or `get`: a cap, or an API failure. */
function failureOf(error: Capped | ApiError, repo: string, closedDays: number): Stale {
  if (error instanceof Capped) {
    return error.closed
      ? {
          cause: 'other',
          reason: `${error.message} in the last ${closedDays} days, more than Collide reads: lower closedDays`,
        }
      : { cause: 'other', reason: `${error.message}, more than Collide reads (${MAX_PER_LISTING} for each repository)` }
  }
  // The token reads the repository (the check passed) but not its issues: that is a missing permission.
  if (error.status === 403 && error.cls !== 'rate_limit') {
    return { cause: 'auth', reason: `${needsIssues(repo)} (GitHub answered 403)` }
  }
  return staleOf(error, repo)
}

const ID = /^([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)#([0-9]+)$/

export interface GithubOptions {
  /** The environment `gh` runs in. The provider's own by default. */
  env?: NodeJS.ProcessEnv
  /** Per request, in milliseconds. */
  timeoutMs?: number
  /** For a test: the clock, in epoch milliseconds. */
  now?: () => number
  /** The folder the pack keeps its data in; null for none. `COLLIDE_PACK_DATA` by default. */
  packData?: string | null
  /** For a test: the timers of the watch loop. The global ones by default. */
  timers?: Timers
}

/** The provider with the hooks its owner needs: `stop` ends the watch loop, `idle` waits for a pass that runs. */
export interface GithubSource {
  handlers: ProviderHandlers
  stop(): void
  idle(): Promise<void>
  /** What the last check found of each named project: its ids and the options of its status field. */
  projectsFound(): ProjectFound[]
}

/**
 * The provider's handlers. `initialize` checks the token and each repository and remembers what it found. The
 * check's failure goes out as `source.stale` (with its cause, and `quiet` for a board known only by its origin) in
 * two places: before `list` answers with the error, so the first mark Collide makes of the source already has the
 * cause and the quiet flag, and when `watch` starts. `list` answers with an error, so a source that cannot read
 * GitHub never answers an empty list that would clear the cached issues.
 */
export function githubProvider(options: GithubOptions = {}): ProviderHandlers {
  return githubSource(options).handlers
}

const DEFAULT_STATUS_FIELD = 'Status'
const DEFAULT_POLL_SECONDS = 30
const DEFAULT_RECONCILE_SECONDS = 3600
const DEFAULT_PROJECTS_POLL_SECONDS = 30
const MIN_RECONCILE_SECONDS = 5

/** A setting that is a whole number of at least `min`, else `fallback`. */
const wholeAtLeast = (value: unknown, min: number, fallback: number): number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min ? value : fallback

export function githubSource({
  env = process.env,
  timeoutMs,
  now = Date.now,
  packData,
  timers = realTimers,
}: GithubOptions = {}): GithubSource {
  let account: string | null = null
  let apiUrl = ''
  let origin: string | null = null
  let closedDays = DEFAULT_CLOSED_DAYS
  let client: ApiClient | null = null
  let repos: string[] = []
  let projects: ProjectRef[] = []
  let statusField = DEFAULT_STATUS_FIELD
  let mapping: Mapping | null | undefined
  let found: ProjectFound[] = []
  let quiet = false
  let initialized = false
  let stale: Stale | null = null
  let told: Stale | null = null
  let notifier: Notify | null = null
  // What `initialize` declared of the projects' options: the whole list as text, and its names (ts-0312-ge).
  let declaredList = ''
  let declaredNames = new Set<string>()

  /** What the source would declare now: the options read, or the mapping's names when the options are not known. */
  const wouldDeclare = (): StatusDecl[] => [
    ...INITIALIZE_RESULT.statuses,
    ...projectStatuses(mapping, stale === null ? found : null),
  ]

  const remember = (): void => {
    const statuses = wouldDeclare()
    declaredList = JSON.stringify(statuses)
    declaredNames = namesOf(statuses)
  }

  /**
   * Asks the host to start the source again when what it would declare differs from what it declared: the options it
   * can read now are not the list it declared (it could not read them then), or an item `holds` an option that list
   * lacks. Said once for each difference. A source that cannot read GitHub now says nothing.
   */
  const redeclareIfChanged = (send: Notify, holds: Array<string | null> = []): void => {
    if (projects.length === 0 || stale !== null) return
    const unseen = holds.filter((name): name is string => name !== null && !declaredNames.has(name))
    if (JSON.stringify(wouldDeclare()) === declaredList && unseen.length === 0) return
    remember()
    for (const name of unseen) declaredNames.add(name)
    send('source.redeclare', {})
  }

  /**
   * Sends the stale notice once for each different failure. From `watch` it goes after the answer to `watch`, which
   * is still being written; from `list` it goes at once, so it is written before the error answer.
   */
  const tell = (send: Notify, afterTheAnswer: boolean): void => {
    if (stale === null) return
    if (told !== null && told.cause === stale.cause && told.reason === stale.reason) return
    told = stale
    const params = { reason: stale.reason, cause: stale.cause, ...(quiet ? { quiet: true } : {}) }
    if (afterTheAnswer) setImmediate(() => send('source.stale', params))
    else send('source.stale', params)
  }

  const scopeCheck = async (api: ApiClient, repo: string): Promise<Stale | null> => {
    const path = `/repos/${repo}`
    let answer: Answer
    try {
      answer = await api.get(path)
    } catch (error) {
      // A classic token (it has scopes) without `repo` cannot tell a private repository from one that is not there.
      const classic = error instanceof ApiError && error.status === 404 && error.scopes !== null
      if (classic && !error.scopes.includes('repo')) return { cause: 'auth', reason: hiddenOrMissing(repo) }
      throw error
    }
    const body = answer.body as { private?: boolean } | null
    if (answer.scopes !== null) {
      // A classic token: it reads a private repository only with `repo`.
      if (body?.private === true && !answer.scopes.includes('repo')) {
        return { cause: 'auth', reason: `the token has no \`repo\` scope, which ${repo} (private) needs: ${SCOPE_FIX}` }
      }
      return null
    }
    // A fine-grained token has no scopes header: the issues answer says what it can do.
    try {
      await api.get(`${path}/issues?per_page=1`)
      return null
    } catch (error) {
      if (error instanceof ApiError && (error.status === 404 || error.status === 403) && error.cls !== 'rate_limit') {
        return { cause: 'auth', reason: `${needsIssues(repo)} (GitHub answered ${error.status})` }
      }
      throw error
    }
  }

  /**
   * Looks one project up and judges it. The token's scopes are read once, from the first GraphQL answer, else from one
   * `GET /user` (that this call carries `X-OAuth-Scopes` for a classic token is inferred, to check in the owner's live
   * run); a token with still none is treated as fine-grained. A classic token needs `project`; a fine-grained one is
   * judged by what GitHub lets it see of the project.
   */
  const projectCheck = async (api: ApiClient, ref: ProjectRef, token: TokenScopes): Promise<Stale | ProjectFound> => {
    const name = projectName(ref)
    let looked: Awaited<ReturnType<typeof lookupProject>> | ApiError
    try {
      looked = await lookupProject(api, ref, statusField)
    } catch (error) {
      // No answer to read scopes from, or no token to read them for: these are the failure.
      const answered = error instanceof ApiError && error.cls !== 'network' && error.cls !== 'rate_limit'
      if (!answered || error.status === 401) throw error
      looked = error
    }
    if (token.scopes === undefined) token.scopes = looked.scopes ?? (await api.get('/user')).scopes
    const { scopes } = token
    if (scopes !== null && !scopes.includes('project')) return { cause: 'auth', reason: lacksProjectScope(name) }
    if (looked instanceof ApiError) throw looked
    const { result } = looked
    switch (result.kind) {
      case 'found': {
        // An option named like a Stage 5 status could not be told apart from it: the board must rename one of them.
        const same = collidingOptions(result.project)
        if (same.length === 0) return result.project
        return {
          cause: 'other',
          reason:
            `${name} has a Status option named ${same.map((option) => `"${option}"`).join(', ')}, which Collide uses ` +
            'for a GitHub issue state (open, closed, not_planned): rename the option in the project',
        }
      }
      case 'not_found':
        return { cause: 'missing', reason: projectNotFound(name) }
      case 'refused':
        // A fine-grained token has no scope to name: it needs access to the project.
        return scopes === null
          ? { cause: 'auth', reason: projectAccess(name) }
          : { cause: 'auth', reason: `GitHub refused the token the project ${name}: ${result.said}` }
      case 'no_field':
        return {
          cause: 'other',
          reason: `${name} has no field named "${statusField}": add it, or name the field in status_mapping.github`,
        }
      case 'not_single_select':
        return { cause: 'other', reason: `the field "${statusField}" of ${name} is not a single-select field` }
    }
  }

  /** Reads the token, checks each repository, then each project. The first failure is the source's; null: all well. */
  const check = async (): Promise<Stale | null> => {
    let api: ApiClient
    client = null
    found = []
    try {
      // The token lives in the client, in memory, and nowhere else.
      const token = await readToken({ account, env })
      api = createClient({ apiUrl, token, now, ...(timeoutMs === undefined ? {} : { timeoutMs }) })
    } catch (error) {
      if (error instanceof GhError) return { cause: 'auth', reason: error.message }
      throw error
    }
    for (const repo of repos) {
      try {
        const failure = await scopeCheck(api, repo)
        if (failure !== null) return failure
      } catch (error) {
        if (error instanceof ApiError) return staleOf(error, repo)
        throw error
      }
    }
    const token: TokenScopes = { scopes: undefined }
    const kept: ProjectFound[] = []
    for (const project of projects) {
      try {
        const checked = await projectCheck(api, project, token)
        if ('cause' in checked) return checked
        kept.push(checked)
      } catch (error) {
        if (error instanceof ApiError) return staleOfProject(error, projectName(project))
        throw error
      }
    }
    found = kept
    client = api
    return null
  }

  // `told` is not cleared here: a failure that persists (a listing over the cap, say) passes the check each time.
  const recheck = async (send: Notify): Promise<void> => {
    if (repos.length === 0 && projects.length === 0) return
    stale = await check()
    redeclareIfChanged(send)
  }

  /** Every issue of one listing, from GitHub, as the pack reads them. Over `MAX_PER_LISTING` it is a `Capped`. */
  const listing = async (api: ApiClient, repo: string, query: string, closed: boolean) => {
    try {
      const { items } = await api.getAll(`/repos/${repo}/issues?${query}&per_page=${PER_PAGE}`, {
        maxPages: MAX_PER_LISTING / PER_PAGE,
      })
      return items.map(readIssue)
    } catch (error) {
      if (error instanceof TooManyPages) throw new Capped(repo, closed)
      throw error
    }
  }

  /** The issues of one repo: the open ones, and the closed ones of the window (the closed listing wins a tie). */
  const readIssues = async (api: ApiClient, repo: string, since: string): Promise<Issue[]> => {
    const open = await listing(api, repo, 'state=open&sort=updated&direction=desc', false)
    const closed = await listing(api, repo, `state=closed&since=${encodeURIComponent(since)}`, true)
    const byNumber = new Map<number, Issue>()
    for (const issue of open) byNumber.set(issue.number, issue)
    for (const issue of closed) if (!closedBefore(issue, since)) byNumber.set(issue.number, issue)
    return [...byNumber.values()]
  }

  /** Makes a failure of the watch loop the source's stale cause, and tells it. */
  const failed = (error: unknown, repo: string, project: ProjectRef | null): void => {
    stale =
      error instanceof ApiError || error instanceof Capped || error instanceof ProjectCapped
        ? failureHere(error, repo, project, closedDays)
        : { cause: 'other', reason: error instanceof Error ? error.message : String(error) }
    if (notifier !== null) tell(notifier, false)
  }

  const watcher = createWatcher({
    now,
    timers,
    packData: packData === undefined ? (process.env.COLLIDE_PACK_DATA ?? '') || null : packData,
    closedDays: () => closedDays,
    repos: () => repos,
    api: () => client,
    readRepo: readIssues,
    taskOf: (issue, repo) => taskOf(issue, repo, origin),
    projects: () => found,
    readProject: (api, project) => readProjectItems(api, project, statusField),
    overlay: (plain, items) => projectTasks(plain, items, origin, mapping),
    fail: failed,
    projectsRead(items) {
      if (notifier !== null) redeclareIfChanged(notifier, items.map((item) => item.status))
    },
    recovered() {
      if (stale?.cause === 'rate_limit') {
        stale = null
        told = null
      }
    },
  })

  /**
   * Runs `read` against the client, once the source is known to be readable. A failure goes out as `source.stale`
   * first (the host applies the notice before its own failed-call mark) and then fails the call; a success clears
   * what was told, so the same failure later is told again.
   */
  const reading = async <T>(
    send: Notify,
    read: (api: ApiClient) => Promise<T>,
    failure: (error: ApiError | Capped | ProjectCapped) => Stale,
  ): Promise<T> => {
    // A failed check is tried again, so signing in again is enough: no restart.
    if (stale !== null) await recheck(send)
    if (stale === null && client !== null) {
      try {
        const answer = await read(client)
        told = null
        return answer
      } catch (error) {
        if (!(error instanceof ApiError) && !(error instanceof Capped) && !(error instanceof ProjectCapped)) throw error
        stale = failure(error)
      }
    }
    if (stale === null) throw new Error('the GitHub source has no client: send initialize first')
    tell(send, false)
    throw new Error(stale.reason)
  }

  /**
   * Runs one write. A source that cannot read GitHub refuses it with the stale reason. A failure of the token, the
   * rate limit or the network is the source's stale cause: it goes out as `source.stale` before the refusal, as for a
   * read.
   */
  const writing = async (send: Notify, params: ApplyParamsOutput): Promise<ApplyResultInput> => {
    if (stale !== null) await recheck(send)
    if (stale === null && client !== null) {
      try {
        const env = {
          api: client,
          repos,
          origin,
          projects: found,
          statusField,
          mapping,
          note: (task: TaskInput, made?: Made) => watcher.note(task, made),
        }
        const answer = await applyOp(env, params)
        told = null
        return answer
      } catch (error) {
        if (!(error instanceof ApiError)) throw error
        const repo = /^([^#]+)#/.exec(params.id ?? '')?.[1] ?? ''
        stale = failureOf(error, repo, closedDays)
      }
    }
    if (stale === null) throw new Error('the GitHub source has no client: send initialize first')
    tell(send, false)
    return { outcome: 'refused', message: stale.reason }
  }

  const handlers: ProviderHandlers = {
    async initialize(params: InitializeParamsOutput): Promise<InitializeResultInput> {
      const config = params.config
      account = typeof config.account === 'string' && config.account !== '' ? config.account : null
      apiUrl = checkApiUrl(typeof config.apiUrl === 'string' ? config.apiUrl : 'https://api.github.com')
      const days = config.closedDays
      closedDays = typeof days === 'number' && Number.isInteger(days) && days > 0 ? days : DEFAULT_CLOSED_DAYS
      const boardOrigin = params.board?.origin
      origin = typeof boardOrigin === 'string' && isRepoName(boardOrigin) ? boardOrigin : null
      const set = effectiveRepos(params.board)
      repos = set.repos
      quiet = set.quiet
      projects = namedProjects(params.board)
      mapping = params.board?.status_mapping
      const field = params.board?.status_mapping?.status_field
      statusField = typeof field === 'string' && field !== '' ? field : DEFAULT_STATUS_FIELD
      initialized = true
      stale = null
      told = null
      watcher.reset()
      watcher.configure(
        wholeAtLeast(config.pollSeconds, 1, DEFAULT_POLL_SECONDS),
        wholeAtLeast(config.reconcileSeconds, MIN_RECONCILE_SECONDS, DEFAULT_RECONCILE_SECONDS),
        wholeAtLeast(config.projectsPollSeconds, 1, DEFAULT_PROJECTS_POLL_SECONDS),
      )
      found = []
      if (repos.length > 0 || projects.length > 0) stale = await check()
      // A source that cannot read GitHub does not know the options: it declares what the mapping lists.
      remember()
      return projects.length === 0 ? INITIALIZE_RESULT : projectsResult(params.board, stale === null ? found : null)
    },
    async list(_params, send): Promise<ListResultInput> {
      if (!initialized) throw new Error('the provider is not initialized: send initialize first')
      if (repos.length === 0 && projects.length === 0) return { tasks: [] }
      let inRepo = ''
      let inProject: ProjectFound | null = null
      const since = windowStart(now(), closedDays)
      const answer = await reading(
        send,
        async (api) => {
          const rest: TaskInput[] = []
          for (const repo of repos) {
            inRepo = repo
            const issues = await readIssues(api, repo, since)
            rest.push(...issues.map((issue) => taskOf(issue, repo, origin)))
          }
          const items: ProjectItem[] = []
          for (const project of found) {
            inProject = project
            items.push(...(await readProjectItems(api, project, statusField)))
          }
          return { rest, items, tasks: projectTasks(rest, items, origin, mapping) }
        },
        (error) =>
          error instanceof ProjectCapped ? projectCapped(error) : failureHere(error, inRepo, inProject, closedDays),
      )
      // The watcher is seeded with what the tasks are made of, so that each pass can tell what differs.
      watcher.seed(answer.rest, answer.items)
      redeclareIfChanged(send, answer.items.map((item) => item.status))
      return { tasks: answer.tasks }
    },
    async get(params, send): Promise<GetResultInput> {
      if (!initialized) throw new Error('the provider is not initialized: send initialize first')
      const draft = DRAFT_ID.exec(params.id)
      if (draft !== null) {
        const project = found.find((named) => sameProject(named, draft[1] ?? '', draft[2] ?? ''))
        if (project === undefined) return {}
        return reading(
          send,
          async (api) => {
            const item = await readItem(api, project, draft[3] ?? '', statusField)
            return item === null || !isDraft(item) ? {} : { task: draftTask(item, mapping) }
          },
          (error) => failureHere(error, '', project, closedDays),
        )
      }
      const match = ID.exec(params.id)
      if (match === null) return {}
      const named = repos.find((name) => sameRepo(name, match[1] ?? ''))
      const repo = named ?? match[1] ?? ''
      // An issue of a repo the board does not read is there only when a project holds it.
      if (named === undefined && found.length === 0) return {}
      return reading(
        send,
        async (api) => {
          let task: TaskInput | null = null
          if (named !== undefined) {
            try {
              const answer = await api.get(`/repos/${named}/issues/${match[2]}`, { refuseRedirects: true })
              task = taskOf(readIssue(answer.body), named, origin)
            } catch (error) {
              // Not found, deleted (410) and moved (301) are answers: there is no such issue here.
              const gone = error instanceof ApiError && error.status !== null && [301, 404, 410].includes(error.status)
              if (!gone) throw error
            }
            if (task === null || found.length === 0) return task === null ? {} : { task }
          }
          const read = await readIssueItems(api, found, repo, Number(match[2]), statusField)
          const held = read?.held[0]
          if (read === null || held === undefined) return task === null ? {} : { task }
          return { task: heldTask(task ?? taskOf(read.content.issue, read.content.repo, origin), held, mapping) }
        },
        (error) => failureHere(error, repo, null, closedDays),
      )
    },
    async apply(params, send): Promise<ApplyResultInput> {
      if (!initialized) throw new Error('the provider is not initialized: send initialize first')
      return writing(send, params)
    },
    watch(_params, send) {
      notifier = send
      tell(send, true)
      watcher.start(send)
      return {}
    },
  }
  return { handlers, stop: () => watcher.stop(), idle: () => watcher.idle(), projectsFound: () => found }
}

/** Serves the provider over stdin and stdout until the input ends. */
export function serveGithub(options: GithubOptions = {}): Promise<void> {
  const { handlers, stop } = githubSource(options)
  return defineProvider(handlers).finally(stop)
}
