// A scripted daemon for the thin-loop page's tests (ts-0081-wm): a `FakeOwner` whose handlers read and change one plain
// `World`, so a test says what the daemon holds, pushes the event that tells the page, and reads what the page does.
// There is no daemon, no socket and no timer here.
import type { Call } from '../../src/runs/breakdown.ts'
import type { OutputEntry } from '../../src/components/types.ts'
import type {
  BoardListResultOutput,
  DaemonAgentVersionsResultOutput,
  GuardModeOutput,
  QueueAnswerParamsInput,
  QueueAnswerResultOutput,
  QueueListResultOutput,
  RunDiffResultOutput,
  RunGetResultOutput,
  RunGuardResultOutput,
  RunRecordResultOutput,
  RunRevokeHostResultOutput,
  TaskApplyParamsInput,
  TaskApplyResultOutput,
  TaskGetParamsInput,
  TaskGetResultOutput,
  TaskListResultOutput,
  TaskOutput,
  UserFlagOutput,
} from '../../src/owner/generated.ts'
import { FakeOwner, OwnerError } from '../../src/owner/index.ts'

const NOT_FOUND = -32010
const CONFLICT = -32011

export type Board = BoardListResultOutput['boards'][number]
export type Agent = DaemonAgentVersionsResultOutput['agents'][number]
export type Item = QueueListResultOutput['items'][number]
export type Run = RunGetResultOutput['summary']
export type Diff = RunDiffResultOutput
export type RunRecord = RunRecordResultOutput
export type Guard = RunGuardResultOutput
export type HeldHost = NonNullable<RunRecord['held_hosts']>[number]

/** A run's record as `run.record` gives it: no calls yet, and no cap unless the test gives one. */
export function runRecord(id: string, over: Partial<RunRecord> = {}): RunRecord {
  return {
    run: id,
    state: { state: 'running' },
    presence: 'present',
    tool_calls: 0,
    decisions: [],
    calls: [],
    warnings: [],
    ...over,
  }
}

/** A turn of a record: its cost in dollars, or none when the agent did not report one. */
export function turn(cost: number | null): RunRecord['calls'][number] {
  return cost === null
    ? { scope: 'turn', quality: 'unreported' }
    : { scope: 'turn', quality: 'exact', cost: { amount: cost, currency: 'USD' } }
}

export function board(id: string, root: string, line = 'main', lastOpenedMs?: number): Board {
  const lines = [{ ref_name: line, root, trust: { state: 'trusted' as const, hash: 'h' } }]
  return lastOpenedMs === undefined ? { id, root, lines } : { id, root, lines, last_opened_ms: lastOpenedMs }
}

/** A board whose folder is gone: the daemon lists it `missing`, with no line. */
export function missingBoard(id: string, root: string, lastOpenedMs?: number): Board {
  const gone: Board = { id, root, lines: [], missing: true }
  return lastOpenedMs === undefined ? gone : { ...gone, last_opened_ms: lastOpenedMs }
}

export function claude(over: Partial<Agent> = {}): Agent {
  return {
    agent: 'claude',
    in_use: '2.1.325',
    in_tested_range: true,
    tested: { from: '2.1.300', through: '2.1.330' },
    published: { latest: '2.1.330', stable: '2.1.311', fetched_ms: 1_000 },
    ...over,
  }
}

export function run(id: string, task: string, over: Partial<Run> = {}): Run {
  return {
    id,
    tasks: [{ key: task, status: 'active' }],
    line: 'main',
    workflow: 'collide/quick',
    state: { state: 'running' },
    started_ms: 1_000,
    workspace: `/tmp/work/${id}`,
    warnings: [],
    phases: [
      {
        name: 'agent',
        kind: 'agent',
        round: 1,
        instances: [{ id: `${id}-i`, session_id: `session-${id}`, state: { state: 'running' } }],
        gate_results: {},
      },
    ],
    ...over,
  }
}

/** A run started by `collide run` on a file: no task, no workflow and no line, as the daemon records it. */
export function fileRun(id: string, over: Partial<Run> = {}): Run {
  return run(id, 'unused', { tasks: [], workflow: '', line: '', ...over })
}

export function reviewItem(
  id: string,
  runId: string,
  task: string,
  answers: Item['answers'] = ['accept', 'reprompt', 'discard'],
): Item {
  return {
    id,
    kind: 'review',
    run: runId,
    phase: null,
    task,
    since_ms: 2_000,
    title: 'Ready to review',
    untrusted_input: false,
    show: [],
    answers,
  }
}

/**
 * A source that could not be checked, as the daemon lists it (ts-0171-ds): no run, no task, the title for the cause,
 * and the pack's reason in `detail`.
 */
export function sourceCheckItem(
  board: string,
  source: string,
  over: { title?: string; detail?: string; since_ms?: number } = {},
): Item {
  return {
    id: `source-check:${board}:${source}`,
    kind: 'source_check',
    run: null,
    phase: null,
    task: null,
    since_ms: over.since_ms ?? 2_000,
    title: over.title ?? `Sign in again to check ${source}`,
    untrusted_input: false,
    show: [],
    answers: ['retry', 'dismiss'],
    source,
    detail: over.detail ?? 'run `gh auth login`',
  }
}

/**
 * A Projects status the board does not map, as the daemon lists it (ts-0299-uk): no run, no task, the source and the
 * status named, and the fix in `detail`. A person can only dismiss it.
 */
export function statusCheckItem(
  board: string,
  source: string,
  status: string,
  over: { title?: string; detail?: string; since_ms?: number } = {},
): Item {
  return {
    id: `status-check:${board}:${source}:${status}`,
    kind: 'status_check',
    run: null,
    phase: null,
    task: null,
    since_ms: over.since_ms ?? 2_000,
    title: over.title ?? `${status} is not mapped in ${source}`,
    untrusted_input: false,
    show: [],
    answers: ['dismiss'],
    source,
    status,
    detail: over.detail ?? `Map \`${status}\` in \`status_mapping.github\` of \`board.yaml\`.`,
  }
}

/** A person-only write the CLI asked for (ts-0128-bb): no run, and the title is Collide's own words. */
export function confirmationItem(id: string, task: string, title = 'Confirm: accept proposal plan:pr-0003-km'): Item {
  return {
    id,
    kind: 'confirmation',
    run: null,
    phase: null,
    task,
    since_ms: 2_000,
    title,
    untrusted_input: false,
    show: [],
    answers: ['accept', 'dismiss'],
  }
}

export function permissionItem(id: string, runId: string, task: string, input?: unknown): Item {
  return {
    id,
    kind: 'permission',
    run: runId,
    phase: 'agent',
    task,
    since_ms: 2_000,
    title: 'The agent asks to use a tool',
    untrusted_input: false,
    show: [],
    answers: ['permission'],
    permission: {
      id: `${id}-request`,
      kind: 'execute',
      tool: 'Bash',
      tool_call_id: 'call-1',
      reason: 'To run the tests',
      options: [
        { id: 'o1', kind: 'allow_once', name: 'Allow once' },
        { id: 'o2', kind: 'allow_always', name: 'Always allow' },
        { id: 'o3', kind: 'reject_once', name: 'Reject' },
      ],
      ...(input === undefined ? {} : { input }),
    },
  }
}

/**
 * A host the run wants (ts-0254-dc), as the daemon queues it: the host item of a sandbox request, whose reason is the
 * host and whose type is `host`.
 */
export function hostItem(
  id: string,
  runId: string,
  task: string,
  host: string,
  over: { git?: boolean; role?: string; phase?: string } = {},
): Item {
  return {
    id,
    kind: 'network_host',
    run: runId,
    phase: over.phase ?? 'build',
    task,
    since_ms: 2_000,
    title: `The run wants to reach ${host}`,
    untrusted_input: false,
    show: [],
    answers: ['host'],
    host: { host, role: over.role ?? 'collide/builder', git: over.git ?? false },
    permission: {
      id: `${id}-request`,
      kind: 'other',
      tool: 'SandboxNetworkAccess',
      tool_call_id: `call-${id}`,
      reason: host,
      reason_type: 'host',
      options: [],
      input: { host },
    },
  }
}

export function diff(
  files: Diff['files'] = [{ path: 'src/a.ts', status: 'modified', additions: 3, deletions: 1 }],
): Diff {
  return { base: 'base0', head: 'head1', files, collapsed: [], more: 0 }
}

interface StoredTask {
  key: string
  prompt: string
  /** Newest first, as `task.get` lists them. */
  runs: string[]
}

export class World {
  readonly owner = new FakeOwner()
  boards: Board[] = []
  /** The folders `board.open` knows, by the path a person types. */
  folders = new Map<string, Board | { checks: { message: string }[] }>()
  versions: DaemonAgentVersionsResultOutput | 'fails' = { agents: [claude()] }
  tasks = new Map<string, Map<string, StoredTask>>()
  runs = new Map<string, Run>()
  items: Item[] = []
  /**
   * What this world's `task.list` holds, for the Queue's card of a source that could not be checked: the sources it
   * declares, and the keys of the tasks on the board. (A Tasks world lists its own tasks.)
   */
  listedSources: TaskListResultOutput['sources'] = []
  listedKeys: string[] = []
  /** The status of a listed key, when it is not `ready` (the Queue's card of a status the board does not map). */
  listedStatus = new Map<string, string>()
  /** Set to make this world's `task.list` fail with these words. */
  refuseList: string | null = null
  diffs = new Map<string, Diff>()
  patches = new Map<string, string>()
  /** What `run.record` says of a run. A run with no entry has no record, as a daemon that lost it. */
  records = new Map<string, RunRecord>()
  /** Each run's output, one log for all its phases, served by `run.output` in pages of 200. */
  readonly outputs = new Map<string, OutputEntry[]>()
  /** Each run's tool calls, cut by `run.calls` as the daemon cuts them. */
  readonly calls = new Map<string, Call[]>()
  /** What `queue.answer` says. A test may change it. */
  answerResult: (params: QueueAnswerParamsInput) => QueueAnswerResultOutput = () => ({ outcome: 'done' })
  /** What changes in the world when an answer is taken. */
  onAnswer: (params: QueueAnswerParamsInput) => void = () => {}
  /** What `board.locate` refuses a path with, by the path. */
  locateRefusals = new Map<string, string>()
  /** What `board.locate` adds to its answer for a path. */
  locateNotes = new Map<string, string>()
  /** Set to make `task.apply` or `run.start` refuse. */
  refuseCreate: string | null = null
  refuseStart: string | null = null
  /** What `run.guard` says of a board, by its id. A board with no entry is contained, from the default (ts-0246-ft). */
  guards = new Map<string, Guard>()
  /** Set to make `run.guard` fail, with these words. */
  guardFails: string | null = null
  /** The flags `run.guard` gives for a board, by its id and the mode it is asked about (ts-0262-jp). */
  guardFlags = new Map<string, Partial<Record<GuardModeOutput, UserFlagOutput[]>>>()
  /** Called with the mode each `run.guard` asks about: a promise it returns holds that answer until it resolves. */
  guardGate: ((askedMode: GuardModeOutput | null) => Promise<void> | undefined) | null = null
  /** The hosts a person allowed for a run, by run, as the daemon's held table: `run.record` gives them (ts-0254-dc). */
  heldHosts = new Map<string, HeldHost[]>()
  /** The time the next allow is given at: each one later than the last. */
  private heldAt = 3_000_000
  /** Set to make `board.pick` refuse, with these words. */
  refusePick: string | null = null
  /** What `board.remove` refuses a board with, by the board's id (ts-0222-gx). */
  removeRefusals = new Map<string, string>()
  /** While set, `board.list` does not answer until it resolves: the first read of the boards is still on its way. */
  listGate: Promise<void> | null = null
  /** The time of the last `board.open` or `board.pick`: each gives its board a later one, as the daemon does. */
  private openedAt = 10_000
  private nextTask = 1
  private nextRun = 1
  private nextHost = 0

  constructor() {
    const owner = this.owner
    owner.handle('board.list', async () => {
      await this.listGate
      return { boards: this.boards }
    })
    owner.handle('board.pick', ({ board: id }) => {
      if (this.refusePick !== null) throw new OwnerError(CONFLICT, this.refusePick)
      if (!this.boards.some((b) => b.id === id)) throw new OwnerError(NOT_FOUND, `the daemon has no board "${id}"`)
      this.mark(id)
      return {}
    })
    owner.handle('board.remove', ({ board: id }) => {
      const refusal = this.removeRefusals.get(id)
      if (refusal !== undefined) throw new OwnerError(CONFLICT, refusal)
      if (!this.boards.some((b) => b.id === id)) throw new OwnerError(NOT_FOUND, `the daemon has no board "${id}"`)
      this.removedElsewhere(id)
      return {}
    })
    owner.handle('board.open', ({ root }) => {
      const known = this.folders.get(root)
      if (known === undefined) return { checks: [failed('This folder is not a git repository.')] }
      if ('id' in known) {
        // As the daemon: opening marks nothing, and a board it did not list has no time until it is picked.
        if (!this.boards.some((b) => b.id === known.id)) this.boards.push(known)
        return { board: known, checks: [{ id: 'git_repo', ok: true, required: true, message: 'ok' }] }
      }
      return { checks: known.checks.map((c) => failed(c.message)) }
    })
    owner.handle('board.checks', ({ root }) => {
      const known = this.folders.get(root)
      if (known !== undefined && 'id' in known) {
        return { checks: [{ id: 'git_repo', ok: true, required: true, message: 'This folder is a git repository.' }] }
      }
      return { checks: [failed('This folder is not a git repository.')] }
    })
    owner.handle('board.locate', ({ board: id, path }) => {
      const found = this.boards.find((b) => b.id === id)
      if (found === undefined) throw new OwnerError(NOT_FOUND, `the daemon has no board "${id}"`)
      const refusal = this.locateRefusals.get(path)
      if (refusal !== undefined) throw new OwnerError(CONFLICT, refusal)
      const moved = board(found.id, path)
      this.boards = this.boards.map((b) => (b.id === id ? moved : b))
      const note = this.locateNotes.get(path)
      return note === undefined ? { board: moved } : { board: moved, note }
    })
    owner.handle('daemon.agent_versions', () => {
      if (this.versions === 'fails') throw new Error('the daemon could not read the versions')
      return this.versions
    })
    // A world that lists plan items (the Tasks page's) answers for them; this one's board holds none.
    owner.handle('task.list', () => {
      if (this.refuseList !== null) throw new OwnerError(-32603, this.refuseList)
      return {
        ...emptyListing(),
        sources: this.listedSources,
        sources_started: this.listedSources.length,
        tasks: this.listedKeys.map((key) => {
          const listed = taskOf(key, key)
          const status = this.listedStatus.get(key)
          return status === undefined ? listed : { ...listed, state: { ...listed.state, status } }
        }),
      }
    })
    // A method of the world, as `task.get` is: a world that holds plan items answers `move` too.
    owner.handle('task.apply', (params) => this.applyTask(params))
    // A method of the world, so a world that holds more (the Tasks page's) answers for what it holds and leaves the
    // rest.
    owner.handle('task.get', (params) => this.getTask(params))
    owner.handle('run.start', ({ board: boardId, tasks }) => {
      if (this.refuseStart !== null) return { outcome: 'refused', problems: [{ message: this.refuseStart }] }
      const key = tasks[0]!
      const id = `r-${this.nextRun++}`
      this.addRun(boardId, run(id, key))
      return { outcome: 'started', run: id }
    })
    owner.handle('run.list', ({ task, board: boardId }) => {
      let runs = [...this.runs.values()].sort((a, b) => b.started_ms - a.started_ms)
      if (task !== undefined && task !== null) runs = runs.filter((r) => r.tasks.some((t) => t.key === task))
      if (boardId !== undefined && boardId !== null) {
        const ids = new Set([...this.tasksOf(boardId).values()].flatMap((t) => t.runs))
        runs = runs.filter((r) => ids.has(r.id))
      }
      return { runs }
    })
    owner.handle('run.get', ({ run: id }) => {
      const summary = this.runs.get(id)
      if (summary === undefined) throw new Error(`no run ${id}`)
      return {
        summary,
        snapshot_commit: 'abc',
        launch: {},
        implementations: {},
        rounds: {},
        fingerprint: {},
        annotations: [],
      }
    })
    owner.handle('run.output', ({ run: id, from, before }) => {
      const all = this.outputs.get(id) ?? []
      const end = Math.min(before ?? all.length, all.length)
      const entries = before == null ? all.slice(from ?? 0, (from ?? 0) + 200) : all.slice(Math.max(0, end - 200), end)
      return { entries }
    })
    owner.handle('run.calls', ({ run: id, phase, tool, min_duration_ms: min, from_ms: from, to_ms: to }) => {
      const calls = (this.calls.get(id) ?? []).filter(
        (call) =>
          (phase == null || call.phase === phase) &&
          (tool == null || call.tool === tool) &&
          (min == null || (call.duration_ms ?? -1) >= min) &&
          (to == null || call.started_ms <= to) &&
          (from == null || (call.ended_ms ?? call.started_ms) >= from),
      )
      // chisle: whole calls and no union of overlaps; the daemon's own tests cover the cut to the window.
      const sum = calls.reduce((total, call) => total + (call.counted_ms ?? 0), 0)
      return { calls, summed_ms: sum, wall_ms: sum, untimed: 0, phases: [] }
    })
    owner.handle('run.guard', async ({ board: id, guard_mode: asked }) => {
      await this.guardGate?.(asked ?? null)
      if (this.guardFails !== null) throw new OwnerError(CONFLICT, this.guardFails)
      const held = this.guards.get(id) ?? { guard_mode: 'contained', source: 'default', presence: 'present' }
      // A mode the call names is the launch's own, unless the author is not trusted: nothing overrides that.
      const answer: Guard =
        asked == null || held.source === 'untrusted_author' ? held : { ...held, guard_mode: asked, source: 'launch' }
      const flags = this.guardFlags.get(id)?.[answer.guard_mode] ?? []
      return flags.length === 0 ? answer : { ...answer, flags }
    })
    // Two days of one run, so the Usage tab has a chart to read and a period before it.
    owner.handle('run.usage', () => {
      const step = (run: string, daysAgo: number, model: string, cost: number, speed: number) => ({
        run,
        workflow: 'collide/quick',
        phase: 'build',
        model,
        cost_usd: cost,
        speed_tokens: speed,
        model_ms: 1000,
        agent_ms: 1000,
        accepted: daysAgo === 0,
        first_time: daysAgo === 0,
        phase_first_time: true,
        at_ms: Date.now() - daysAgo * 24 * 3_600_000,
      })
      return { steps: [step('u1', 1, 'claude-sonnet', 2, 90), step('u2', 0, 'claude-opus', 3, 40)], limits: [] }
    })
    const phaseModels: Record<string, string> = {}
    owner.handle('workflow.get_phase_models', () => ({ models: { ...phaseModels } }))
    owner.handle('workflow.set_phase_model', ({ phase, model }) => {
      phaseModels[phase] = model
      return { models: { ...phaseModels } }
    })
    owner.handle('run.record', ({ run: id }) => {
      const found = this.records.get(id)
      if (found === undefined) throw new OwnerError(NOT_FOUND, `no record of run ${id}`)
      // A run that ended holds nothing: its allows ended with it, as the daemon says.
      const live = !['ended', 'failed', 'stopped'].includes(this.runs.get(id)?.state.state ?? 'running')
      const held = live ? (this.heldHosts.get(id) ?? []) : []
      return held.length === 0 ? found : { ...found, held_hosts: held }
    })
    owner.handle('run.revoke_host', ({ run: id, host }) => this.revokeHost(id, host))
    owner.handle('run.rewind', ({ run: id, commit }) => {
      const found = this.records.get(id)
      if (found === undefined || this.runs.get(id)?.state.state !== 'paused') {
        return { outcome: 'refused', message: 'a run can be rewound only while it is paused' }
      }
      const safety_ref = `refs/collide/rewind/${id}/1`
      const rewound = { commit, safety_ref, restore: `git -C '/tmp/work/${id}' reset --hard ${safety_ref}` }
      this.records.set(id, { ...found, rewound })
      return { outcome: 'rewound', rewound }
    })
    owner.handle('run.diff', ({ run: id, path }) => {
      const found = this.diffs.get(id)
      if (found === undefined) throw new Error(`no diff for ${id}`)
      if (path === undefined || path === null) return found
      const text = this.patches.get(path) ?? ''
      return { ...found, patch: { path, text, bytes: text.length, truncated: false } }
    })
    owner.handle('queue.list', () => ({ items: this.items }))
    owner.handle('board.promote_ruling', ({ rule, source }) => ({ bullet: `- ${rule} _(from ${source})_`, added: true }))
    owner.handle('board.stack_presets', () => ({ presets: [] }))
    owner.handle('queue.answer', (params) => {
      const result = params.answer.type === 'host' ? this.answerHost(params) : this.answerResult(params)
      if (result.outcome !== 'refused') this.onAnswer(params)
      return result
    })
  }

  /**
   * The agent's sandbox asks for `host`, as the daemon sees it: a host the run holds for the role gets no card (the
   * daemon answers it), and any other is a host item in the Queue, which the page is told of.
   */
  hostAsk(runId: string, host: string, over: { git?: boolean; role?: string; phase?: string } = {}): void {
    const role = over.role ?? 'collide/builder'
    if (this.heldHosts.get(runId)?.some((h) => h.host === host && h.role === role)) return
    const task = this.runs.get(runId)!.tasks[0]?.key ?? 'unused'
    const git = over.git ?? servesGit(host)
    this.items = [...this.items, hostItem(`q-host-${++this.nextHost}`, runId, task, host, { ...over, role, git })]
    this.owner.push({
      method: 'queue.changed',
      params: { count: this.items.length, added: [this.items[this.items.length - 1]!.id], removed: [] },
    })
  }

  /**
   * What `queue.answer` does for a host answer, as the daemon does: Allow for this run holds the host and answers the
   * other open cards for it, but is refused for a git host; the other two hold nothing. The item leaves the Queue.
   */
  private answerHost({ item, answer }: QueueAnswerParamsInput): QueueAnswerResultOutput {
    const found = this.items.find((i) => i.id === item)
    const ask = found?.host
    if (found === undefined || ask == null || answer.type !== 'host') {
      return { outcome: 'refused', message: `the Queue has no host item ${item}` }
    }
    if (answer.reply.type === 'allow_run') {
      if (ask.git) {
        return {
          outcome: 'refused',
          message:
            `${ask.host} serves git, so it can be allowed for this phase only. ` +
            'Allow it for this phase, or deny it.',
        }
      }
      const run = found.run!
      const held = { host: ask.host, role: ask.role, since_ms: ++this.heldAt }
      this.heldHosts.set(run, [...(this.heldHosts.get(run) ?? []), held])
      this.items = this.items.filter(
        (i) => !(i.run === run && i.host?.host === ask.host && i.host.role === ask.role),
      )
    } else {
      this.items = this.items.filter((i) => i.id !== item)
    }
    this.onAnswer({ item, answer })
    return { outcome: 'done' }
  }

  /** What `run.revoke_host` does: the host leaves the table, or the run is refused as the daemon refuses it. */
  private revokeHost(runId: string, host: string): RunRevokeHostResultOutput {
    const live = !['ended', 'failed', 'stopped'].includes(this.runs.get(runId)?.state.state ?? 'running')
    if (!live) return { outcome: 'refused', message: `Run ${runId} has ended, and its allowed hosts ended with it.` }
    const held = this.heldHosts.get(runId) ?? []
    if (!held.some((h) => h.host === host)) {
      return { outcome: 'refused', message: `Run ${runId} holds no allow for ${host}.` }
    }
    this.heldHosts.set(runId, held.filter((h) => h.host !== host))
    return { outcome: 'revoked' }
  }

  /**
   * The board leaves the list and every window is told, as the daemon does for a removal (ts-0222-gx). Its folder stays
   * known, so opening it again lists the board once more.
   */
  removedElsewhere(id: string): void {
    const gone = this.boards.find((b) => b.id === id)
    if (gone === undefined) throw new Error(`no board ${id} to remove`)
    this.boards = this.boards.filter((b) => b.id !== id)
    this.folders.set(gone.root, gone)
    this.owner.push({ method: 'board.changed', params: { removed: [id] } })
  }

  /** Gives the board the time of now, which is later than every board's before. */
  private mark(id: string): void {
    this.openedAt += 1
    this.boards = this.boards.map((b) => (b.id === id ? { ...b, last_opened_ms: this.openedAt } : b))
  }

  tasksOf(boardId: string): Map<string, StoredTask> {
    let tasks = this.tasks.get(boardId)
    if (tasks === undefined) this.tasks.set(boardId, (tasks = new Map()))
    return tasks
  }

  /** A task and its run that were there before the page loaded. */
  seed(boardId: string, key: string, prompt: string, summary: Run): void {
    this.tasksOf(boardId).set(key, { key, prompt, runs: [] })
    this.addRun(boardId, summary)
  }

  addRun(boardId: string, summary: Run): void {
    this.runs.set(summary.id, summary)
    const key = summary.tasks[0]?.key
    // A run with no task is in no task's list, as `task.get` gives them.
    if (key !== undefined) this.tasksOf(boardId).get(key)!.runs.unshift(summary.id)
  }

  setRun(id: string, over: Partial<Run>): void {
    this.runs.set(id, { ...this.runs.get(id)!, ...over })
  }

  /** The run's agent finished: it ended, its review item waits and its diff is there. */
  finish(id: string, itemId = 'q-review'): void {
    const task = this.runs.get(id)!.tasks[0]!.key
    this.setRun(id, { state: { state: 'ended', outcome: 'done' }, ended_ms: 5_000 })
    this.items = [reviewItem(itemId, id, task)]
    this.diffs.set(id, diff())
    this.patches.set('src/a.ts', '@@ -1 +1 @@\n-old\n+new\n')
  }

  /** The Queue's change notice and the run's transition, as the daemon sends them. */
  announce(runId: string): void {
    this.owner.push({
      method: 'daemon.event',
      params: {
        seq: 1,
        wall_ms: 1,
        actor: { kind: 'workflow' },
        experiment: null,
        body: { event: 'run.transition', run: runId, from: null, to: { state: 'running' } },
      },
    })
  }

  /** What `task.apply` answers: the page makes a scratch task. A world that holds plan items answers a `move` too. */
  protected applyTask({ board: boardId, apply }: TaskApplyParamsInput): TaskApplyResultOutput {
    if (this.refuseCreate !== null) return { result: { outcome: 'refused', message: this.refuseCreate } }
    const key = `scratch:${this.nextTask++}`
    const prompt = String((apply.args as { prompt?: string } | undefined)?.prompt ?? '')
    this.tasksOf(boardId).set(key, { key, prompt, runs: [] })
    this.created(key, prompt)
    return { result: { outcome: 'ok', files: [], items: [], task: taskOf(key, prompt), version: 'v1' } }
  }

  /** What `task.get` answers: the scratch tasks the page made, with their runs. */
  protected getTask({ board: boardId, id }: TaskGetParamsInput): TaskGetResultOutput {
    const stored = this.tasksOf(boardId).get(id)
    if (stored === undefined) return { ambiguous: [], copies: [], collisions: [], links: [], runs: [] }
    const task = taskOf(stored.key, stored.prompt)
    return { task, ambiguous: [], copies: [], collisions: [], links: [], runs: stored.runs }
  }

  /** A scratch task was made. A world that lists tasks lists it here. */
  protected created(_key: string, _prompt: string): void {}

  callsTo(method: string): unknown[] {
    return this.owner.calls.filter((c) => c.method === method).map((c) => c.params)
  }
}

/** The hosts the fake daemon counts as git hosts: the daemon's list is its own, and the page never holds one. */
function servesGit(host: string): boolean {
  return ['github.com', 'gitlab.com'].some((git) => host === git || host.endsWith(`.${git}`))
}

/** The first page of a `task.list` of a board with no task, as the daemon gives it. */
function emptyListing(): TaskListResultOutput {
  return {
    tasks: [],
    collections: [],
    collisions: [],
    divergence: [],
    divergent: [],
    branch_only: [],
    invalid: [],
    not_started: [],
    refreshing: false,
    sources: [],
    sources_started: 0,
    stale_sources: [],
  }
}

function failed(message: string) {
  return { id: 'git_repo' as const, ok: false, required: true, message }
}

function taskOf(key: string, prompt: string): TaskOutput {
  return {
    aliases: [],
    body: prompt,
    collections: [],
    fields: {},
    id: key,
    key,
    labels: [],
    links: [],
    owners: [],
    state: { category: 'ready', status: 'ready' },
    templateFields: {},
    title: prompt.split('\n')[0]!,
    version: 'v1',
  }
}
