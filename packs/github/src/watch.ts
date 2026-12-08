// The watch of the GitHub pack: a poll of each repo every `pollSeconds`, a full reconcile every `reconcileSeconds`, and
// the pacing and pausing that GitHub's limits and failures ask for. It holds the version of every task it knows, as the
// last `list` or notice left it, and tells core only what differs from that.
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Notify, TaskInput } from '@collide/pack-sdk'
import { ApiError, TooManyPages } from './api.ts'
import type { ApiClient } from './api.ts'
import { diffOf } from './changes.ts'
import { closedBefore, readIssue, sameRepo, windowStart } from './issues.ts'
import type { Issue } from './issues.ts'

/** The timers of the loop, which a test replaces. They never keep the process alive. */
export interface Timers {
  set(run: () => void, ms: number): unknown
  clear(handle: unknown): void
}

/** The global timers, read when called so that a test's fake timers are the ones used. */
export const realTimers: Timers = {
  set(run, ms) {
    const handle = setTimeout(run, ms)
    handle.unref?.()
    return handle
  },
  clear: (handle) => clearTimeout(handle as NodeJS.Timeout),
}

/** The file in the pack's data folder that holds the time of the last full reconcile, in epoch milliseconds. */
export const LAST_RECONCILE_FILE = 'last-reconcile'

/** A poll or reconcile that passes this many issues for one repo is cut: it is not used. */
const MAX_PAGES = 10
const PER_PAGE = 100
/** Below this many requests left the interval doubles until the reset. */
const LOW_WATER = 50
/** The interval to wait out a rate limit whose reset time GitHub did not give. */
const UNKNOWN_RESET_FACTOR = 2

export interface WatchDeps {
  now(): number
  timers: Timers
  /** The pack's data folder, or null when the host gave none. */
  packData: string | null
  closedDays(): number
  repos(): string[]
  /** The client, or null when the source cannot read GitHub. */
  api(): ApiClient | null
  /** The open issues of a repo and its closed ones since `since`, as `list` reads them. */
  readRepo(api: ApiClient, repo: string, since: string): Promise<Issue[]>
  taskOf(issue: Issue, repo: string): TaskInput
  /** Makes `error` the source's stale cause, and tells it once. `repo` is the one being read, or ''. */
  fail(error: unknown, repo: string): void
  /** A pass went well: a stale mark that was only a rate limit is over. */
  recovered(): void
}

export interface Watcher {
  /** The intervals, in seconds, as the settings gave them. */
  configure(pollSeconds: number, reconcileSeconds: number): void
  /** Forgets everything: a fresh `initialize`. */
  reset(): void
  /** What a successful `list` found: the versions known now. A loop pass that began before it is dropped. */
  seed(tasks: TaskInput[]): void
  /**
   * A task that a write of this source made (GitHub's own answer to it): its version is known now, so the next poll
   * does not tell it as a change. A loop pass that began before it is dropped.
   */
  note(task: TaskInput): void
  /** Starts the loop, after the answer to `watch`. */
  start(notify: Notify): void
  /** Ends the loop and its timer. */
  stop(): void
  /** Resolves when no pass is running. */
  idle(): Promise<void>
}

interface Etag {
  query: string
  etag: string | null
}

/** What a pass found, applied only when the whole pass read well and no `list` came between. */
interface Plan {
  changed: TaskInput[]
  removed: Array<{ key: string; cause: 'deleted' | 'transferred' | 'unknown' }>
  etags: Map<string, Etag>
  reconciled: boolean
}

const GONE = [404, 410]

const oneSecondBefore = (version: string): string | null => {
  const at = Date.parse(version)
  return Number.isNaN(at) ? null : new Date(at - 1000).toISOString().replace(/\.\d{3}Z$/, 'Z')
}

export function createWatcher(deps: WatchDeps): Watcher {
  let pollMs = 30_000
  let reconcileMs = 3_600_000
  const known = new Map<string, TaskInput>()
  const etags = new Map<string, Etag>()
  let notify: Notify | null = null
  let started = false
  let stopped = false
  let paused = false
  let generation = 0
  let timer: unknown = null
  let running: Promise<void> = Promise.resolve()
  let lastReconcile: number | null = null
  // The repo a pass is reading, so that a failure names it.
  let inRepo = ''

  const readLast = (): number | null => {
    if (deps.packData === null) return null
    try {
      const text = readFileSync(join(deps.packData, LAST_RECONCILE_FILE), 'utf8').trim()
      return /^[0-9]+$/.test(text) ? Number(text) : null
    } catch {
      // No file, or none that can be read: the last reconcile is taken as never.
      return null
    }
  }

  const writeLast = (at: number): void => {
    if (deps.packData === null) return
    const file = join(deps.packData, LAST_RECONCILE_FILE)
    try {
      mkdirSync(deps.packData, { recursive: true })
      writeFileSync(`${file}.tmp`, String(at))
      renameSync(`${file}.tmp`, file)
    } catch (error) {
      process.stderr.write(`collide/github: could not write ${LAST_RECONCILE_FILE}: ${String(error)}\n`)
    }
  }

  const reconcileDue = (): boolean => lastReconcile === null || deps.now() - lastReconcile >= reconcileMs

  /** Where a poll of `repo` starts: the newest version known less one second, and never before the window. */
  const sinceOf = (repo: string): string => {
    const start = windowStart(deps.now(), deps.closedDays())
    let newest: string | null = null
    for (const task of known.values()) {
      const named = task.fields?.repo
      if (typeof named !== 'string' || !sameRepo(named, repo)) continue
      if (newest === null || task.version > newest) newest = task.version
    }
    const from = newest === null ? null : oneSecondBefore(newest)
    return from !== null && from > start ? from : start
  }

  /** One poll of every repo. Null when a listing passed the cap: what it read is not used, a reconcile follows. */
  const poll = async (api: ApiClient): Promise<Plan | null> => {
    const plan: Plan = { changed: [], removed: [], etags: new Map(), reconciled: false }
    const found = new Map<string, TaskInput>()
    const start = windowStart(deps.now(), deps.closedDays())
    for (const repo of deps.repos()) {
      inRepo = repo
      const since = encodeURIComponent(sinceOf(repo))
      const query = `state=all&sort=updated&direction=desc&since=${since}&per_page=${PER_PAGE}`
      const prior = etags.get(repo)
      let answer
      try {
        answer = await api.getAll(`/repos/${repo}/issues?${query}`, {
          etag: prior?.query === query ? prior.etag : null,
          maxPages: MAX_PAGES,
        })
      } catch (error) {
        if (error instanceof TooManyPages) return null
        throw error
      }
      plan.etags.set(repo, { query, etag: answer.etag })
      if (answer.notModified) continue
      for (const raw of answer.items) {
        const issue = readIssue(raw)
        const task = deps.taskOf(issue, repo)
        const was = known.get(task.key)
        // An issue that closed before the window and is not known is not a new task, however lately it was touched.
        if (was === undefined && closedBefore(issue, start)) continue
        if (was !== undefined && was.version === task.version) continue
        found.set(task.key, task)
      }
    }
    plan.changed = [...found.values()]
    return plan
  }

  /** The cause of a known task being absent from the listing, from GitHub's answer for that one issue. */
  const causeOf = async (api: ApiClient, task: TaskInput): Promise<'deleted' | 'transferred' | 'unknown'> => {
    const repo = String(task.fields?.repo ?? '')
    inRepo = repo
    try {
      await api.get(`/repos/${repo}/issues/${String(task.fields?.number)}`, { refuseRedirects: true })
      return 'unknown'
    } catch (error) {
      if (error instanceof ApiError && error.status !== null) {
        if (GONE.includes(error.status)) return 'deleted'
        if (error.status === 301) return 'transferred'
      }
      throw error
    }
  }

  /** Reads the whole window of every repo again, and what each known task that is not in it turned into. */
  const reconcile = async (api: ApiClient): Promise<Plan> => {
    const plan: Plan = { changed: [], removed: [], etags: new Map(), reconciled: true }
    const present = new Map<string, TaskInput>()
    const start = windowStart(deps.now(), deps.closedDays())
    for (const repo of deps.repos()) {
      inRepo = repo
      for (const issue of await deps.readRepo(api, repo, start)) {
        const task = deps.taskOf(issue, repo)
        present.set(task.key, task)
      }
    }
    plan.changed = [...present.values()].filter((task) => known.get(task.key)?.version !== task.version)
    for (const [key, task] of known) {
      const repo = task.fields?.repo
      if (present.has(key) || typeof repo !== 'string' || !deps.repos().some((name) => sameRepo(name, repo))) continue
      plan.removed.push({ key, cause: await causeOf(api, task) })
    }
    return plan
  }

  const apply = (plan: Plan): void => {
    const tell = notify
    if (tell === null) return
    for (const task of plan.changed) {
      const before = known.get(task.key) ?? null
      tell('task.changed', {
        key: task.key,
        version: task.version,
        from: before === null ? null : { status: before.state.status, category: before.state.category },
        to: { status: task.state.status, category: task.state.category },
        diff: diffOf(before, task),
        cause: 'remote',
      })
      known.set(task.key, task)
    }
    for (const { key, cause } of plan.removed) {
      tell('task.removed', { key, cause })
      known.delete(key)
    }
    for (const [repo, etag] of plan.etags) etags.set(repo, etag)
    if (plan.reconciled) {
      lastReconcile = deps.now()
      writeLast(lastReconcile)
    }
  }

  const schedule = (ms: number): void => {
    if (timer !== null) deps.timers.clear(timer)
    timer = null
    if (stopped || paused) return
    timer = deps.timers.set(() => {
      timer = null
      running = pass()
    }, ms)
  }

  /** Waits out a rate limit: until the reset, or, with no reset time given, two intervals. */
  const untilReset = (resetAt: number | null | undefined): number =>
    resetAt === null || resetAt === undefined
      ? pollMs * UNKNOWN_RESET_FACTOR
      : Math.max(pollMs, resetAt * 1000 - deps.now())

  /** The wait before the next pass, from what the last answer said of the rate limit. */
  const nextAfter = (api: ApiClient): number => {
    deps.recovered()
    const { remaining, resetAt } = api.rateLimit()
    if (remaining === undefined || resetAt === undefined || resetAt * 1000 <= deps.now()) return pollMs
    if (remaining === 0) {
      deps.fail(new ApiError('rate_limit', "GitHub's rate limit is used up", null, resetAt), '')
      return untilReset(resetAt)
    }
    return remaining < LOW_WATER ? pollMs * 2 : pollMs
  }

  /** One pass: the poll, or the reconcile when it is due or the poll was cut. */
  const pass = async (): Promise<void> => {
    const mine = generation
    inRepo = ''
    try {
      const api = deps.api()
      if (api === null) {
        paused = true
        return
      }
      const plan = reconcileDue() ? await reconcile(api) : ((await poll(api)) ?? (await reconcile(api)))
      if (mine !== generation || stopped) return schedule(pollMs)
      apply(plan)
      schedule(nextAfter(api))
    } catch (error) {
      // A `list` came in the middle: it saw GitHub as it is now, and its answer stands.
      if (mine !== generation || stopped) return schedule(pollMs)
      deps.fail(error, inRepo)
      if (error instanceof ApiError && error.cls === 'rate_limit') schedule(untilReset(error.resetAt))
      else paused = true
    }
  }

  return {
    configure(pollSeconds, reconcileSeconds) {
      pollMs = pollSeconds * 1000
      reconcileMs = reconcileSeconds * 1000
    },
    reset() {
      if (timer !== null) deps.timers.clear(timer)
      timer = null
      known.clear()
      etags.clear()
      generation += 1
      started = false
      stopped = false
      paused = false
      notify = null
    },
    seed(tasks) {
      known.clear()
      for (const task of tasks) known.set(task.key, task)
      generation += 1
      // The daemon's list is the retry of a paused loop.
      if (started && paused) {
        paused = false
        schedule(pollMs)
      }
    },
    note(task) {
      known.set(task.key, task)
      generation += 1
    },
    start(send) {
      notify = send
      started = true
      stopped = false
      if (deps.repos().length === 0 || deps.api() === null) {
        paused = true
        return
      }
      paused = false
      lastReconcile = readLast()
      schedule(reconcileDue() ? 0 : pollMs)
    },
    stop() {
      stopped = true
      if (timer !== null) deps.timers.clear(timer)
      timer = null
    },
    idle: () => running,
  }
}
