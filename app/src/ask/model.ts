// The ask box's state (ts-0203-xn; 0.11, The ask box; notes 47, 49, 50 and 52 of the board mock): what one ask has done
// so far, as one value changed only by `askReducer`. It holds no React type, so a test needs no browser. The box shows
// the latest ask; the chip an ask left on the Tasks page finds its ask here by the chip's id (`runOfChip`).
//
// Every word of the agent's (its closing message, a tool's name and path) is cut and cleaned here; the closing message
// keeps its lines, as the chip draws it as markdown (ts-0234-md). Every line is written by Collide from what the window
// answered or what the stream said, never copied from a reply.
import type { AgentEventOutput, AskOutcomeOutput } from '../owner/generated.ts'
import { countOf } from '../lib/format.ts'
import { cleanLines, cleanText } from '../ui/validate.ts'

export type AskPhase = 'idle' | 'run' | 'done' | 'failed'

/** The box an ask was started from: the Ask box in the top bar, or Describe what to show in the filter bar. */
export type AskKind = 'ask' | 'describe'

/** What a line of the box is: a call Collide answered, a read the agent made, or a call that changed the screen. */
export type LineKind = 'call' | 'read' | 'change'

export interface AskLine {
  /** Seconds since the ask started. */
  readonly s: number
  readonly text: string
  readonly kind: LineKind
}

/** One ask, as the window knows it. Times are ms since the epoch, as the window's clock gives them. */
export interface AskRun {
  readonly id: string
  /** The person's words. For a Describe ask this is not the preamble Collide wrote before them (`describe.ts`). */
  readonly request: string
  readonly kind: AskKind
  /** The id of the agent entry that made it, as `ask.agent` names it. */
  readonly agentId: string
  /** The model the entry names, or an empty string. */
  readonly model: string
  /** How the box names the agent: `claude-haiku (Claude Code, haiku)`. */
  readonly agent: string
  readonly startedAt: number
  readonly endedAt: number | null
  readonly lines: readonly AskLine[]
  /** Calls of Collide's own tools the window answered. */
  readonly calls: number
  /** Calls of the agent's own Read (Claude) or `read` (ACP): the files it opened. */
  readonly reads: number
  /** Calls of the agent's own Grep and Glob (Claude) or `search` (ACP): what it looked for. */
  readonly searches: number
  /** The chips this ask left on the screen, by id. */
  readonly changes: readonly string[]
  /** Seconds from the start to the first call, and to the first chip, or null before one. */
  readonly firstCallS: number | null
  readonly chipS: number | null
  /** The message being said now, kept while its chunks join, until a tool call ends it. */
  readonly said: string
  /** Whether the last event was a chunk of a message, so the next chunk joins it. */
  readonly saying: boolean
  /** The agent's closing words so far: the last assistant message, cut and cleaned. */
  readonly words: string
  /** What the ask cost, in words, once it ended. */
  readonly cost: string | null
  /**
   * The daemon withholds the untrusted bodies from this ask's agent because it is red and the person acknowledged it
   * (0.7, The probe for confinement): it can write and run commands, and the box says so while the ask runs.
   */
  readonly withheld: boolean
}

/**
 * What the box knows of whether its agent is confined (ts-0210-mz), read with the agent. `red` is a last test that
 * showed it can write or run commands. `confined` is a green test, or a Claude entry never tested, whose pinned line
 * has no write or command tool. `unchecked` is any other entry never tested: its own settings decide, and no test has
 * looked. `unknown` is a usage that could not be read. Only `confined` lets the box say the agent cannot write or run
 * commands. `acknowledgedOn` is the date the person acknowledged it, as `YYYY-MM-DD`, or null.
 */
export interface Standing {
  readonly agent: string
  readonly confinement: 'confined' | 'unchecked' | 'red' | 'unknown'
  readonly acknowledgedOn: string | null
}

export interface AskState {
  /** The box is open. */
  readonly open: boolean
  /** A failure happened while the box was shut: the button carries a red dot until the box is opened (note 52). */
  readonly unread: boolean
  /** How the box names the agent `ask.agent` picks, once it is read. */
  readonly agent: string | null
  /** Whether that agent is confined, once it is read; null until then. */
  readonly standing: Standing | null
  readonly phase: AskPhase
  /** The box the latest ask was started from, which shows its failure. */
  readonly kind: AskKind
  /** Why the latest ask failed, in plain words. Null unless `phase` is `failed`. */
  readonly fail: string | null
  /** The ask that failed, when it got as far as starting. A refusal before launch has none. */
  readonly failedRun: string | null
  /** The last request typed, which the box shows again. */
  readonly request: string
  /** Every ask since the window opened, the latest last. */
  readonly runs: readonly AskRun[]
  /** The views a chip was saved as, by chip id. */
  readonly saved: Readonly<Record<string, string>>
}

export type AskAction =
  | { readonly type: 'ask/opened' }
  | { readonly type: 'ask/closed' }
  | { readonly type: 'ask/agent_read'; readonly agent: string; readonly standing?: Standing }
  | {
      readonly type: 'ask/started'
      readonly id: string
      readonly request: string
      readonly agentId: string
      readonly model: string
      readonly agent: string
      readonly at: number
      /** The box it came from; the Ask box when left out. */
      readonly kind?: AskKind
    }
  | {
      readonly type: 'ask/refused'
      readonly request: string
      readonly text: string
      readonly kind?: AskKind
    }
  | { readonly type: 'ask/withheld'; readonly id: string }
  | { readonly type: 'ask/event'; readonly id: string; readonly event: AgentEventOutput; readonly at: number }
  | {
      readonly type: 'ask/answered'
      readonly id: string
      readonly text: string
      readonly chip: string | null
      readonly at: number
    }
  | { readonly type: 'ask/ended'; readonly id: string; readonly outcome: AskOutcomeOutput; readonly at: number }
  | { readonly type: 'ask/window_closing'; readonly id: string; readonly at: number }
  | { readonly type: 'ask/view_saved'; readonly chip: string; readonly name: string }

/** The agent's closing words are cut at this many characters (the owner's choice, ts-0203-xn). */
export const MAX_WORDS = 600

/** The most a line of the box says of one call: a path, a pattern or a command, cut. */
const MAX_LINE = 120
/** The most of a failure's text that shows. */
const MAX_FAIL = 300
/** The most of one agent message kept while its chunks join, so a long one costs no memory. */
const MAX_KEPT = 4 * MAX_WORDS

export function initialAsk(): AskState {
  return {
    open: false,
    unread: false,
    agent: null,
    standing: null,
    phase: 'idle',
    kind: 'ask',
    fail: null,
    failedRun: null,
    request: '',
    runs: [],
    saved: {},
  }
}

/** The ask that left a chip, or null for a chip a client outside the window made. */
export function runOfChip(state: AskState, chipId: string): AskRun | null {
  return state.runs.find((run) => run.changes.includes(chipId)) ?? null
}

export const callsWords = (n: number) => countOf(n, 'tool call')

const moneyWords = (money: { readonly amount: number; readonly currency: string }) =>
  money.currency === 'USD' ? `$${money.amount}` : `${money.amount} ${money.currency}`

/** The plain text of an ask that ended without a change, or null when it ended well. */
export function failureWords(outcome: AskOutcomeOutput, run: AskRun): string | null {
  const end = outcome.end
  switch (end.type) {
    case 'finished':
      return run.changes.length > 0
        ? null
        : `the agent finished without changing the screen (${callsWords(run.calls)}, none changed anything)`
    case 'cancelled':
      return 'cancelled'
    case 'timed_out':
      return `timed out after ${end.after_s} s`
    case 'stopped_at_budget':
      return `stopped at the ${moneyWords(end.budget)} budget`
    case 'failed':
      return cleanText(end.text, MAX_FAIL) || 'agent error: the agent failed and gave no reason'
    case 'lost':
      return 'the ask was lost; ask again'
  }
}

/** What an ask cost, in words. A figure that is not exact is "at least", as the Agents page says (0.13). */
function costWords(outcome: AskOutcomeOutput): string {
  if (outcome.cost.type === 'not_reported') return 'cost not reported'
  const amount = `$${outcome.cost.cost.amount.toFixed(3)}`
  return outcome.quality === 'exact' ? amount : `at least ${amount}`
}

const secondsBetween = (from: number, to: number) => Math.round((to - from) / 100) / 10

/** What a read of the agent's own says: its tool and the path, pattern or command it was given. */
function readLine(tool: string | null | undefined, kind: string, input: unknown): string {
  const given = input !== null && typeof input === 'object' ? (input as Record<string, unknown>) : {}
  const detail = [given.file_path, given.path, given.pattern, given.command].find((each) => typeof each === 'string')
  const name = cleanText(tool ?? kind, 40)
  return cleanText(detail === undefined ? name : `${name} ${String(detail)}`, MAX_LINE)
}

function updated(state: AskState, id: string, change: (run: AskRun) => AskRun): AskState {
  return { ...state, runs: state.runs.map((run) => (run.id === id ? change(run) : run)) }
}

/** The ask is the latest one and is still running: a stream event or a call after its end is not added. */
const running = (state: AskState, id: string) => state.phase === 'run' && state.runs.at(-1)?.id === id

/** The ask is over: the box closes when it went well, and a failure keeps it open or leaves a red dot (note 52). */
function over(state: AskState, fail: string | null): AskState {
  if (fail === null) return { ...state, phase: 'done', fail: null, failedRun: null, open: false, unread: false }
  const started = state.phase === 'run' ? (state.runs.at(-1)?.id ?? null) : null
  // A Describe ask's failure is said in the filter bar, so it raises no dot on the Ask button.
  return { ...state, phase: 'failed', fail, failedRun: started, unread: !state.open && state.kind === 'ask' }
}

/** The closing words, cleaned with their lines kept (they are markdown) and cut at `MAX_WORDS`, with "…" if cut. */
function closingWords(said: string): string {
  const words = cleanLines(said, MAX_WORDS)
  return Array.from(cleanLines(said, Infinity)).length > MAX_WORDS ? `${words}…` : words
}

function afterEvent(run: AskRun, event: AgentEventOutput, at: number): AskRun {
  switch (event.type) {
    case 'message': {
      const said = (run.saying ? run.said + event.text : event.text).slice(0, MAX_KEPT)
      return { ...run, said, saying: true, words: closingWords(said) }
    }
    case 'tool_call': {
      if (event.kind !== 'read' && event.kind !== 'search') return { ...run, saying: false }
      const line: AskLine = {
        s: secondsBetween(run.startedAt, at),
        text: readLine(event.tool, event.kind, event.input),
        kind: 'read',
      }
      const reads = run.reads + (event.kind === 'read' ? 1 : 0)
      const searches = run.searches + (event.kind === 'search' ? 1 : 0)
      return { ...run, reads, searches, saying: false, lines: [...run.lines, line] }
    }
    default:
      return run
  }
}

function afterAnswer(run: AskRun, action: Extract<AskAction, { type: 'ask/answered' }>): AskRun {
  const s = secondsBetween(run.startedAt, action.at)
  const changed = action.chip !== null
  const line: AskLine = { s, text: cleanText(action.text, MAX_LINE), kind: changed ? 'change' : 'call' }
  return {
    ...run,
    saying: false,
    lines: [...run.lines, line],
    calls: run.calls + 1,
    changes: changed ? [...run.changes, action.chip] : run.changes,
    firstCallS: run.firstCallS ?? s,
    chipS: run.chipS ?? (changed ? s : null),
  }
}

export function askReducer(state: AskState, action: AskAction): AskState {
  switch (action.type) {
    case 'ask/opened':
      return { ...state, open: true, unread: false }
    case 'ask/closed':
      return { ...state, open: false }
    case 'ask/agent_read':
      return { ...state, agent: action.agent, standing: action.standing ?? state.standing }
    case 'ask/started': {
      const run: AskRun = {
        id: action.id,
        request: action.request,
        kind: action.kind ?? 'ask',
        agentId: action.agentId,
        model: action.model,
        agent: action.agent,
        startedAt: action.at,
        endedAt: null,
        lines: [],
        calls: 0,
        reads: 0,
        searches: 0,
        changes: [],
        firstCallS: null,
        chipS: null,
        said: '',
        saying: false,
        words: '',
        cost: null,
        withheld: false,
      }
      return {
        ...state,
        phase: 'run',
        kind: action.kind ?? 'ask',
        fail: null,
        failedRun: null,
        unread: false,
        request: action.request,
        agent: action.agent,
        runs: [...state.runs, run],
      }
    }
    case 'ask/refused':
      return over(
        { ...state, request: action.request, kind: action.kind ?? 'ask' },
        cleanText(action.text, MAX_FAIL) || 'the ask was refused',
      )
    case 'ask/withheld':
      return updated(state, action.id, (run) => ({ ...run, withheld: true }))
    case 'ask/event':
      return running(state, action.id)
        ? updated(state, action.id, (run) => afterEvent(run, action.event, action.at))
        : state
    case 'ask/answered':
      return running(state, action.id) ? updated(state, action.id, (run) => afterAnswer(run, action)) : state
    case 'ask/ended': {
      const run = state.runs.at(-1)
      if (run === undefined || run.id !== action.id) return state
      const cost = costWords(action.outcome)
      const closed = updated(state, action.id, (each) => ({ ...each, endedAt: each.endedAt ?? action.at, cost }))
      // The window's own text for a cancel it sent stays: the daemon's `cancelled` has no reason in it.
      return state.phase === 'run' ? over(closed, failureWords(action.outcome, run)) : closed
    }
    case 'ask/window_closing':
      return running(state, action.id)
        ? over(
            updated(state, action.id, (run) => ({ ...run, endedAt: action.at })),
            'cancelled: the window was closed or reloaded',
          )
        : state
    case 'ask/view_saved':
      return { ...state, saved: { ...state.saved, [action.chip]: action.name } }
  }
}
