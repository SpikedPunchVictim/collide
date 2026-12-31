// What the Overview does (ts-0081-wm): it calls the owner and dispatches the reducer's actions (`state.ts`). It
// is plain code over an `OwnerClient`, so a test drives it with a `FakeOwner` and no browser, and the React page
// (`useLoop.ts`) only reads its state and calls its methods.
//
// The page follows one run: the newest run, the run it started, or the run of a Queue item the person opened. A run
// that starts later takes the card, whoever started it, unless the run followed has its own item waiting. It reloads
// what it shows from the daemon, never from the events themselves: an event only says that it is time to look. So a
// reload after the event stream came back (`shell.connection`, `back`) is the same code as a reload after any event,
// and a gap in the daemon's log never leaves the page behind.
import { type ChannelEvent, CONNECTION_EVENT, type OwnerClient, toOwnerError } from '../owner/client.ts'
import { type LoopAction, type LoopState, initialLoopState, loopReducer } from './state.ts'
import type {
  AgentVersions,
  AnsweredResult,
  BoardSummary,
  DiffResult,
  Followed,
  FollowUp,
  FollowUpAnswer,
  GuardFacts,
  GuardMode,
  ItemAnswer,
  Presence,
  QueueItem,
  RunRecord,
  RunSummary,
} from './types.ts'
import type { ExternalGrantWireInput } from '../owner/generated.ts'
import { parseBudget } from './budget.ts'
import { readSourceFacts } from './source-facts.ts'
import {
  type FollowUpRead,
  NO_FOLLOW_UPS,
  carryInPlan,
  dismissInPlan,
  foldInPlan,
  isOpenFollowUp,
  isTaskFollowUp,
  keepInPlan,
  readFoldedAfterStart,
  readFollowUps,
  resolveQuestionInPlan,
  unkept,
} from './follow-ups.ts'
import {
  ACCEPTED_WORDS,
  ALLOWED_ONCE_WORDS,
  DENIED_WORDS,
  DISCARDED_WORDS,
  DISMISSED_WORDS,
  INTEGRATING_WORDS,
  NO_BOARD_WORDS,
  QUEUED_WORDS,
  SENT_BACK_WORDS,
  STATUS_DISMISSED_WORDS,
  allowedForPhaseNotice,
  allowedForRunNotice,
  deniedHostNotice,
  revokedNotice,
  sourceDismissedWords,
  sourceFreshWords,
  sourceStillStaleWords,
} from './words.ts'

/** The workflow of a prompt: `collide/quick` (Stage 3c). */
export const QUICK_WORKFLOW = 'collide/quick'

/** The Queue kinds whose item holds the card on its run while it waits. */
const FOLLOWED_KINDS: ReadonlySet<QueueItem['kind']> = new Set(['permission', 'network_host', 'review'])

/** The daemon events that say a run or the Queue may have changed. The rest are not worth a reload. */
const RELOAD_EVENTS: ReadonlySet<string> = new Set([
  'run.transition',
  'phase.transition',
  'permission.requested',
  'permission.answered',
  // A host held for the run, or let go of: the rows of the allowed hosts are the daemon's, so they are read again.
  'guard.decision',
  'workspace.transition',
  'task.changed',
])

/** What locating a board came to: `problem` when it was refused, else `note` when the daemon has something to add. */
export interface LocateOutcome {
  readonly problem: string | null
  readonly note: string | null
}

export interface Loop {
  getState(): LoopState
  /** Calls `listener` after each change of the state. Gives the function that stops it. */
  subscribe(listener: () => void): () => void
  /** Listens to the event channel and loads the page. It finishes when the first load has. */
  open(): Promise<void>
  /** Stops listening. */
  close(): void
  /** Finishes when no reload is waiting or running. */
  idle(): Promise<void>
  /** Switches the window to the board at once, and tells the daemon so the next window opens on it (`board.pick`). */
  chooseBoard(id: string): void
  openFolder(path: string): Promise<void>
  /**
   * Opens a folder as a board, and says whether it opened (`ts-0194-qp`). With `initGit` a folder that is not a git
   * repository is made one first. When it did not open, `problems` is the daemon's own words, as `folderProblems`
   * keeps them.
   */
  openChecked(path: string, initGit?: boolean): Promise<FolderOutcome>
  /** Reads the boards again, so a folder that moved since the last read shows as missing (`ts-0191-nv`). */
  refreshBoards(): Promise<void>
  /**
   * Points a board whose folder moved at the folder it is in now (`board.locate`). The board keeps its id and what it
   * held. A refusal is the daemon's own words in `problem`, and the board stays as it was.
   */
  locateBoard(board: string, path: string): Promise<LocateOutcome>
  /**
   * Takes a board out of Collide (`board.remove`; ts-0222-gx): it is hidden, and nothing is deleted. Opening its folder
   * again brings it back. The window moves off it to the board picked last that is still listed, or to the first-run
   * page. A refusal is the daemon's own words, as the problem, and the board stays; `null` when it was removed.
   */
  removeBoard(board: string): Promise<string | null>
  /** Chooses the guard mode of the next launch (ts-0246-ft). Until it is called the daemon's own answer stands. */
  setGuardMode(mode: GuardMode): void
  /** Chooses "Don't wait for me" for the next launch and send-back (ts-0251-fc): `absent` when it is on. */
  setPresence(presence: Presence): void
  /** Sets the "Stop at $" field, as typed. A prompt and a send-back are capped at what it says (ts-0235-bk). */
  setBudget(text: string): void
  /** Makes the task and starts the run. True when the run started. */
  startRun(prompt: string): Promise<boolean>
  allowOnce(item: string): Promise<void>
  deny(item: string): Promise<void>
  /** Allow for this run: the daemon holds the host for the role of the phase until the run ends (ts-0254-dc). */
  allowHostForRun(item: string): Promise<void>
  /** Allow for this phase: nothing is held, so the next phase asks again. The one allow a git host takes. */
  allowHostForPhase(item: string): Promise<void>
  denyHost(item: string): Promise<void>
  /** Ends the allow of a host the person gave for the run on the card. The phase running keeps it; the next asks. */
  revokeHost(host: string): Promise<void>
  /** Puts a paused run's branch back at a phase checkpoint. A refusal is said on the page. */
  rewind(runId: string, commit: string): Promise<void>
  accept(item: string): Promise<void>
  /** Accepts the run and leaves its private follow-ups private: an answer of the question Accept asked. */
  acceptLeavingPrivate(item: string): Promise<void>
  /** Keeps each private follow-up of the run, then accepts it. Nothing is accepted if a Keep is refused. */
  keepAndAccept(item: string): Promise<void>
  /** Drops the question Accept asked: no call is made. */
  cancelAccept(): void
  /** Moves a private follow-up to the shared root of the checkout (the plan pack's `move`), as the person. */
  keepFollowUp(key: string): Promise<void>
  /** Folds a follow-up task into `into`, and links `carries` from the run's task to `into` (0.10, Task flow). Returns true when applied. */
  foldFollowUp(key: string, into: string): Promise<boolean>
  /** Carries a private follow-up: Keep plus a `carries` link from the run's task to it (0.10, Task flow). */
  carryFollowUp(key: string): Promise<void>
  /** Dismisses a follow-up (`setStatus` to `dropped`, optional `reason`), leaving it private. Returns true when applied. */
  dismissFollowUp(key: string, reason?: string): Promise<boolean>
  /** Answers several open follow-ups at once with the same answer. Returns true when all targets were applied. */
  answerFollowUps(keys: readonly string[], answer: FollowUpAnswer): Promise<boolean>
  /** Resolves a follow-up question with `choice`. Returns an error message, or null on success. */
  resolveFollowUpQuestion(key: string, choice: string): Promise<string | null>
  /** Drops a confirmation the CLI asked for, which writes nothing. */
  dismiss(item: string): Promise<void>
  /** Looks at a source that could not be checked, now (`queue.answer` retry). */
  retry(item: string): Promise<void>
  /** Raises a budget hold's cap by `amountUsd` (`queue.answer` `raise_cap`). */
  raiseCap(item: string, amountUsd: number): Promise<void>
  reprompt(item: string, words: string): Promise<void>
  /** The first press asks again; the second sends the discard. */
  discard(item: string): Promise<void>
  /** Keeps the work after the first press of discard. */
  keep(): void
  /** Drops the words of a refused answer, which stay until then. */
  dismissRefusal(): void
  /** Shows one file's patch, or no patch for `null`. */
  pickFile(path: string | null): Promise<void>
  /** Follows the run of another item of the Queue. */
  openItem(item: string): Promise<void>
  /** Follows a specific run in the Overview's list. */
  selectRun(runId: string): Promise<void>
  /** Keeps the run the person chose on the page: a run that starts does not take its place. */
  holdChosen(hold: boolean): void
  /** Whether the person chose the run that is followed, by picking it or by starting it. */
  followsChosen(): boolean
  /** Reads the runs and the Queue again. An agent's output sends no event for it, and `last_output_ms` moves with it. */
  refreshRuns(): Promise<void>
  /** Stops a live run (Stage 9a). */
  stopRun(runId: string): Promise<void>
  /** Holds a run once its agent's step has ended. Resolves to why it was not held, or null. */
  pauseRun(run: string): Promise<string | null>
  /** Carries on a run the person paused. Resolves to why it did not, or null. */
  resumeRun(run: string): Promise<string | null>
  /** Writes to the agent of a running phase. Resolves to why it was not sent, or null. */
  messageAgent(run: string, phase: string, note: string): Promise<string | null>
  /** Answers a question in the person's own words. Resolves to why it was not taken, or null. */
  answerText(item: string, text: string): Promise<string | null>
  /** Proceeds on a review-loop ask_human item. */
  proceed(item: string): Promise<void>
  /** Stops a paused run from an ask_human item. */
  stopItem(item: string): Promise<void>
  /** Starts a workflow run for an existing board task (Stage 9a). */
  launchTask(params: LaunchTaskRequest): Promise<LaunchTaskOutcome>
}

export interface LaunchTaskRequest {
  readonly board: string
  readonly task: string
  readonly workflow: string
  readonly budgetUsd?: number | null
  readonly guardMode?: GuardMode | null
  readonly presence?: Presence
  /** The external actions the dialog listed; starting approves them for this run (ts-0504-sg). */
  readonly approvedExternal?: readonly ExternalGrantWireInput[]
}

export interface LaunchTaskOutcome {
  readonly started: string | null
  readonly problems: readonly string[]
}

/** What opening a folder did: it opened, or it did not and here is why. */
export interface FolderOutcome {
  readonly opened: boolean
  readonly problems: readonly string[]
}

/** What a window tells its loop about itself. */
export interface LoopOptions {
  /** The window started with defaults: it saves nothing, so a board picked in it is not sent to the daemon. */
  readonly defaults?: boolean
}

export function createLoop(owner: OwnerClient, options: LoopOptions = {}): Loop {
  return new LoopController(owner, options.defaults === true)
}

class LoopController implements Loop {
  private state = initialLoopState()
  private readonly listeners = new Set<() => void>()
  private stopListening: (() => void) | null = null
  private closed = false
  /** Counts opens and closes, so a subscription that finishes after a close (or a newer open) is dropped. */
  private generation = 0
  /** Reads of `run.guard` that a choice of board started and that have not finished, which `idle` waits for. */
  private readonly guardReads = new Set<Promise<void>>()
  private wanted: 'light' | 'full' | null = null
  private draining: Promise<void> | null = null
  /** A task made for a prompt whose run was refused, so the same prompt again makes no second task. */
  private unstarted: { board: string; prompt: string; key: string } | null = null
  /** The newest run the last reload saw. A run that is not this one started since, and takes the card. */
  private newestSeen: string | null = null
  /** The run the person chose, by "Open" or by starting it. Only its own waiting item holds the card. */
  private chosen: string | null = null
  /** The page shown keeps the run the person chose, whatever starts: the Overview does. */
  private holding = false

  constructor(
    private readonly owner: OwnerClient,
    private readonly defaults: boolean,
  ) {
    // The page hands these to components as callbacks (`LoopActions`), so each keeps its `this`.
    this.chooseBoard = this.chooseBoard.bind(this)
    this.openFolder = this.openFolder.bind(this)
    this.openChecked = this.openChecked.bind(this)
    this.refreshBoards = this.refreshBoards.bind(this)
    this.locateBoard = this.locateBoard.bind(this)
    this.removeBoard = this.removeBoard.bind(this)
    this.setBudget = this.setBudget.bind(this)
    this.setGuardMode = this.setGuardMode.bind(this)
    this.setPresence = this.setPresence.bind(this)
    this.startRun = this.startRun.bind(this)
    this.allowOnce = this.allowOnce.bind(this)
    this.deny = this.deny.bind(this)
    this.allowHostForRun = this.allowHostForRun.bind(this)
    this.allowHostForPhase = this.allowHostForPhase.bind(this)
    this.denyHost = this.denyHost.bind(this)
    this.revokeHost = this.revokeHost.bind(this)
    this.rewind = this.rewind.bind(this)
    this.accept = this.accept.bind(this)
    this.acceptLeavingPrivate = this.acceptLeavingPrivate.bind(this)
    this.keepAndAccept = this.keepAndAccept.bind(this)
    this.cancelAccept = this.cancelAccept.bind(this)
    this.keepFollowUp = this.keepFollowUp.bind(this)
    this.foldFollowUp = this.foldFollowUp.bind(this)
    this.carryFollowUp = this.carryFollowUp.bind(this)
    this.dismissFollowUp = this.dismissFollowUp.bind(this)
    this.answerFollowUps = this.answerFollowUps.bind(this)
    this.resolveFollowUpQuestion = this.resolveFollowUpQuestion.bind(this)
    this.dismiss = this.dismiss.bind(this)
    this.proceed = this.proceed.bind(this)
    this.stopItem = this.stopItem.bind(this)
    this.retry = this.retry.bind(this)
    this.reprompt = this.reprompt.bind(this)
    this.discard = this.discard.bind(this)
    this.keep = this.keep.bind(this)
    this.dismissRefusal = this.dismissRefusal.bind(this)
    this.pickFile = this.pickFile.bind(this)
    this.openItem = this.openItem.bind(this)
    this.selectRun = this.selectRun.bind(this)
    this.holdChosen = this.holdChosen.bind(this)
    this.followsChosen = this.followsChosen.bind(this)
    this.refreshRuns = this.refreshRuns.bind(this)
    this.stopRun = this.stopRun.bind(this)
    this.pauseRun = this.pauseRun.bind(this)
    this.resumeRun = this.resumeRun.bind(this)
    this.messageAgent = this.messageAgent.bind(this)
    this.answerText = this.answerText.bind(this)
    this.launchTask = this.launchTask.bind(this)
  }

  getState(): LoopState {
    return this.state
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  private dispatch(action: LoopAction): void {
    this.state = loopReducer(this.state, action)
    for (const listener of [...this.listeners]) listener()
  }

  // ---- the channel and the reloads ------------------------------------------------------------------------------

  async open(): Promise<void> {
    this.closed = false
    const generation = ++this.generation
    // Listen first, so an event between the subscription and the load is not missed.
    const stop = await this.owner.subscribe((event) => this.heard(event))
    if (this.generation === generation) this.stopListening = stop
    else stop()
    await this.reload(true)
  }

  close(): void {
    this.closed = true
    this.generation++
    this.stopListening?.()
    this.stopListening = null
  }

  async idle(): Promise<void> {
    while (this.draining !== null || this.guardReads.size > 0) await Promise.all([this.draining, ...this.guardReads])
  }

  private heard(event: ChannelEvent): void {
    if (event.method === CONNECTION_EVENT) {
      this.dispatch({ type: 'connection', state: event.params.state === 'lost' ? 'lost' : 'live' })
      if (event.params.state === 'back') void this.reload(true)
    } else if (event.method === 'queue.changed') {
      void this.reload(false)
    } else if (event.method === 'board.changed') {
      // A board left the list, here or in another window: the list is read again, and a window on it moves off.
      void this.reload(true)
    } else if (event.method === 'daemon.event' && RELOAD_EVENTS.has(event.params.body.event)) {
      void this.reload(false)
    }
  }

  /** Asks for a reload. Asks that come while one runs are met with one more reload after it. */
  private reload(full: boolean): Promise<void> {
    this.wanted = full || this.wanted === 'full' ? 'full' : 'light'
    this.draining ??= this.drain()
    return this.draining
  }

  private async drain(): Promise<void> {
    try {
      while (this.wanted !== null && !this.closed) {
        const full = this.wanted === 'full'
        this.wanted = null
        try {
          await this.sync(full)
        } catch (failure) {
          this.dispatch({ type: 'sync_failed', problem: `Could not reach Collide: ${toOwnerError(failure).message}` })
        }
      }
    } finally {
      this.draining = null
    }
  }

  /**
   * One reload: the runs, the Queue, the run that is followed and its diff. `full` also reads the boards and the
   * versions of `claude`.
   */
  private async sync(full: boolean): Promise<void> {
    const { followed } = this.state
    const [boards, versions, queue, listed] = await Promise.all([
      full ? this.owner.rpc('board.list').then((r) => r.boards) : undefined,
      full ? this.readVersions() : undefined,
      this.owner.rpc('queue.list', {}),
      // Recent runs across the daemon, newest first: the Overview shows them all and `runs[0]` is the newest.
      this.owner.rpc('run.list', { limit: 50 }),
    ])
    const items = queue.items
    const sourceFacts = await readSourceFacts(this.owner, items)
    const newest = listed.runs[0]?.id ?? null
    // A run the page has not seen takes the card, unless the person chose the run followed and its own item waits: they
    // are answering it. Otherwise the run followed stays, which keeps the person's choice.
    const waits = followed !== null && items.some((i) => i.run === followed.run && FOLLOWED_KINDS.has(i.kind))
    const held = followed !== null && followed.run === this.chosen && (waits || this.holding)
    const pendingPick = this.holding && this.chosen !== null && followed?.run !== this.chosen
    const takesCard = !pendingPick && (followed === null || (newest !== this.newestSeen && !held))
    const runId = pendingPick
      ? this.chosen!
      : takesCard
        ? (newest ?? followed?.run ?? null)
        : (followed?.run ?? null)
    const target = runId === null ? null : await this.targetOf(runId, boards ?? this.state.boards, followed)
    const record = target === null ? null : await this.recordOf(target.run.id)
    const { diff, problem: diffProblem } =
      target === null ? { diff: null, problem: null } : await this.diffOf(target.run.id, items)
    const { followUps, problem: followUpsProblem, foldedAfterStart } =
      target === null ? NO_FOLLOW_UPS : await this.followUpsOf(target, items, diff)
    // A run held back stays unseen, so it takes the card once the item is gone.
    if (runId === newest) this.newestSeen = newest
    this.dispatch({
      type: 'synced',
      at: Date.now(),
      ...(boards === undefined ? {} : { boards }),
      ...(versions === undefined ? {} : { versions }),
      items,
      sourceFacts,
      followed: target?.followed ?? null,
      run: target?.run ?? null,
      runs: listed.runs,
      record,
      diff,
      diffProblem,
      followUps,
      followUpsProblem,
      foldedAfterStart,
    })
    if (full) await this.refreshGuard()
  }

  /**
   * Reads what a launch on the board shown would get (`run.guard`), for the mode the person has chosen, when they have.
   * The answer is kept with the board and the mode it was asked about, so one that comes late for a board or a mode
   * that is no longer shown is dropped. It is an extra, as the versions are: a daemon that cannot answer leaves the
   * field on the built-in default with no source said, and the page working.
   */
  private async refreshGuard(): Promise<void> {
    const board = this.state.boardId
    if (board === null) return
    const asked = this.state.guardChoice
    let facts: GuardFacts | null
    try {
      facts = await this.owner.rpc('run.guard', asked === null ? { board } : { board, guard_mode: asked })
    } catch {
      facts = null
    }
    this.dispatch({ type: 'guard_read', board, asked, facts })
  }

  private readGuardSoon(): void {
    const read = this.refreshGuard().finally(() => this.guardReads.delete(read))
    this.guardReads.add(read)
  }

  private async readVersions(): Promise<AgentVersions | null> {
    try {
      const { agents } = await this.owner.rpc('daemon.agent_versions')
      return agents.find((a) => a.agent === 'claude') ?? agents[0] ?? null
    } catch {
      // The chips are an extra: a daemon that cannot read the versions leaves the page working.
      return null
    }
  }

  /**
   * The record of the run on the card: its cap, why it failed, and what it cost. It is an extra, as the versions
   * are: a daemon that has none (a run it lost) leaves the page working, with no cap or cost shown.
   */
  private async recordOf(run: string): Promise<RunRecord | null> {
    try {
      return await this.owner.rpc('run.record', { run })
    } catch {
      return null
    }
  }

  /** The run, and what the page says about it. The words of the task are read once, when the run first shows. */
  private async targetOf(
    runId: string,
    boards: readonly BoardSummary[],
    followed: Followed | null,
  ): Promise<{ run: RunSummary; followed: Followed }> {
    const { summary } = await this.owner.rpc('run.get', { run: runId })
    if (followed?.run === summary.id && (followed.prompt !== null || followed.task === null)) {
      return { run: summary, followed }
    }
    const key = summary.tasks[0]?.key ?? null
    if (followed !== null && key !== null && followed.task === key && followed.prompt !== null) {
      return { run: summary, followed: { ...followed, run: summary.id } }
    }
    const found = await this.findTask(boards, key, summary.id, summary.board ?? null)
    return { run: summary, followed: { ...found, run: summary.id } }
  }

  /** The board that holds the task, and its words: a task key is only known on its own board. */
  private async findTask(
    boards: readonly BoardSummary[],
    key: string | null,
    runId: string,
    preferredBoard: string | null = null,
  ): Promise<Omit<Followed, 'run'>> {
    if (key !== null) {
      const ordered =
        preferredBoard === null
          ? boards
          : [
              ...boards.filter((board) => board.id === preferredBoard),
              ...boards.filter((board) => board.id !== preferredBoard),
            ]
      for (const board of ordered) {
        try {
          const { task, runs } = await this.owner.rpc('task.get', { board: board.id, id: key })
          if (task != null && runs.includes(runId)) {
            return { board: board.id, task: key, prompt: task.body ?? task.title }
          }
        } catch {
          // A board whose task lookup fails must not prevent opening the run.
        }
      }
    }
    return { board: preferredBoard, task: key, prompt: null }
  }

  /**
   * The changes of a run whose review waits. A run whose branch is gone (its repository was deleted) has none to read,
   * and that must not stop the page: its item is still there to answer, and the reason is said on the card.
   */
  private async diffOf(
    runId: string,
    items: readonly QueueItem[],
  ): Promise<{ diff: DiffResult | null; problem: string | null }> {
    const waiting = items.some((i) => i.run === runId && i.kind === 'review')
    if (!waiting) return { diff: null, problem: null }
    try {
      return { diff: await this.owner.rpc('run.diff', { run: runId }), problem: null }
    } catch (failure) {
      return { diff: null, problem: toOwnerError(failure).message }
    }
  }

  /** What the run left for the person, read while its review waits, plus any fold lines added after start. */
  private async followUpsOf(
    target: { run: RunSummary; followed: Followed },
    items: readonly QueueItem[],
    diff: DiffResult | null,
  ): Promise<FollowUpRead> {
    const waiting = items.some((i) => i.run === target.run.id && i.kind === 'review')
    const { board, task } = target.followed
    if (!waiting) {
      const folded = await readFoldedAfterStart(this.owner, board, task, target.run.workspace)
      return folded.length === 0 ? NO_FOLLOW_UPS : { followUps: [], problem: null, foldedAfterStart: folded }
    }
    return readFollowUps(this.owner, { board, task, run: target.run, diff })
  }

  // ---- what the person does -------------------------------------------------------------------------------------

  chooseBoard(id: string): void {
    this.dispatch({ type: 'board_chosen', id })
    if (!this.defaults) void this.recordPick(id)
    this.readGuardSoon()
  }

  /**
   * Tells the daemon which board was picked or opened here, so the next window opens on it. The pick stands in this
   * window whatever the daemon answers: a daemon that could not record it leaves the window on the board and keeps the
   * earlier one, and the next pick or open records again.
   */
  private async recordPick(board: string): Promise<void> {
    try {
      await this.owner.rpc('board.pick', { board })
    } catch {
      // Nothing to show: the board is already chosen, and the record is only for the next window.
    }
  }

  async openFolder(path: string): Promise<void> {
    await this.openChecked(path)
  }

  async openChecked(path: string, initGit = false): Promise<FolderOutcome> {
    const root = path.trim()
    if (root === '') return { opened: false, problems: [] }
    let problems: readonly string[]
    try {
      const { board, checks } = await this.owner.rpc('board.open', initGit ? { root, init_git: true } : { root })
      if (board != null) {
        this.dispatch({ type: 'board_opened', board })
        // The daemon marks only what a window picks: the command line opens boards too, and must not move the window.
        if (!this.defaults) void this.recordPick(board.id)
        this.readGuardSoon()
        return { opened: true, problems: [] }
      }
      const failed = checks.filter((c) => !c.ok).map((c) => c.message)
      problems = failed.length > 0 ? failed : ['Collide could not open this folder.']
    } catch (failure) {
      problems = [toOwnerError(failure).message]
    }
    this.dispatch({ type: 'folder_refused', problems })
    return { opened: false, problems }
  }

  refreshBoards(): Promise<void> {
    return this.reload(true)
  }

  async locateBoard(board: string, path: string): Promise<LocateOutcome> {
    const folder = path.trim()
    if (folder === '') return { problem: 'Type the folder, or choose it.', note: null }
    try {
      const located = await this.owner.rpc('board.locate', { board, path: folder })
      this.dispatch({ type: 'board_opened', board: located.board })
      return { problem: null, note: located.note ?? null }
    } catch (failure) {
      return { problem: toOwnerError(failure).message, note: null }
    }
  }

  async removeBoard(board: string): Promise<string | null> {
    try {
      await this.owner.rpc('board.remove', { board })
    } catch (failure) {
      return toOwnerError(failure).message
    }
    await this.reload(true)
    return null
  }

  setBudget(text: string): void {
    this.dispatch({ type: 'budget_typed', text })
  }

  setGuardMode(mode: GuardMode): void {
    this.dispatch({ type: 'guard_chosen', mode })
    // The flags' sentences follow the mode, so the daemon is asked again with it (ts-0262-jp).
    this.readGuardSoon()
  }

  setPresence(presence: Presence): void {
    this.dispatch({ type: 'presence_chosen', presence })
  }

  async startRun(prompt: string): Promise<boolean> {
    if (this.state.sending) return false
    // A bad amount is said beside the field, so nothing is sent and no task is made for it.
    const budget = parseBudget(this.state.budget)
    if ('problem' in budget) return false
    const board = this.state.boardId
    if (board === null) {
      this.dispatch({ type: 'refused', message: NO_BOARD_WORDS })
      return false
    }
    if (prompt.trim() === '') return false
    this.dispatch({ type: 'sending' })
    try {
      const key = await this.taskFor(board, prompt)
      if (key === null) return false
      const started = await this.owner.rpc('run.start', {
        board,
        tasks: [key],
        workflow: QUICK_WORKFLOW,
        budget_usd: budget.usd,
        // Only a mode the person chose goes with the launch: the daemon resolves the rest (`run.guard`).
        ...(this.state.guardChoice === null ? {} : { guard_mode: this.state.guardChoice }),
        // Always sent, so the word on the wire is the one on the page.
        presence: this.state.presence,
      })
      if (started.outcome === 'refused') {
        this.dispatch({ type: 'refused', message: started.problems.map((p) => p.message).join(' ') })
        return false
      }
      this.unstarted = null
      this.chosen = started.run
      this.dispatch({ type: 'run_started', followed: { board, task: key, prompt, run: started.run } })
    } catch (failure) {
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message })
      return false
    }
    await this.reload(false)
    return true
  }

  /** The scratch task for a prompt: the one a refused start left, or a new one. Null when the daemon refused it. */
  private async taskFor(board: string, prompt: string): Promise<string | null> {
    if (this.unstarted?.board === board && this.unstarted.prompt === prompt) return this.unstarted.key
    const { result, queued } = await this.owner.rpc('task.apply', {
      board,
      source: 'scratch',
      apply: { op: 'create', args: { prompt } },
    })
    if (result?.outcome !== 'ok') {
      // A scratch write is never queued, so `queued` is for the type's sake: it says why if one ever is.
      const fallback = queued?.reason ?? 'Collide could not make the task.'
      const message = result?.outcome === 'refused' ? result.message : fallback
      this.dispatch({ type: 'refused', message })
      return null
    }
    this.unstarted = { board, prompt, key: result.task.key }
    return result.task.key
  }

  allowOnce(item: string): Promise<void> {
    return this.answer(item, { type: 'permission', reply: { type: 'allow' } })
  }

  deny(item: string): Promise<void> {
    return this.answer(item, { type: 'permission', reply: { type: 'deny' } })
  }

  allowHostForRun(item: string): Promise<void> {
    return this.answer(item, { type: 'host', reply: { type: 'allow_run' } })
  }

  allowHostForPhase(item: string): Promise<void> {
    return this.answer(item, { type: 'host', reply: { type: 'allow_phase' } })
  }

  denyHost(item: string): Promise<void> {
    return this.answer(item, { type: 'host', reply: { type: 'deny' } })
  }

  async revokeHost(host: string): Promise<void> {
    const run = this.state.run?.id
    if (run === undefined || this.state.sending) return
    this.dispatch({ type: 'sending' })
    try {
      const result = await this.owner.rpc('run.revoke_host', { run, host })
      if (result.outcome === 'refused') {
        this.dispatch({ type: 'host_refused', item: null, message: result.message })
      } else {
        this.dispatch({ type: 'answered', notice: revokedNotice(host), sentBack: false })
      }
    } catch (failure) {
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message })
    }
    await this.reload(false)
  }

  async rewind(run: string, commit: string): Promise<void> {
    if (this.state.sending) return
    this.dispatch({ type: 'sending' })
    try {
      const result = await this.owner.rpc('run.rewind', { run, commit })
      if (result.outcome === 'refused') {
        this.dispatch({ type: 'refused', message: result.message })
      } else {
        this.dispatch({ type: 'answered', notice: `Rewound ${run}.`, sentBack: false })
      }
    } catch (failure) {
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message })
    }
    await this.reload(false)
  }

  async accept(item: string): Promise<void> {
    // The run's follow-ups that are private are in no branch: Accept merges the branch and leaves them, so it asks.
    // An accept the Desk asked for is of the run's review, so it asks the same.
    const clicked = this.state.items.find((i) => i.id === item)
    const found =
      clicked?.kind === 'confirmation' && clicked.run != null
        ? this.state.items.find((i) => i.kind === 'review' && i.run === clicked.run)
        : clicked
    if (found?.kind === 'review') {
      // The follow-ups held are the card's run's. A review of another run takes the card first, so its own are read.
      if (found.run != null && found.run !== this.state.followed?.run) {
        await this.openItem(found.id)
        if (this.state.followed?.run !== found.run) return
      }
      if (unkept(this.state.followUps) > 0) {
        this.dispatch({ type: 'accept_asked' })
        return
      }
    }
    return this.answer(item, { type: 'accept' })
  }

  acceptLeavingPrivate(item: string): Promise<void> {
    return this.answer(item, { type: 'accept' })
  }

  async keepAndAccept(item: string): Promise<void> {
    if (this.state.sending) return
    this.dispatch({ type: 'sending' })
    for (const followUp of this.state.followUps.filter((each) => each.where === 'private' && isOpenFollowUp(each))) {
      const problem = await this.keepOne(followUp)
      if (problem !== null) {
        this.dispatch({ type: 'refused', message: problem })
        await this.reload(false)
        return
      }
    }
    await this.deliver(item, { type: 'accept' })
  }

  cancelAccept(): void {
    this.dispatch({ type: 'accept_cancelled' })
  }

  async keepFollowUp(key: string): Promise<void> {
    await this.answerFollowUps([key], { kind: 'keep' })
  }

  async foldFollowUp(key: string, into: string): Promise<boolean> {
    return this.answerFollowUps([key], { kind: 'fold', into })
  }

  async carryFollowUp(key: string): Promise<void> {
    await this.answerFollowUps([key], { kind: 'carry' })
  }

  async dismissFollowUp(key: string, reason?: string): Promise<boolean> {
    return this.answerFollowUps([key], { kind: 'dismiss', ...(reason === undefined ? {} : { reason }) })
  }

  async answerFollowUps(keys: readonly string[], answer: FollowUpAnswer): Promise<boolean> {
    const taskOnly = answer.kind === 'fold' || answer.kind === 'carry'
    const targets = this.state.followUps.filter(
      (each) =>
        keys.includes(each.key) &&
        each.where === 'private' &&
        isOpenFollowUp(each) &&
        (!taskOnly || isTaskFollowUp(each)),
    )
    if (targets.length === 0 || this.state.sending) return false
    this.dispatch({ type: 'sending' })
    for (const followUp of targets) {
      const problem = await this.applyOneFollowUp(followUp, answer)
      if (problem !== null) {
        this.dispatch({ type: 'refused', message: problem })
        await this.reload(false)
        return false
      }
      this.dispatch({ type: 'follow_up_answered', key: followUp.key, answer })
    }
    this.dispatch({ type: 'answered', notice: null, sentBack: false })
    await this.reload(false)
    return true
  }

  async resolveFollowUpQuestion(key: string, choice: string): Promise<string | null> {
    const found = this.state.followUps.find(
      (each) => each.key === key && each.where !== 'branch' && isOpenFollowUp(each),
    )
    if (found === undefined || this.state.sending) return null
    const board = this.state.followed?.board ?? null
    if (board === null) return 'Collide does not know which board this run is on.'
    this.dispatch({ type: 'sending' })
    let problem: string | null
    try {
      problem = await resolveQuestionInPlan(this.owner, board, found, choice)
    } catch (failure) {
      problem = toOwnerError(failure).message
    }
    if (problem === null) {
      this.dispatch({ type: 'question_answered', key: found.key, answer: choice.trim() })
      this.dispatch({ type: 'answered', notice: null, sentBack: false })
    } else {
      this.dispatch({ type: 'refused', message: problem })
    }
    await this.reload(false)
    return problem
  }

  /** Applies one of the four Task flow answers as the person: null on success, else the words to show. */
  private async applyOneFollowUp(followUp: FollowUp, answer: FollowUpAnswer): Promise<string | null> {
    const board = this.state.followed?.board ?? null
    if (board === null) return 'Collide does not know which board this run is on.'
    const runTaskKey = this.state.followed?.task ?? null
    try {
      switch (answer.kind) {
        case 'keep':
          return await keepInPlan(this.owner, board, followUp)
        case 'fold':
          return await foldInPlan(this.owner, board, followUp, answer.into, runTaskKey)
        case 'carry':
          return await carryInPlan(this.owner, board, followUp, runTaskKey)
        case 'dismiss':
          return await dismissInPlan(this.owner, board, followUp, answer.reason)
      }
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }

  /** Keeps one follow-up, as the person: null when it moved, else the words to show. */
  private async keepOne(followUp: FollowUp): Promise<string | null> {
    return this.applyOneFollowUp(followUp, { kind: 'keep' })
  }

  dismiss(item: string): Promise<void> {
    return this.answer(item, { type: 'dismiss' })
  }

  proceed(item: string): Promise<void> {
    return this.answer(item, { type: 'proceed' })
  }

  stopItem(item: string): Promise<void> {
    return this.answer(item, { type: 'stop' })
  }

  retry(item: string): Promise<void> {
    return this.answer(item, { type: 'retry' })
  }

  raiseCap(item: string, amountUsd: number): Promise<void> {
    return this.answer(item, { type: 'raise_cap', amount: { amount: amountUsd, currency: 'USD' } })
  }

  async reprompt(item: string, words: string): Promise<void> {
    if (words.trim() === '') return
    const budget = parseBudget(this.state.budget)
    if ('problem' in budget) return
    await this.answer(item, { type: 'reprompt', prompt: words, budget_usd: budget.usd, presence: this.state.presence })
  }

  async discard(item: string): Promise<void> {
    if (!this.state.confirmingDiscard) {
      this.dispatch({ type: 'discard_asked' })
      return
    }
    await this.answer(item, { type: 'discard' })
  }

  keep(): void {
    this.dispatch({ type: 'discard_kept' })
  }

  dismissRefusal(): void {
    this.dispatch({ type: 'refusal_dismissed' })
  }

  private async answer(item: string, answer: ItemAnswer): Promise<void> {
    if (this.state.sending) return
    this.dispatch({ type: 'sending', item })
    await this.deliver(item, answer)
  }

  /** Sends an answer the page has marked as sending, then reloads: what is true is what the daemon says. */
  private async deliver(item: string, answer: ItemAnswer): Promise<void> {
    // The item is read before the answer takes it out of the Queue: a host answer's notice names its host and phase.
    const asked = this.state.items.find((i) => i.id === item)
    try {
      const result = await this.owner.rpc('queue.answer', { item, answer })
      if (result.outcome === 'refused') {
        // A host answer's refusal sits in its card; every other refusal is shown in the page's banner.
        if (answer.type === 'host') this.dispatch({ type: 'host_refused', item, message: result.message })
        else this.dispatch({ type: 'refused', message: result.message, item })
      } else {
        const sentBack = answer.type === 'reprompt' && result.outcome === 'done'
        // The run that goes on with the work takes the place of the one sent back, which the person was on.
        if (sentBack) this.chosen = null
        this.dispatch({ type: 'answered', notice: noticeFor(answer, result, asked), sentBack })
      }
    } catch (failure) {
      // A failed call may have taken effect, and the shell's message says so; the reload below shows what is true.
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message, item })
    }
    await this.reload(false)
  }

  async pickFile(path: string | null): Promise<void> {
    this.dispatch({ type: 'file_picked', path })
    const run = this.state.run?.id
    if (path === null || run === undefined) return
    try {
      const { patch } = await this.owner.rpc('run.diff', { run, path })
      if (patch != null) this.dispatch({ type: 'patch_loaded', patch })
    } catch (failure) {
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message })
    }
  }

  async openItem(item: string): Promise<void> {
    const run = this.state.items.find((i) => i.id === item)?.run
    if (run == null || this.state.opening !== null) return
    this.dispatch({ type: 'opening', item })
    await this.follow(run, item)
    if (this.state.opening === item) this.dispatch({ type: 'opened' })
  }

  /** Keeps the run the person chose on the page until `hold` is false: a run that starts does not take its place. */
  refreshRuns(): Promise<void> {
    return this.reload(false)
  }

  followsChosen(): boolean {
    return this.state.followed !== null && this.state.followed.run === this.chosen
  }

  holdChosen(hold: boolean): void {
    this.holding = hold
  }

  async selectRun(run: string): Promise<void> {
    // Words about the last thing tried do not stay over the run picked now.
    if (this.state.refusal !== null) this.dismissRefusal()
    await this.follow(run)
  }

  /** Follows a run and reads its cards: false when it could not, and then the words say why, at `item` if given. */
  private async follow(run: string, item?: string): Promise<boolean> {
    const boards = this.state.boards
    const prevChosen = this.chosen
    this.chosen = run
    // Expand rows already listed right away instead of stalling on run.get / cross-board task.get.
    const cached = item === undefined ? this.state.runs.find((each) => each.id === run) : undefined
    if (cached !== undefined) {
      this.dispatch({
        type: 'run_started',
        followed: {
          board: cached.board ?? null,
          task: cached.tasks[0]?.key ?? null,
          prompt: null,
          run,
        },
        run: cached,
      })
      await this.reload(false)
      return true
    }
    try {
      const { summary } = await this.owner.rpc('run.get', { run })
      if (this.chosen !== run) return false
      const found = await this.findTask(boards, summary.tasks[0]?.key ?? null, run, summary.board ?? null)
      if (this.chosen !== run) return false
      this.dispatch({ type: 'run_started', followed: { ...found, run }, run: summary })
    } catch (failure) {
      if (this.chosen === run) this.chosen = prevChosen
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message, item })
      return false
    }
    await this.reload(false)
    return true
  }

  async stopRun(run: string): Promise<void> {
    if (this.state.sending) return
    this.dispatch({ type: 'sending' })
    try {
      await this.owner.rpc('run.stop', { run })
      this.dispatch({ type: 'answered', notice: `Stopped ${run}.`, sentBack: false })
    } catch (failure) {
      this.dispatch({ type: 'refused', message: toOwnerError(failure).message })
    }
    await this.reload(false)
  }

  pauseRun(run: string): Promise<string | null> {
    return this.hold('run.pause', run)
  }

  resumeRun(run: string): Promise<string | null> {
    return this.hold('run.resume', run)
  }

  private async hold(method: 'run.pause' | 'run.resume', run: string): Promise<string | null> {
    try {
      await this.owner.rpc(method, { run })
    } catch (failure) {
      return toOwnerError(failure).message
    }
    await this.reload(false)
    return null
  }

  async messageAgent(run: string, phase: string, note: string): Promise<string | null> {
    try {
      await this.owner.rpc('run.intervene', { run, phase, note })
      return null
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }

  async answerText(item: string, text: string): Promise<string | null> {
    if (this.state.sending) return 'Another answer is being sent.'
    this.dispatch({ type: 'sending', item })
    await this.deliver(item, { type: 'text', text })
    if (this.state.refusalItem === item && this.state.refusal !== null) return this.state.refusal
    return this.state.items.some((each) => each.id === item) ? 'The answer was not taken.' : null
  }

  async launchTask(request: LaunchTaskRequest): Promise<LaunchTaskOutcome> {
    if (this.state.sending) return { started: null, problems: ['Another action is already in progress.'] }
    this.dispatch({ type: 'sending' })
    try {
      const result = await this.owner.rpc('run.start', {
        board: request.board,
        tasks: [request.task],
        workflow: request.workflow,
        ...(request.budgetUsd != null ? { budget_usd: request.budgetUsd } : {}),
        ...(request.guardMode != null ? { guard_mode: request.guardMode } : {}),
        ...(request.presence != null ? { presence: request.presence } : {}),
        ...(request.approvedExternal?.length ? { approved_external: [...request.approvedExternal] } : {}),
      })
      if (result.outcome === 'refused') {
        const messages = result.problems.map((p) => p.message)
        this.dispatch({ type: 'refused', message: messages.join('\n') })
        return { started: null, problems: messages }
      }
      this.chosen = result.run
      this.dispatch({
        type: 'run_started',
        followed: { run: result.run, board: request.board, task: request.task, prompt: null },
      })
      await this.reload(false)
      return { started: result.run, problems: [] }
    } catch (failure) {
      const message = toOwnerError(failure).message
      this.dispatch({ type: 'refused', message })
      return { started: null, problems: [message] }
    }
  }
}

/** The notice for a host answer that worked, or null for an item that is not a host's. */
function hostNotice(answer: Extract<ItemAnswer, { type: 'host' }>, asked: QueueItem | undefined): string | null {
  const ask = asked?.host
  if (ask == null) return null
  switch (answer.reply.type) {
    case 'allow_run':
      return allowedForRunNotice(ask.host, asked?.run ?? 'the run', ask.role)
    case 'allow_phase':
      return allowedForPhaseNotice(ask.host, asked?.phase ?? null)
    case 'deny':
      return deniedHostNotice(asked?.run ?? 'The run')
  }
}

/** What a Retry or a Dismiss of a source that could not be checked says (ts-0289-fe; the mock's answer). */
function sourceCheckNotice(answer: ItemAnswer, result: AnsweredResult, source: string): string | null {
  if (answer.type === 'dismiss') return sourceDismissedWords(source)
  if (answer.type !== 'retry') return null
  return result.outcome === 'queued' ? sourceStillStaleWords(source) : sourceFreshWords(source)
}

function noticeFor(answer: ItemAnswer, result: AnsweredResult, asked: QueueItem | undefined): string | null {
  if (asked?.kind === 'status_check' && answer.type === 'dismiss') return STATUS_DISMISSED_WORDS
  if (asked?.kind === 'source_check' && asked.source != null) return sourceCheckNotice(answer, result, asked.source)
  switch (result.outcome) {
    case 'merged':
      return ACCEPTED_WORDS
    case 'integrating':
      return INTEGRATING_WORDS
    case 'queued':
      return QUEUED_WORDS
    case 'discarded':
      return `${DISCARDED_WORDS} ${result.note}`
    case 'done':
      if (answer.type === 'host') return hostNotice(answer, asked)
      if (answer.type === 'permission') return answer.reply.type === 'allow' ? ALLOWED_ONCE_WORDS : DENIED_WORDS
      return answer.type === 'accept'
        ? 'Accepted.'
        : answer.type === 'reprompt'
          ? SENT_BACK_WORDS
          : answer.type === 'discard'
            ? DISCARDED_WORDS
            : answer.type === 'dismiss'
              ? DISMISSED_WORDS
              : null
  }
}
