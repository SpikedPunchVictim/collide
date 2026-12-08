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
  /** Items per page of a list. */
  pageSize: number
  /** Answer every request with this status, for a failure class. 403 with `rateLimited` is a rate limit. */
  failWith: { status: number; rateLimited?: boolean } | null
  /** Hold every answer for this many milliseconds (a timeout). */
  delayMs: number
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

export const publicRepo = (issues: Array<Record<string, unknown>> = manyIssues(5)): FakeRepo => ({
  body: fixture('repo'),
  issues,
})

export const privateRepo = (issues: Array<Record<string, unknown>> = manyIssues(1)): FakeRepo => ({
  body: fixture('repo-private'),
  issues,
})

const REPO_PATH = /^\/repos\/([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)(\/issues)?$/

export async function startFakeGithub(repos: Record<string, FakeRepo> = {}): Promise<FakeGithub> {
  const fake: FakeGithub = {
    url: '',
    requests: [],
    repos: new Map(Object.entries(repos)),
    scopes: 'repo',
    pageSize: 2,
    failWith: null,
    delayMs: 0,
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
        'x-ratelimit-remaining': '4999',
        'x-ratelimit-reset': '1893456000',
        'x-ratelimit-resource': 'core',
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
      const match = REPO_PATH.exec(target.pathname)
      const repo = match?.[1] === undefined ? undefined : fake.repos.get(match[1])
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
      const perPage = Math.min(Number(target.searchParams.get('per_page') ?? fake.pageSize), 100)
      const page = Number(target.searchParams.get('page') ?? 1)
      const items = repo.issues.slice((page - 1) * perPage, page * perPage)
      const last = Math.max(1, Math.ceil(repo.issues.length / perPage))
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
    if (fake.delayMs > 0) setTimeout(respond, fake.delayMs).unref()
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
