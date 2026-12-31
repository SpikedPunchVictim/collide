// The state of the runs and of what waits, and its reducer (ts-0081-wm). It sits beside the calls that feed it, and the
// board UI's (`../ui/`) is its own. The reducer is plain functions over plain data, so its tests need no browser (0.15). What
// calls the owner is in `loop.ts`, which dispatches these actions.
import type {
  AgentVersions,
  BoardSummary,
  DiffResult,
  FilePatch,
  FoldedLine,
  Followed,
  FollowUp,
  FollowUpAnswer,
  GuardFacts,
  GuardMode,
  GuardRead,
  Presence,
  QueueItem,
  RunRecord,
  RunSummary,
} from './types.ts'
import { DEFAULT_BUDGET } from './budget.ts'
import { unkept } from './follow-ups.ts'
import type { SourceFacts } from './source-facts.ts'

export interface LoopState {
  /** True until the first load has finished. */
  readonly loading: boolean
  /** A load that failed, in words. It stays until a load works. */
  readonly problem: string | null
  /** Whether the daemon's event stream is up. While it is down the page may be behind. */
  readonly connection: 'live' | 'lost'
  /** When the last reload that worked was, in ms since the epoch, or null before one has (ts-0309-ga). */
  readonly readAt: number | null
  readonly boards: readonly BoardSummary[]
  /** The board a new prompt goes to. */
  readonly boardId: string | null
  /** Why the last folder was not opened, as Collide's own words. */
  readonly folderProblems: readonly string[]
  /** The `claude` entry of `daemon.agent_versions`, or null when the daemon gave none. */
  readonly versions: AgentVersions | null
  readonly followed: Followed | null
  /**
   * The "Stop at $" field as typed (ts-0235-bk): a new prompt and a send-back both take their cap from it. It is
   * text, so a half-typed amount is kept as it is.
   */
  readonly budget: string
  /** The mode the person chose for the next launch (ts-0246-ft), or null while they have not: the daemon's stands. */
  readonly guardChoice: GuardMode | null
  /** "Don't wait for me" (ts-0251-fc): `absent` when it is on. A new prompt and a send-back both take it from here. */
  readonly presence: Presence
  /** What the daemon says a launch on `boardId` would get, or null before it has answered or when it could not. */
  readonly guard: GuardRead | null
  readonly run: RunSummary | null
  /** Recent runs across the daemon, newest first (the Overview's list). */
  readonly runs: readonly RunSummary[]
  /** The record of the run on the card, or null when the daemon has none to give. */
  readonly record: RunRecord | null
  readonly items: readonly QueueItem[]
  /** What each source-check card says beyond its item, by item id (ts-0289-fe). Empty with no such card. */
  readonly sourceFacts: Readonly<Record<string, SourceFacts>>
  readonly diff: DiffResult | null
  /** Why the followed run's changes could not be read, when its Review item waits and they could not be. */
  readonly diffProblem: string | null
  /** What the run left for the person (ts-0240-fu), when its review waits. Empty when it left nothing. */
  readonly followUps: readonly FollowUp[]
  /** Why the follow-ups could not be read, when they could not. Accept then asks nothing about them. */
  readonly followUpsProblem: string | null
  /** Lines folded into the run's task's `## Success criteria` after the run started (0.10, Task flow). */
  readonly foldedAfterStart: readonly FoldedLine[]
  readonly picked: string | null
  readonly patch: FilePatch | null
  /** A start or an answer is on its way. */
  readonly sending: boolean
  /**
   * The daemon's reason for an answer it declined, or the failure of a call. The item stays. The words stay too,
   * through reloads and a change of run, until the person dismisses them or sends another answer.
   */
  readonly refusal: string | null
  /** The item the refusal is about: its card shows the words while it waits, and the page's banner after that. */
  readonly refusalItem: string | null
  /** The item whose answer is on its way. */
  readonly answering: string | null
  /** The item whose run is being opened, until its cards are read. */
  readonly opening: string | null
  /**
   * The daemon's refusal of a host answer or a Revoke (ts-0254-dc), shown in the card it came from (`item` is its id)
   * or, for a Revoke, under the hosts the run holds (`item` is null). It clears when the person acts again, when the
   * card leaves, and with a change of run. A failed call is not this: it shows in `refusal`.
   */
  readonly hostRefusal: { readonly item: string | null; readonly message: string } | null
  /** What the last answer did, in words. */
  readonly notice: string | null
  /**
   * A re-prompt went through. Its notice outlives the run change to the new run, until that run needs the person or
   * ends. `from` is the run that was sent back.
   */
  readonly sentBack: { readonly from: string | null } | null
  /** Discard was pressed once: the page asks again, and says what is deleted. */
  readonly confirmingDiscard: boolean
  /** Accept was pressed with a follow-up not kept: the page asks what to do with them before it sends anything. */
  readonly askingAccept: boolean
}

export function initialLoopState(): LoopState {
  return {
    loading: true,
    problem: null,
    connection: 'live',
    readAt: null,
    boards: [],
    boardId: null,
    folderProblems: [],
    versions: null,
    followed: null,
    budget: DEFAULT_BUDGET,
    guardChoice: null,
    presence: 'present',
    guard: null,
    run: null,
    runs: [],
    record: null,
    items: [],
    sourceFacts: {},
    diff: null,
    diffProblem: null,
    followUps: [],
    followUpsProblem: null,
    foldedAfterStart: [],
    picked: null,
    patch: null,
    sending: false,
    refusal: null,
    refusalItem: null,
    answering: null,
    opening: null,
    hostRefusal: null,
    notice: null,
    sentBack: null,
    confirmingDiscard: false,
    askingAccept: false,
  }
}

export type LoopAction =
  /** One reload of what the daemon holds. `boards` and `versions` are left out by a reload that does not ask. */
  | {
      type: 'synced'
      /** When the reload was, in ms since the epoch. Left out, the time of the last one stays. */
      at?: number
      boards?: readonly BoardSummary[]
      versions?: AgentVersions | null
      items: readonly QueueItem[]
      sourceFacts: Readonly<Record<string, SourceFacts>>
      followed: Followed | null
      run: RunSummary | null
      runs?: readonly RunSummary[]
      record: RunRecord | null
      diff: DiffResult | null
      diffProblem: string | null
      followUps: readonly FollowUp[]
      followUpsProblem: string | null
      foldedAfterStart?: readonly FoldedLine[]
    }
  | { type: 'sync_failed'; problem: string }
  | { type: 'connection'; state: 'live' | 'lost' }
  | { type: 'board_chosen'; id: string }
  | { type: 'board_opened'; board: BoardSummary }
  | { type: 'folder_refused'; problems: readonly string[] }
  | { type: 'budget_typed'; text: string }
  | { type: 'guard_chosen'; mode: GuardMode }
  | { type: 'presence_chosen'; presence: Presence }
  /**
   * The daemon's answer for a board and the mode it was asked with (`asked`, null when none), or null when it could not
   * give one. It is dropped if the window moved on to another board or another mode.
   */
  | { type: 'guard_read'; board: string; asked: GuardMode | null; facts: GuardFacts | null }
  | { type: 'sending'; item?: string }
  | { type: 'opening'; item: string }
  | { type: 'opened' }
  | { type: 'run_started'; followed: Followed; run?: RunSummary }
  | { type: 'refused'; message: string; item?: string }
  | { type: 'host_refused'; item: string | null; message: string }
  | { type: 'answered'; notice: string | null; sentBack: boolean }
  | { type: 'file_picked'; path: string | null }
  | { type: 'patch_loaded'; patch: FilePatch }
  | { type: 'discard_asked' }
  | { type: 'discard_kept' }
  | { type: 'accept_asked' }
  | { type: 'accept_cancelled' }
  | { type: 'follow_up_answered'; key: string; answer: FollowUpAnswer; path?: string | null }
  | { type: 'question_answered'; key: string; answer: string; path?: string | null }
  | { type: 'folded_after_start_read'; lines: readonly FoldedLine[] }
  | { type: 'refusal_dismissed' }

export function loopReducer(state: LoopState, action: LoopAction): LoopState {
  switch (action.type) {
    case 'synced':
      return synced(state, action)
    case 'sync_failed':
      return { ...state, loading: false, problem: action.problem }
    case 'connection':
      return { ...state, connection: action.state }
    case 'board_chosen':
      return { ...state, boardId: action.id, folderProblems: [] }
    case 'board_opened': {
      const known = state.boards.some((b) => b.id === action.board.id)
      const boards = known
        ? state.boards.map((b) => (b.id === action.board.id ? action.board : b))
        : [...state.boards, action.board]
      return { ...state, boards, boardId: action.board.id, folderProblems: [] }
    }
    case 'folder_refused':
      return { ...state, folderProblems: action.problems }
    case 'budget_typed':
      return { ...state, budget: action.text }
    case 'guard_chosen':
      return { ...state, guardChoice: action.mode }
    case 'presence_chosen':
      return { ...state, presence: action.presence }
    case 'guard_read':
      // An answer is for the board and the mode it was asked about: one that comes late for another is dropped.
      return action.board === state.boardId && action.asked === state.guardChoice
        ? {
            ...state,
            guard: action.facts === null ? null : { board: action.board, asked: action.asked, facts: action.facts },
          }
        : state
    case 'sending':
      return {
        ...state,
        sending: true,
        refusal: null,
        refusalItem: null,
        answering: action.item ?? null,
        hostRefusal: null,
        notice: null,
        sentBack: null,
        problem: null,
        confirmingDiscard: false,
        askingAccept: false,
      }
    case 'run_started':
      return { ...afterRunChange(state), followed: action.followed, run: action.run ?? null, sending: false }
    case 'refused':
      return {
        ...state,
        sending: false,
        answering: null,
        opening: null,
        refusal: action.message,
        refusalItem: action.item ?? null,
      }
    case 'opening':
      // Trying the same card again drops its own words; words about another card stay.
      return state.refusalItem === action.item
        ? { ...state, opening: action.item, refusal: null, refusalItem: null }
        : { ...state, opening: action.item }
    case 'opened':
      return { ...state, opening: null }
    case 'host_refused':
      return { ...state, sending: false, answering: null, hostRefusal: { item: action.item, message: action.message } }
    case 'answered':
      return {
        ...state,
        sending: false,
        answering: null,
        hostRefusal: null,
        notice: action.notice,
        sentBack: action.sentBack ? { from: state.run?.id ?? null } : null,
      }
    case 'file_picked':
      return { ...state, picked: action.path, patch: action.path === null ? null : state.patch }
    case 'patch_loaded':
      return state.picked === action.patch.path ? { ...state, patch: action.patch } : state
    case 'discard_asked':
      return { ...state, confirmingDiscard: true, askingAccept: false }
    case 'discard_kept':
      return { ...state, confirmingDiscard: false }
    case 'accept_asked':
      return { ...state, askingAccept: true, confirmingDiscard: false }
    case 'accept_cancelled':
      return { ...state, askingAccept: false }
    case 'follow_up_answered': {
      const followUps = state.followUps.map((each) => (each.key === action.key ? applyFollowUpAnswer(each, action) : each))
      return { ...state, followUps, askingAccept: state.askingAccept && unkept(followUps) > 0 }
    }
    case 'question_answered': {
      const followUps = state.followUps.map((each) =>
        each.key === action.key
          ? {
              ...each,
              status: 'resolved',
              category: 'done' as const,
              decision: action.answer,
              where: each.where === 'private' ? ('kept' as const) : each.where,
              ...(action.path === undefined ? {} : { path: action.path }),
            }
          : each,
      )
      return { ...state, followUps, askingAccept: state.askingAccept && unkept(followUps) > 0 }
    }
    case 'folded_after_start_read':
      return { ...state, foldedAfterStart: action.lines }
    case 'refusal_dismissed':
      return { ...state, refusal: null, refusalItem: null }
  }
}

/**
 * What belongs to one run, which another run does not share. A re-prompt's notice is kept: the new run is still
 * working. So are the words of a refusal: they say which run they are about, and the person dismisses them.
 */
function afterRunChange(state: LoopState): LoopState {
  return {
    ...state,
    run: null,
    record: null,
    diff: null,
    diffProblem: null,
    followUps: [],
    followUpsProblem: null,
    foldedAfterStart: [],
    picked: null,
    patch: null,
    notice: state.sentBack === null ? null : state.notice,
    hostRefusal: null,
    confirmingDiscard: false,
    askingAccept: false,
  }
}

/**
 * The board a window opens on (ts-0218-sc): the one the daemon says was opened or picked last, and the first listed
 * when none has a time, as in a store from before the daemon kept it. A board whose folder is gone counts like any
 * other.
 */
function openingBoard(boards: readonly BoardSummary[]): string | null {
  let latest: BoardSummary | undefined
  for (const each of boards) {
    if (each.last_opened_ms == null) continue
    if (latest === undefined || each.last_opened_ms > (latest.last_opened_ms ?? 0)) latest = each
  }
  return (latest ?? boards[0])?.id ?? null
}

function synced(state: LoopState, action: Extract<LoopAction, { type: 'synced' }>): LoopState {
  const boards = action.boards ?? state.boards
  const changed = action.followed?.run !== state.followed?.run
  const base = changed ? afterRunChange(state) : state
  const stillThere = base.boardId !== null && boards.some((b) => b.id === base.boardId)
  const followedBoard = changed ? (action.followed?.board ?? null) : null
  const boardId = followedBoard ?? (stillThere ? base.boardId : openingBoard(boards))
  const picked = action.diff?.files.some((f) => f.path === base.picked) ? base.picked : null
  const sentBackDone = reachedPerson(base.sentBack, action.items, action.run)
  return {
    ...base,
    loading: false,
    problem: null,
    readAt: action.at ?? base.readAt,
    boards,
    boardId,
    versions: action.versions === undefined ? base.versions : action.versions,
    items: action.items,
    sourceFacts: action.sourceFacts,
    // The words of a refusal belong to the card they came from, which has gone when the Queue no longer holds it.
    hostRefusal: cardStays(base.hostRefusal, action.items) ? base.hostRefusal : null,
    followed: action.followed,
    run: action.run,
    runs: action.runs ?? base.runs,
    record: action.record,
    diff: action.diff,
    diffProblem: action.diffProblem,
    followUps: action.followUps,
    followUpsProblem: action.followUpsProblem,
    foldedAfterStart: action.foldedAfterStart ?? base.foldedAfterStart,
    picked,
    patch: picked === null ? null : base.patch,
    // A reload that leaves the run as it was leaves what the person was told about it.
    confirmingDiscard: base.confirmingDiscard && reviewWaits(action.items, action.run),
    askingAccept: base.askingAccept && reviewWaits(action.items, action.run) && unkept(action.followUps) > 0,
    notice: sentBackDone ? null : base.notice,
    sentBack: sentBackDone ? null : base.sentBack,
  }
}

/** Whether a refusal still has its place: a Revoke's is under the hosts, and a card's needs its card. */
function cardStays(refusal: LoopState['hostRefusal'], items: readonly QueueItem[]): boolean {
  return refusal === null || refusal.item === null || items.some((i) => i.id === refusal.item)
}

/**
 * Whether the run a re-prompt started has reached a state that needs the person, or has ended. The run sent back does
 * not count.
 */
function reachedPerson(
  sentBack: LoopState['sentBack'],
  items: readonly QueueItem[],
  run: RunSummary | null,
): boolean {
  if (sentBack === null || run === null || run.id === sentBack.from) return false
  if (run.state.state === 'ended') return true
  return items.some((i) => (i.kind === 'review' || i.kind === 'permission') && i.run === run.id)
}

/** Whether a review item waits on the run, which is what a question about discarding is about. */
function reviewWaits(items: readonly QueueItem[], run: RunSummary | null): boolean {
  return items.some((i) => i.kind === 'review' && i.run === run?.id)
}

/** Updates one follow-up in state after a Keep, Fold, Carry or Dismiss succeeded. */
function applyFollowUpAnswer(
  each: FollowUp,
  action: Extract<LoopAction, { type: 'follow_up_answered' }>,
): FollowUp {
  const { answer } = action
  switch (answer.kind) {
    case 'keep':
    case 'carry':
      return {
        ...each,
        where: 'kept',
        ...(action.path === undefined ? {} : { path: action.path }),
      }
    case 'fold': {
      const target = answer.into.trim()
      return {
        ...each,
        status: 'dropped',
        category: 'dropped',
        foldedInto: target,
        reason: `folded into ${target}`,
      }
    }
    case 'dismiss': {
      const trimmed = answer.reason?.trim() ?? ''
      return {
        ...each,
        status: 'dropped',
        category: 'dropped',
        reason: trimmed === '' ? null : trimmed,
      }
    }
  }
}
