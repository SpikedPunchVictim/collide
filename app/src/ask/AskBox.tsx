// The ask box (ts-0203-xn; 0.11, The ask box; notes 47, 52 and 54 of the board mock): a request, one line for each
// call the agent made, Cancel while it runs, and the plain text of a failure with the agent's closing words. It is a
// function of the ask's state, so a test renders it with no browser. The agent is the one `ask.agent` names, with no
// picker here.
//
// The agent's closing words are drawn as markdown by `Markdown` (ts-0234-md), which makes no element of raw HTML and
// asks before a link opens. The rest of what the agent said (the text of a failure, a call's line) is drawn as text:
// React escapes it, and it is never read as markdown (0.9).
import { Callout } from '@/components/callout'
import { type FormEvent, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/utils'
import { dayWords } from '../lib/format.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import type { AskState } from './model.ts'
import { TryExamples } from './TryExamples.tsx'

/** The requests the box offers to try, as the mock words them. */
export const EXAMPLES: readonly string[] = [
  'tasks that would change the same files',
  'what should I work on next?',
  'which tasks touch settings?',
  'only Stage 5, grouped by status',
  "summarise yesterday's runs",
]

export interface AskBoxProps {
  readonly state: AskState
  readonly onAsk: (request: string) => void
  readonly onCancel: () => void
  /** Opens Settings on its Agents tab, where a red agent is acknowledged. */
  readonly onOpenAgents: () => void
  /** The clock, in ms, that a day is told against. With none, the window's own. */
  readonly now?: number
}

/**
 * The standing warning (ts-0210-mz; the mock's words). It shows while the ask agent's last test was red and the person
 * acknowledged it, and while a withheld ask runs. The day is shown when the box knows it: the daemon's answer to
 * `ask.start` does not carry one. The agent's id is plain text.
 */
export const confinedWords = (agentId: string, acknowledgedOn: string | null, now: number) =>
  `${agentId} is not confined: its own settings let it write and run commands. ` +
  `You acknowledged this${acknowledgedOn === null ? '' : ` ${dayWords(acknowledgedOn, now)}`}.`

/** An agent whose last test was red and that nobody acknowledged: `ask.start` refuses it. */
export const unacknowledgedWords = (agentId: string) =>
  `${agentId} is not confined: its own settings let it write and run commands. Acknowledge it in Agents before you ask.`

/** When the usage could not be read: the box does not say the agent is confined. */
export const unknownWords = (agentId: string) => `Collide could not check whether ${agentId} is confined.`

/**
 * What the box says the agent can do: that it cannot write or run commands only for an agent read as confined, and
 * for one no test has looked at that its own settings decide. Nothing before the read, and nothing beside a warning.
 */
function claimOf(state: AskState, warning: Warning | null): string | null {
  if (warning !== null || state.standing === null) return null
  if (state.standing.confinement === 'confined') {
    return " It can read and search this board's folder; it cannot write or run commands."
  }
  if (state.standing.confinement === 'unchecked') {
    return ' Its own settings decide what it can do without asking: Test shows it.'
  }
  return null
}

/**
 * The warning the box shows now: a red agent or a withheld run is warned of, once. `agents` says whether the Agents
 * page can fix what the words say; it cannot for a usage that could not be read.
 */
interface Warning {
  readonly words: string
  readonly agents: boolean
}

function warningOf(state: AskState, now: number): Warning | null {
  const { standing } = state
  const run = state.runs.at(-1) ?? null
  if (state.phase === 'run' && run !== null && run.withheld) {
    const known = standing !== null && standing.agent === run.agentId ? standing.acknowledgedOn : null
    return { words: confinedWords(run.agentId, known, now), agents: true }
  }
  if (standing === null || standing.confinement === 'confined' || standing.confinement === 'unchecked') return null
  if (standing.confinement === 'unknown') return { words: unknownWords(standing.agent), agents: false }
  const words =
    standing.acknowledgedOn === null
      ? unacknowledgedWords(standing.agent)
      : confinedWords(standing.agent, standing.acknowledgedOn, now)
  return { words, agents: true }
}

/**
 * The warning and the way to Agents (ts-0286-mn; note 52 of the board mock). A function of its props, with no hook,
 * so a test calls it and clicks the button in the tree it returns.
 */
export function ConfinementWarning({ words, onOpenAgents }: { words: string; onOpenAgents: () => void }) {
  return (
    <Callout
      tone="error"
      role="note"
      aria-label="Whether this agent is confined"
      className="flex items-center gap-2 px-2.5 py-1.5 text-sm"
    >
      <b className="grow">{words}</b>
      <Button variant="outline" size="sm" onClick={onOpenAgents}>
        Open the agents…
      </Button>
    </Callout>
  )
}

/** What the daemon cannot say for a failure after a change: the change is still on the Tasks page. */
export const KEPT_WORDS = 'The change it made before this keeps its chip and its Undo.'

export function AskBox({ state, onAsk, onCancel, onOpenAgents, now = Date.now() }: AskBoxProps) {
  // A Describe ask's words and failure belong to the filter bar's box.
  const mine = state.kind === 'ask'
  const [typed, setTyped] = useState(mine ? state.request : '')
  const run = state.runs.at(-1) ?? null
  const running = state.phase === 'run'
  const warning = warningOf(state, now)
  const failedRun = state.failedRun === null ? null : (state.runs.find((each) => each.id === state.failedRun) ?? null)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    onAsk(typed)
  }
  // An example fills the input with its words first, so the box never shows the earlier request while this one runs.
  const askExample = (example: string) => {
    setTyped(example)
    onAsk(example)
  }
  return (
    <div role="dialog" aria-label="Ask an agent" className="flex w-[34rem] max-w-full flex-col gap-2.5 p-2.5">
      <h3 className="text-sm font-semibold">Ask</h3>
      <form onSubmit={submit} className="flex items-center gap-2">
        <label htmlFor="ask-request" className="sr-only">
          Ask
        </label>
        <Input
          id="ask-request"
          type="text"
          autoComplete="off"
          placeholder="Ask for groups, marks or a view of this board"
          value={typed}
          disabled={running}
          onChange={(event) => setTyped(event.target.value)}
        />
        <Button type="submit" size="sm" disabled={running}>
          Ask the agent
        </Button>
        {running ? null : <TryExamples examples={EXAMPLES} onChoose={askExample} />}
      </form>
      <p className="text-sm text-muted-foreground">
        {state.agent === null ? 'The agent the settings name' : state.agent}.
        {claimOf(state, warning)}{' '}
        It changes only what this window shows, and each ask starts fresh and uses your agent&apos;s plan or credit.
      </p>
      {warning === null ? null : warning.agents ? (
        <ConfinementWarning words={warning.words} onOpenAgents={onOpenAgents} />
      ) : (
        <Callout tone="error" role="note" aria-label="Whether this agent is confined" className="px-2.5 py-1.5 text-sm">
          <b>{warning.words}</b>
        </Callout>
      )}
      {run === null || run.lines.length === 0 || (state.phase === 'failed' && failedRun === null) ? null : (
        <ol aria-label="What the agent did" className="flex flex-col gap-0.5 text-sm">
          {run.lines.map((line, index) => (
            <li key={index} data-kind={line.kind} className="flex gap-2">
              <span className="w-12 shrink-0 text-right font-mono text-xs text-muted-foreground">
                {`${line.s.toFixed(1)} s`}
              </span>
              <span className={cn(line.kind === 'change' && 'font-medium')}>{line.text}</span>
            </li>
          ))}
        </ol>
      )}
      {running ? (
        <div className="flex items-center gap-2 text-sm">
          <span aria-hidden="true" className="size-2 animate-pulse rounded-full bg-c-active" />
          <span>{`${run?.agentId ?? 'the agent'} is working`}</span>
          <span className="flex-1" />
          <Button variant="outline" size="sm" onClick={onCancel}>
            Cancel
          </Button>
        </div>
      ) : null}
      {mine && state.phase === 'failed' && state.fail !== null ? (
        <>
          <Callout tone="error" role="status" className="px-2.5 py-1.5 text-sm">
            <b>{state.fail}</b>
            {failedRun !== null && failedRun.changes.length > 0 ? `. ${KEPT_WORDS}` : null}
          </Callout>
          {failedRun !== null && failedRun.words !== '' ? (
            <div className="text-sm">
              <Badge variant="outline" className="border-waiting/40 text-waiting">
                The agent&apos;s words, unverified
              </Badge>
              <Markdown text={failedRun.words} />
            </div>
          ) : null}
        </>
      ) : null}
      <p className="text-xs text-muted-foreground">Describe what to show, on the Tasks page, only writes filters.</p>
    </div>
  )
}
