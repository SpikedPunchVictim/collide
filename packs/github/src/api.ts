// A thin client over Node's `fetch` for the GitHub REST API and its GraphQL endpoint. It sends the token only to the
// host `apiUrl` names: a redirect or a `Link` to any other origin is refused, so the token cannot be sent elsewhere.
// Every error text is scrubbed of the token.

/** The failure classes of the pack: what the app can act on. */
export type FailureClass = 'network' | 'auth' | 'rate_limit' | 'missing' | 'other'

export class ApiError extends Error {
  readonly cls: FailureClass
  /** The HTTP status, when GitHub answered. */
  readonly status: number | null
  /** When a rate limit lifts, in epoch seconds, when GitHub said. */
  readonly resetAt: number | null
  /** What GitHub said in its own words (the `message` of the body), scrubbed of the token; '' when it said none. */
  readonly said: string
  /** `X-OAuth-Scopes` of the failed answer, read as `Answer.scopes` is: null when it had no such header. */
  readonly scopes: string[] | null
  constructor(
    cls: FailureClass,
    message: string,
    status: number | null = null,
    resetAt: number | null = null,
    said = '',
    scopes: string[] | null = null,
  ) {
    super(message)
    this.name = 'ApiError'
    this.cls = cls
    this.status = status
    this.resetAt = resetAt
    this.said = said
    this.scopes = scopes
  }
}

/** A listing that has more pages than the caller allows: the list is cut, so it is not used. */
export class TooManyPages extends ApiError {
  readonly maxPages: number
  constructor(maxPages: number) {
    super('other', `the list has more than ${maxPages} pages`)
    this.name = 'TooManyPages'
    this.maxPages = maxPages
  }
}

/** The rate-limit headers of the last answer, `epoch seconds` for the reset. A value GitHub did not send is absent. */
export interface RateLimit {
  limit?: number
  remaining?: number
  resetAt?: number
  /** What the latest GraphQL query cost, in points, when the query asked for `rateLimit { cost }`. */
  cost?: number
}

/** The text with every copy of the token replaced. */
export const scrub = (text: string, token: string): string => (token === '' ? text : text.split(token).join('***'))

const API_HOST = 'https://api.github.com'

/**
 * The `apiUrl` setting, as an origin with no trailing slash. Only `https://api.github.com` and a loopback address with
 * a port (`http://127.0.0.1:<port>` or `http://localhost:<port>`, which the tests' fake server uses) are allowed.
 */
export function checkApiUrl(raw: string): string {
  const refuse = (why: string): never => {
    throw new Error(`the apiUrl setting of collide/github must be ${API_HOST} or http://127.0.0.1:<port>; ${why}`)
  }
  let url: URL
  try {
    url = new URL(raw)
  } catch {
    return refuse('this is not a URL')
  }
  if (url.username !== '' || url.password !== '') return refuse('it holds a user name or password')
  if (url.pathname !== '/' || url.search !== '' || url.hash !== '') return refuse('it has a path, query or fragment')
  if (url.origin === API_HOST) return API_HOST
  const loopback = url.protocol === 'http:' && (url.hostname === '127.0.0.1' || url.hostname === 'localhost')
  if (loopback && url.port !== '') return url.origin
  return refuse('the token is never sent to another host')
}

export interface ClientOptions {
  /** A checked `apiUrl` (see `checkApiUrl`). */
  apiUrl: string
  token: string
  /** Per request, in milliseconds. */
  timeoutMs?: number
  /** For a test: the function that sends the request. Node's `fetch` by default. */
  fetch?: typeof fetch
  /** For a test: the clock, in epoch milliseconds. */
  now?: () => number
}

export interface Answer {
  status: number
  /** The parsed JSON body; null for a 304 or an empty body. */
  body: unknown
  etag: string | null
  /** `X-OAuth-Scopes`: the scopes of a classic token, possibly none; null when there is no such header. */
  scopes: string[] | null
  notModified: boolean
  /** The `rel="next"` URL of the `Link` header, as GitHub gave it, or null. */
  next: string | null
}

export interface ListAnswer {
  items: unknown[]
  /** The ETag of the first page. */
  etag: string | null
  /** The first page answered 304: nothing changed, and `items` is empty. */
  notModified: boolean
}

/** One entry of the `errors` list of a GraphQL answer, scrubbed of the token. */
export interface GraphqlError {
  /** GitHub's error `type` (`NOT_FOUND`, `INSUFFICIENT_SCOPES`, ...), null when the entry has none. */
  type: string | null
  message: string
  /** The `path` of the response the error is about, as strings; empty when it has none. */
  path: string[]
}

export interface GraphqlAnswer {
  /** The `data` of the answer: an object. */
  data: Record<string, unknown>
  /** The `errors` of an answer that also had `data` (a partial answer); empty for a clean one. */
  errors: GraphqlError[]
  /** `X-OAuth-Scopes` of the answer, as `Answer.scopes`. */
  scopes: string[] | null
}

export interface ApiClient {
  /** One request. A 304 is an answer; any other status outside 200..299 throws an `ApiError`. */
  get(path: string, options?: { etag?: string | null; refuseRedirects?: boolean }): Promise<Answer>
  /** A write: a PATCH with a JSON body. A redirect is refused, as for `get` with `refuseRedirects`. */
  patch(path: string, body: object): Promise<Answer>
  /** A write: a POST with a JSON body. A redirect is refused. */
  post(path: string, body: object): Promise<Answer>
  /**
   * One GraphQL request: a POST of `{ query, variables }` to `<apiUrl>/graphql`, sent as `post` is. A body with
   * `errors` and no `data` throws an `ApiError` (see `classOfErrors`); one with `data` and `errors` is returned whole.
   */
  graphql(query: string, variables?: Record<string, unknown>): Promise<GraphqlAnswer>
  /** A list, followed through `Link` to its last page. */
  getAll(path: string, options?: { etag?: string | null; maxPages?: number }): Promise<ListAnswer>
  /** The rate limit of the latest answer: its headers, and the points of a GraphQL query that asked for them. */
  rateLimit(): RateLimit
}

const REDIRECTS = [301, 302, 307, 308]
const MAX_REDIRECTS = 3

/** The scopes of a classic token, from `X-OAuth-Scopes` (none is `[]`); null when the answer has no such header. */
const scopesOf = (response: Response): string[] | null => {
  const header = response.headers.get('x-oauth-scopes')
  return header === null ? null : header.split(',').map((scope) => scope.trim()).filter((scope) => scope !== '')
}

/** The most characters of GitHub's own words an error keeps. */
const SAID_MAX = 300

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/**
 * The class of a GraphQL `errors` list. GitHub documents the error `type` (`INSUFFICIENT_SCOPES`, `NOT_FOUND`,
 * `RATE_LIMITED`) and the words of its messages; that these arrive in a 200 body, and their exact shape, are inferred,
 * to check in the owner's live run.
 */
export const classOfErrors = (errors: GraphqlError[]): FailureClass => {
  if (errors.some((error) => error.type === 'RATE_LIMITED')) return 'rate_limit'
  if (errors.some((error) => error.type === 'INSUFFICIENT_SCOPES' || /\bscopes?\b/i.test(error.message))) return 'auth'
  if (errors.some((error) => error.type === 'NOT_FOUND' || /could not resolve/i.test(error.message))) return 'missing'
  return 'other'
}

const numberOf = (value: string | null): number | undefined => {
  if (value === null || value.trim() === '') return undefined
  const number = Number(value)
  return Number.isFinite(number) ? number : undefined
}

/** The `rel="next"` target of a `Link` header. */
const nextOf = (link: string | null): string | null => {
  if (link === null) return null
  for (const part of link.split(',')) {
    const match = /<([^>]*)>\s*;\s*rel="?next"?/.exec(part)
    if (match?.[1] !== undefined) return match[1]
  }
  return null
}

export function createClient({
  apiUrl,
  token,
  timeoutMs = 15_000,
  fetch: send = fetch,
  now = Date.now,
}: ClientOptions): ApiClient {
  let latest: RateLimit = {}
  const safe = (text: string): string => scrub(text, token)

  const request = async (
    url: string,
    etag: string | null | undefined,
    refuseRedirects = false,
    write: { method: 'PATCH' | 'POST'; body: object } | null = null,
  ): Promise<Answer> => {
    // A used-up limit is not asked again before it lifts: the call fails as GitHub would have failed it.
    if (latest.remaining === 0 && latest.resetAt !== undefined && latest.resetAt * 1000 > now()) {
      throw new ApiError('rate_limit', "GitHub's rate limit is used up (no request was sent)", null, latest.resetAt)
    }
    let target = url
    for (let hops = 0; ; hops += 1) {
      const headers: Record<string, string> = {
        Authorization: `Bearer ${token}`,
        Accept: 'application/vnd.github+json',
        'X-GitHub-Api-Version': '2022-11-28',
        'User-Agent': 'collide-github',
      }
      if (etag !== null && etag !== undefined && hops === 0) headers['If-None-Match'] = etag
      if (write !== null) headers['Content-Type'] = 'application/json'
      let response: Response
      try {
        response = await send(target, {
          headers,
          redirect: 'manual',
          signal: AbortSignal.timeout(timeoutMs),
          ...(write === null ? {} : { method: write.method, body: JSON.stringify(write.body) }),
        })
      } catch (error) {
        const timedOut = error instanceof Error && (error.name === 'TimeoutError' || error.name === 'AbortError')
        const cause = error instanceof Error ? error.message : String(error)
        const why = timedOut ? `timed out after ${timeoutMs} ms` : cause
        throw new ApiError('network', safe(`GitHub could not be reached at ${apiUrl}: ${why}`))
      }
      const limit = numberOf(response.headers.get('x-ratelimit-limit'))
      const remaining = numberOf(response.headers.get('x-ratelimit-remaining'))
      const resetAt = numberOf(response.headers.get('x-ratelimit-reset'))
      latest = {
        ...(limit === undefined ? {} : { limit }),
        ...(remaining === undefined ? {} : { remaining }),
        ...(resetAt === undefined ? {} : { resetAt }),
      }
      if (REDIRECTS.includes(response.status)) {
        if (refuseRedirects) {
          throw new ApiError('missing', `GitHub says the address moved (HTTP ${response.status})`, response.status)
        }
        const location = response.headers.get('location')
        const next = location === null ? null : new URL(location, target)
        if (next === null || next.origin !== apiUrl) {
          throw new ApiError('other', 'GitHub redirected to another host; the token is not sent there', response.status)
        }
        if (hops >= MAX_REDIRECTS) throw new ApiError('other', 'GitHub redirected too many times', response.status)
        target = next.href
        continue
      }
      return answerOf(response, resetAt)
    }
  }

  const answerOf = async (response: Response, resetAt: number | undefined): Promise<Answer> => {
    const status = response.status
    const text = status === 304 ? '' : await response.text()
    if (status === 304 || (status >= 200 && status < 300)) {
      return {
        status,
        body: text === '' ? null : (JSON.parse(text) as unknown),
        etag: response.headers.get('etag'),
        scopes: scopesOf(response),
        notModified: status === 304,
        next: nextOf(response.headers.get('link')),
      }
    }
    let said = ''
    try {
      const parsed = JSON.parse(text) as { message?: unknown }
      if (typeof parsed.message === 'string') said = parsed.message
    } catch {
      // The body was not JSON: the status says enough.
    }
    const detail = safe(said === '' ? `HTTP ${status}` : `HTTP ${status}: ${said}`)
    const exhausted = response.headers.get('x-ratelimit-remaining') === '0'
    const words = safe(said)
    const scopes = scopesOf(response)
    if (status === 401) throw new ApiError('auth', `GitHub rejected the token (${detail})`, status, null, words, scopes)
    if (status === 429 || (status === 403 && exhausted)) {
      const message = `GitHub's rate limit is used up (${detail})`
      throw new ApiError('rate_limit', message, status, resetAt ?? null, words, scopes)
    }
    if (status === 404) throw new ApiError('missing', `GitHub says not found (${detail})`, status, null, words, scopes)
    throw new ApiError('other', `GitHub answered ${detail}`, status, null, words, scopes)
  }

  /** The error list of a GraphQL body, scrubbed; an entry that is not an object with a message is dropped. */
  const errorsOf = (raw: unknown): GraphqlError[] => {
    if (!Array.isArray(raw)) return []
    const errors: GraphqlError[] = []
    for (const entry of raw) {
      if (!isRecord(entry) || typeof entry.message !== 'string') continue
      const path = Array.isArray(entry.path) ? entry.path.map((step) => safe(String(step))) : []
      const type = typeof entry.type === 'string' ? safe(entry.type) : null
      errors.push({ type, message: safe(entry.message), path })
    }
    return errors
  }

  /** The `rateLimit { cost limit remaining resetAt }` of a query, when it asked for it, joins the rate limit. */
  const readPoints = (data: Record<string, unknown>) => {
    const points = data.rateLimit
    if (!isRecord(points)) return
    const reset = typeof points.resetAt === 'string' ? Date.parse(points.resetAt) / 1000 : Number.NaN
    const read = (value: unknown): number | undefined => (typeof value === 'number' ? value : undefined)
    const fields = {
      cost: read(points.cost),
      limit: read(points.limit),
      remaining: read(points.remaining),
      resetAt: Number.isFinite(reset) ? reset : undefined,
    }
    for (const [name, value] of Object.entries(fields)) {
      if (value !== undefined) latest = { ...latest, [name]: value }
    }
  }

  const graphqlOf = (answer: Answer): GraphqlAnswer => {
    const { body } = answer
    if (!isRecord(body)) throw new ApiError('other', 'GitHub answered GraphQL with something else', answer.status)
    const errors = errorsOf(body.errors)
    if (!isRecord(body.data)) {
      if (errors.length === 0) throw new ApiError('other', 'GitHub answered GraphQL with no data', answer.status)
      const said = errors.map((error) => error.message).join('; ').slice(0, SAID_MAX)
      const cls = classOfErrors(errors)
      const resetAt = cls === 'rate_limit' ? (latest.resetAt ?? null) : null
      const message = `GitHub's GraphQL answer had errors (${said})`
      throw new ApiError(cls, message, answer.status, resetAt, said, answer.scopes)
    }
    readPoints(body.data)
    return { data: body.data, errors, scopes: answer.scopes }
  }

  return {
    get: (path, options = {}) => request(`${apiUrl}${path}`, options.etag, options.refuseRedirects),
    patch: (path, body) => request(`${apiUrl}${path}`, null, true, { method: 'PATCH', body }),
    post: (path, body) => request(`${apiUrl}${path}`, null, true, { method: 'POST', body }),
    graphql: async (query, variables = {}) =>
      graphqlOf(await request(`${apiUrl}/graphql`, null, true, { method: 'POST', body: { query, variables } })),
    async getAll(path, { etag, maxPages = 100 } = {}) {
      const first = await request(`${apiUrl}${path}`, etag)
      if (first.notModified) return { items: [], etag: first.etag, notModified: true }
      const items: unknown[] = []
      let page = first
      for (let count = 1; ; count += 1) {
        if (!Array.isArray(page.body)) throw new ApiError('other', 'GitHub answered a list with something else')
        items.push(...page.body)
        if (page.next === null) break
        if (count >= maxPages) throw new TooManyPages(maxPages)
        const next = new URL(page.next, apiUrl)
        if (next.origin !== apiUrl) {
          throw new ApiError('other', 'GitHub linked to another host; the token is not sent there')
        }
        page = await request(next.href, null)
      }
      return { items, etag: first.etag, notModified: false }
    },
    rateLimit: () => latest,
  }
}
