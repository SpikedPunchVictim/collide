import { defineProvider } from '@collide/pack-sdk'
import type {
  BoardInfoOutput,
  GetResultInput,
  InitializeParamsOutput,
  InitializeResultInput,
  ListResultInput,
  Notify,
  ProviderHandlers,
  StaleCauseOutput,
} from '@collide/pack-sdk'
import { ApiError, checkApiUrl, createClient } from './api.ts'
import type { ApiClient } from './api.ts'
import { GhError, readToken } from './gh.ts'

const REPO_PATTERN = '[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+'
const ID_PATTERN = `^${REPO_PATTERN}#[0-9]+$`

const STATUSES = [
  { name: 'open', category: 'ready' },
  { name: 'closed', category: 'done' },
  { name: 'not_planned', category: 'dropped' },
] as const

/** GitHub lets an item go from any state to any other: close as done, close as not planned, reopen. */
const TRANSITIONS = [
  { from: 'open', to: 'closed' },
  { from: 'open', to: 'not_planned' },
  { from: 'closed', to: 'open' },
  { from: 'closed', to: 'not_planned' },
  { from: 'not_planned', to: 'open' },
  { from: 'not_planned', to: 'closed' },
]

/** The ops are declared here and implemented by the write item (`ts-0175-gz`). */
const OPS = [
  {
    name: 'setStatus',
    args: {
      type: 'object',
      properties: { status: { enum: STATUSES.map((status) => status.name) } },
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

const REPO = new RegExp(`^${REPO_PATTERN}$`)

/** A name that is `owner/repo` and cannot climb a path: a URL is built from it. */
const isRepoName = (name: string): boolean =>
  REPO.test(name) && !name.split('/').some((part) => part === '.' || part === '..')

/**
 * The repositories the source reads: `board.repos` when there are some, otherwise the `origin` repository, otherwise
 * none. `quiet` is true for the origin alone: a board that never asked for GitHub is not told that it is signed out.
 */
export function effectiveRepos(board: BoardInfoOutput | null | undefined): { repos: string[]; quiet: boolean } {
  const named = (board?.repos ?? []).filter(isRepoName)
  if (named.length > 0) return { repos: named, quiet: false }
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

export interface GithubOptions {
  /** The environment `gh` runs in. The provider's own by default. */
  env?: NodeJS.ProcessEnv
  /** Per request, in milliseconds. */
  timeoutMs?: number
}

/**
 * The provider's handlers. `initialize` checks the token and each repository and remembers what it found. The
 * check's failure goes out as `source.stale` (with its cause, and `quiet` for a board known only by its origin) in
 * two places: before `list` answers with the error, so the first mark Collide makes of the source already has the
 * cause and the quiet flag, and when `watch` starts. `list` answers with an error, so a source that cannot read
 * GitHub never answers an empty list that would clear the cached issues.
 */
export function githubProvider({ env = process.env, timeoutMs }: GithubOptions = {}): ProviderHandlers {
  let account: string | null = null
  let apiUrl = ''
  let repos: string[] = []
  let quiet = false
  let initialized = false
  let stale: Stale | null = null
  let told: Stale | null = null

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
    const answer = await api.get(path)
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

  /** Reads the token and checks each repository. The first failure is the source's. Null means all is well. */
  const check = async (): Promise<Stale | null> => {
    let api: ApiClient
    try {
      // The token lives in the client, in memory, and nowhere else.
      const token = await readToken({ account, env })
      api = createClient({ apiUrl, token, ...(timeoutMs === undefined ? {} : { timeoutMs }) })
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
    return null
  }

  const recheck = async (): Promise<void> => {
    if (repos.length === 0) return
    stale = await check()
    if (stale === null) told = null
  }

  return {
    async initialize(params: InitializeParamsOutput): Promise<InitializeResultInput> {
      const config = params.config
      account = typeof config.account === 'string' && config.account !== '' ? config.account : null
      apiUrl = checkApiUrl(typeof config.apiUrl === 'string' ? config.apiUrl : 'https://api.github.com')
      const set = effectiveRepos(params.board)
      repos = set.repos
      quiet = set.quiet
      initialized = true
      stale = null
      told = null
      if (repos.length > 0) stale = await check()
      return INITIALIZE_RESULT
    },
    async list(_params, send): Promise<ListResultInput> {
      if (!initialized) throw new Error('the provider is not initialized: send initialize first')
      // A failed check is tried again, so signing in again is enough: no restart.
      if (stale !== null) await recheck()
      if (stale !== null) {
        tell(send, false)
        throw new Error(stale.reason)
      }
      return { tasks: [] }
    },
    get(): GetResultInput {
      if (!initialized) throw new Error('the provider is not initialized: send initialize first')
      return {}
    },
    apply() {
      throw new Error('the GitHub source cannot write yet: ts-0175-gz brings setStatus and comment')
    },
    watch(_params, send) {
      tell(send, true)
      return {}
    },
  }
}

/** Serves the provider over stdin and stdout until the input ends. */
export function serveGithub(options: GithubOptions = {}): Promise<void> {
  return defineProvider(githubProvider(options))
}
