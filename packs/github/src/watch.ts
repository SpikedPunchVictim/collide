// The watch of the GitHub pack: a poll of each repo every `pollSeconds`, a full reconcile every `reconcileSeconds`, a
// full read of each named project every `projectsPollSeconds`, and the pacing and pausing that GitHub's limits and
// failures ask for. It holds the tasks core was told, as the last `list` or notice left them, and tells core only what
// differs from that.
//
// What it holds to make them is two things: the plain task of each issue the repos gave (`plain`) and the items the
// projects gave (`items`). The tasks core is told are `deps.overlay(plain, items)`: an issue a project holds has the
// project's option and the joined version, wherever the change came from (a repo poll, a reconcile or a project pass).
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Notify, TaskInput } from '@collide/pack-sdk'
import { ApiError, TooManyPages } from './api.ts'
import type { ApiClient } from './api.ts'
import { diffOf } from './changes.ts'
import { closedBefore, readIssue, sameRepo, windowStart } from './issues.ts'
import type { Issue } from './issues.ts'
import type { Made, ProjectItem } from './project-items.ts'
import type { ProjectFound } from './projects.ts'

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
  /** The projects the board names, as found. */
  projects(): ProjectFound[]
  /** Every item of one project. */
  readProject(api: ApiClient, project: ProjectFound): Promise<ProjectItem[]>
  /** The tasks core is told: the plain tasks of the repos, with the option and version of each item that holds one. */
  overlay(plain: TaskInput[], items: ProjectItem[]): TaskInput[]
  /**
   * Makes `error` the source's stale cause, and tells it once. `repo` is the one being read, or ''; `project` the one,
   * or null.
   */
  fail(error: unknown, repo: string, project: ProjectFound | null): void
  /** A pass went well: a stale mark that was only a rate limit is over. */
  recovered(): void
  /** The items a project pass read, once applied: the source sees whether its statuses are still the declared. */
  projectsRead?(items: ProjectItem[]): void
}

export interface Watcher {
  /** The intervals, in seconds, as the settings gave them. */
  configure(pollSeconds: number, reconcileSeconds: number, projectsPollSeconds: number): void
  /** Forgets everything: a fresh `initialize`. */
  reset(): void
  /**
   * What a successful `list` found: the plain task of each issue of the repos, and the items of the projects. A loop
   * pass that began before it is dropped.
   */
  seed(plain: TaskInput[], items: ProjectItem[]): void
  /**
   * A task that a write of this source made (GitHub's own answer to it): its version is known now, so the next pass
   * does not tell it as a change. A loop pass that began before it is dropped. The task is what core holds: for an
   * issue a project holds, the one with the option and the joined version. `made` is what the task was made of: the
   * plain task of the issue, and the item as the write left it. They replace what the loop holds of the same issue and
   * item, so that the next pass does not make the old task of them and tell it back.
   */
  note(task: TaskInput, made?: Made): void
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

type Cause = 'deleted' | 'transferred' | 'unknown'

/** What a pass found, applied only when the whole pass read well and no `list` came between. */
interface Plan {
  /** Plain tasks that are new or differ from `plain`. */
  changed: TaskInput[]
  /** Plain tasks that are gone from their repo, and why. */
  removed: Array<{ key: string; cause: Cause }>
  /** The items of every project, when the pass read them. */
  items: ProjectItem[] | null
  etags: Map<string, Etag>
  reconciled: boolean
}

type Loop = 'repo' | 'projects'

const GONE = [404, 410]

const oneSecondBefore = (version: string): string | null => {
  const at = Date.parse(version)
  return Number.isNaN(at) ? null : new Date(at - 1000).toISOString().replace(/\.\d{3}Z$/, 'Z')
}

export function createWatcher(deps: WatchDeps): Watcher {
  let pollMs = 30_000
  let reconcileMs = 3_600_000
  let projectsMs = 30_000
  // What core was told, by key.
  let known = new Map<string, TaskInput>()
  // What it is made of.
  const plain = new Map<string, TaskInput>()
  let items: ProjectItem[] = []
  const etags = new Map<string, Etag>()
  let notify: Notify | null = null
  let started = false
  let stopped = false
  let paused = false
  let generation = 0
  // One timer for each loop. The passes of both go one after the other, so that none works from what another changed.
  const handles: Record<Loop, unknown> = { repo: null, projects: null }
  let running: Promise<void> = Promise.resolve()
  let lastReconcile: number | null = null
  // The repo or project a pass is reading, so that a failure names it.
  let inRepo = ''
  let inProject: ProjectFound | null = null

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

  /** Where a poll of `repo` starts: the newest version read less one second, and never before the window. */
  const sinceOf = (repo: string): string => {
    const start = windowStart(deps.now(), deps.closedDays())
    let newest: string | null = null
    for (const task of plain.values()) {
      const named = task.fields?.repo
      if (typeof named !== 'string' || !sameRepo(named, repo)) continue
      if (newest === null || task.version > newest) newest = task.version
    }
    const from = newest === null ? null : oneSecondBefore(newest)
    return from !== null && from > start ? from : start
  }

  /** One poll of every repo. Null when a listing passed the cap: what it read is not used, a reconcile follows. */
  const poll = async (api: ApiClient): Promise<Plan | null> => {
    const plan: Plan = { changed: [], removed: [], items: null, etags: new Map(), reconciled: false }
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
        const was = plain.get(task.key)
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
  const causeOf = async (api: ApiClient, task: TaskInput): Promise<Cause> => {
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
    const plan: Plan = { changed: [], removed: [], items: null, etags: new Map(), reconciled: true }
    const present = new Map<string, TaskInput>()
    const start = windowStart(deps.now(), deps.closedDays())
    for (const repo of deps.repos()) {
      inRepo = repo
      for (const issue of await deps.readRepo(api, repo, start)) {
        const task = deps.taskOf(issue, repo)
        present.set(task.key, task)
      }
    }
    plan.changed = [...present.values()].filter((task) => plain.get(task.key)?.version !== task.version)
    for (const [key, task] of plain) {
      const repo = task.fields?.repo
      if (present.has(key) || typeof repo !== 'string' || !deps.repos().some((name) => sameRepo(name, repo))) continue
      plan.removed.push({ key, cause: await causeOf(api, task) })
    }
    return plan
  }

  const apply = (plan: Plan): void => {
    const tell = notify
    if (tell === null) return
    const causes = new Map<string, Cause>()
    for (const task of plan.changed) plain.set(task.key, task)
    for (const { key, cause } of plan.removed) {
      plain.delete(key)
      causes.set(key, cause)
    }
    if (plan.items !== null) items = plan.items
    const next = new Map(deps.overlay([...plain.values()], items).map((task) => [task.key, task]))
    // The tasks of the pass first, in the order it read them, then the rest.
    const order = new Set([...plan.changed.map((task) => task.key), ...next.keys()])
    for (const key of order) {
      const task = next.get(key)
      const before = known.get(key) ?? null
      if (task === undefined || before?.version === task.version) continue
      tell('task.changed', {
        key,
        version: task.version,
        from: before === null ? null : { status: before.state.status, category: before.state.category },
        to: { status: task.state.status, category: task.state.category },
        diff: diffOf(before, task),
        cause: 'remote',
      })
    }
    // What is no longer there: an issue gone from its repo, or an item gone from its project.
    for (const key of known.keys()) {
      if (!next.has(key)) tell('task.removed', { key, cause: causes.get(key) ?? 'deleted' })
    }
    known = next
    for (const [repo, etag] of plan.etags) etags.set(repo, etag)
    if (plan.reconciled) {
      lastReconcile = deps.now()
      writeLast(lastReconcile)
    }
  }

  const schedule = (loop: Loop, ms: number): void => {
    const handle = handles[loop]
    if (handle !== null) deps.timers.clear(handle)
    handles[loop] = null
    if (stopped || paused) return
    handles[loop] = deps.timers.set(() => {
      handles[loop] = null
      running = running.then(loop === 'repo' ? pass : projectPass)
    }, ms)
  }

  const clearTimers = (): void => {
    for (const loop of ['repo', 'projects'] as const) {
      const handle = handles[loop]
      if (handle !== null) deps.timers.clear(handle)
      handles[loop] = null
    }
  }

  /** Waits out a rate limit: until the reset, or, with no reset time given, two intervals. */
  const untilReset = (resetAt: number | null | undefined, every: number): number =>
    resetAt === null || resetAt === undefined
      ? every * UNKNOWN_RESET_FACTOR
      : Math.max(every, resetAt * 1000 - deps.now())

  /** The wait before the next pass of a loop that runs every `every` ms, from what the last answer said of the
   * limit. */
  const nextAfter = (api: ApiClient, every: number): number => {
    deps.recovered()
    const { remaining, resetAt } = api.rateLimit()
    if (remaining === undefined || resetAt === undefined || resetAt * 1000 <= deps.now()) return every
    if (remaining === 0) {
      deps.fail(new ApiError('rate_limit', "GitHub's rate limit is used up", null, resetAt), '', null)
      return untilReset(resetAt, every)
    }
    return remaining < LOW_WATER ? every * 2 : every
  }

  /** What a pass that failed does: a rate limit waits for the reset, any other failure pauses the watch. */
  const failedPass = (loop: Loop, error: unknown, every: number): void => {
    deps.fail(error, inRepo, inProject)
    if (error instanceof ApiError && error.cls === 'rate_limit') schedule(loop, untilReset(error.resetAt, every))
    else paused = true
  }

  /** One pass of the repos: the poll, or the reconcile when it is due or the poll was cut. */
  const pass = async (): Promise<void> => {
    const mine = generation
    inRepo = ''
    inProject = null
    try {
      const api = deps.api()
      if (api === null) {
        paused = true
        return
      }
      const plan = reconcileDue() ? await reconcile(api) : ((await poll(api)) ?? (await reconcile(api)))
      if (mine !== generation || stopped) return schedule('repo', pollMs)
      apply(plan)
      schedule('repo', nextAfter(api, pollMs))
    } catch (error) {
      // A `list` came in the middle: it saw GitHub as it is now, and its answer stands.
      if (mine !== generation || stopped) return schedule('repo', pollMs)
      failedPass('repo', error, pollMs)
    }
  }

  /** One pass of the projects: every item of each, read in full (GraphQL has no `since` and no ETag). */
  const projectPass = async (): Promise<void> => {
    const mine = generation
    inRepo = ''
    inProject = null
    try {
      const api = deps.api()
      if (api === null) {
        paused = true
        return
      }
      const read: ProjectItem[] = []
      for (const project of deps.projects()) {
        inProject = project
        read.push(...(await deps.readProject(api, project)))
      }
      if (mine !== generation || stopped) return schedule('projects', projectsMs)
      apply({ changed: [], removed: [], items: read, etags: new Map(), reconciled: false })
      deps.projectsRead?.(read)
      schedule('projects', nextAfter(api, projectsMs))
    } catch (error) {
      if (mine !== generation || stopped) return schedule('projects', projectsMs)
      failedPass('projects', error, projectsMs)
    }
  }

  /** Arms the loops that have something to read: the repo timer when repos are named, the project one for projects. */
  const arm = (repoMs: number): void => {
    if (deps.repos().length > 0) schedule('repo', repoMs)
    if (deps.projects().length > 0) schedule('projects', projectsMs)
  }

  return {
    configure(pollSeconds, reconcileSeconds, projectsPollSeconds) {
      pollMs = pollSeconds * 1000
      reconcileMs = reconcileSeconds * 1000
      projectsMs = projectsPollSeconds * 1000
    },
    reset() {
      clearTimers()
      known = new Map()
      plain.clear()
      items = []
      etags.clear()
      generation += 1
      started = false
      stopped = false
      paused = false
      notify = null
    },
    seed(tasks, read) {
      plain.clear()
      for (const task of tasks) plain.set(task.key, task)
      items = read
      known = new Map(deps.overlay(tasks, read).map((task) => [task.key, task]))
      generation += 1
      // The daemon's list is the retry of a paused loop.
      if (started && paused) {
        paused = false
        arm(pollMs)
      }
    },
    note(task, made) {
      known.set(task.key, task)
      // An issue the loop has not read (one this source just made) is held as it was told, so that it stays.
      if (made === undefined) {
        if (task.kind !== 'draft' && !plain.has(task.key)) plain.set(task.key, task)
      } else if (made.plain !== undefined) {
        plain.set(task.key, made.plain)
      }
      if (made?.item !== undefined) {
        const written = made.item
        const at = items.findIndex((item) => item.id === written.id)
        items = at === -1 ? [...items, written] : items.map((item, index) => (index === at ? written : item))
      }
      generation += 1
    },
    start(send) {
      notify = send
      started = true
      stopped = false
      if ((deps.repos().length === 0 && deps.projects().length === 0) || deps.api() === null) {
        paused = true
        return
      }
      paused = false
      lastReconcile = readLast()
      arm(reconcileDue() ? 0 : pollMs)
    },
    stop() {
      stopped = true
      clearTimers()
    },
    idle: () => running,
  }
}
