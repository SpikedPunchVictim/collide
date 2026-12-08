// A fake GitHub REST API on a loopback `node:http` server. It serves the fixtures, counts requests, speaks ETag,
// `Link`, `X-OAuth-Scopes` and the rate-limit headers, and keeps mutable state. The real API is never reached.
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
}

export interface FakeGithub {
  /** `http://127.0.0.1:<port>`. */
  url: string
  requests: RequestLog[]
  /** The repositories by full name. */
  repos: Map<string, FakeRepo>
  /** The `X-OAuth-Scopes` value sent on every answer; null sends no such header (a fine-grained token). */
  scopes: string | null
  /** Items per page of a list that does not say `per_page`. */
  pageSize: number
  /** The most items one page holds, whatever `per_page` asks for (GitHub's is 100); a test lowers it to get pages. */
  maxPerPage: number
  /** The `X-RateLimit-Remaining` value sent on every answer. */
  remaining: number
  /** The `X-RateLimit-Reset` value sent on every answer, in epoch seconds. */
  resetAt: number
  /** Answer every request with this status, for a failure class. 403 with `rateLimited` is a rate limit. */
  failWith: { status: number; rateLimited?: boolean } | null
  /** Hold every answer for this many milliseconds (a timeout). */
  delayMs: number
  /**
   * Hold the answers of listings that ask for `state=all` (the watch's poll), and of the reads of one issue, until this
   * settles.
   */
  hold: Promise<void> | null
  /** Redirect `GET /repos/<repo>` to this absolute URL (another host). */
  redirectTo: string | null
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

export const publicRepo = (issues: Array<Record<string, unknown>> = manyIssues(5)): FakeRepo => ({
  body: fixture('repo'),
  issues,
})

export const privateRepo = (issues: Array<Record<string, unknown>> = manyIssues(1)): FakeRepo => ({
  body: fixture('repo-private'),
  issues,
})

const REPO_PATH = /^\/repos\/([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)(?:(\/issues)(?:\/([0-9]+))?)?$/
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
    pageSize: 2,
    maxPerPage: 100,
    remaining: 4999,
    resetAt: 1893456000,
    failWith: null,
    delayMs: 0,
    hold: null,
    redirectTo: null,
    close: () => Promise.resolve(),
  }
  const server: Server = createServer((request, response) => {
    const address = server.address() as AddressInfo
    const base = `http://127.0.0.1:${address.port}`
    const target = new URL(request.url ?? '/', base)
    fake.requests.push({
      method: request.method ?? 'GET',
      path: `${target.pathname}${target.search}`,
      headers: request.headers,
    })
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
      if (fake.scopes !== null) headers['x-oauth-scopes'] = fake.scopes
      response.writeHead(status, headers)
      response.end(status === 304 ? undefined : JSON.stringify(body))
    }
    const respond = () => {
      if (request.headers.authorization !== `Bearer ${FAKE_TOKEN}`) return answer(401, fixture('error-bad-credentials'))
      if (fake.failWith !== null) {
        const { status, rateLimited } = fake.failWith
        const body = fixture(rateLimited ? 'error-rate-limit' : 'error-forbidden')
        return answer(status, body, rateLimited ? { 'x-ratelimit-remaining': '0' } : {})
      }
      const moved = MOVED_PATH.exec(target.pathname)
      if (moved !== null) return answer(200, { ...fixture('issue'), number: Number(moved[1]) })
      const match = REPO_PATH.exec(target.pathname)
      // GitHub names are not case sensitive: `Acme/Edge` is `acme/edge`.
      const repo =
        match?.[1] === undefined
          ? undefined
          : [...fake.repos].find(([name]) => name.toLowerCase() === match[1]?.toLowerCase())?.[1]
      if (match === null || repo === undefined) return answer(404, fixture('error-not-found'))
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
    const held = fake.hold !== null && (target.search.includes('state=all') || /\/issues\/\d+$/.test(target.pathname))
    if (held) void fake.hold?.then(respond)
    else if (fake.delayMs > 0) setTimeout(respond, fake.delayMs).unref()
    else respond()
  })
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  fake.url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  fake.close = () =>
    new Promise<void>((resolve) => {
      server.closeAllConnections()
      server.close(() => resolve())
    })
  return fake
}
