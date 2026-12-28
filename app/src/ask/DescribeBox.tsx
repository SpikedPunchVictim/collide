// Describe what to show (ts-0206-nf; 0.11, Filter bar; notes 16 and 54 of the board mock): a box in the filter bar that
// starts an ask scoped to the Tasks page's view. The agent answers with `set_view`, so its words come back as the bar's
// own chips and the chip above the Tasks page; this box only says what is happening, and why nothing came of a request.
// It is a function of the ask's state, so a test renders it with no browser.
//
// The agent's closing words are drawn as markdown by `Markdown` (ts-0234-md), which makes no element of raw HTML and
// asks before a link opens. The rest of what the agent said (the text of a failure, a call's line) is drawn as text:
// React escapes it, and it is never read as markdown (0.9).
import { Callout } from '@/components/callout'
import { type FormEvent, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { KEPT_WORDS } from './AskBox.tsx'
import { Markdown } from '../markdown/Markdown.tsx'
import type { AskState } from './model.ts'
import { TryExamples } from './TryExamples.tsx'

/** The requests the box offers to try, as the mock words them. */
export const DESCRIBE_EXAMPLES: readonly string[] = [
  'open Stage 6 tasks waiting on something',
  'in review or done, about the daemon',
  'tracker items being worked on',
  'what did I break yesterday',
]

export interface DescribeBoxProps {
  readonly state: AskState
  readonly onDescribe: (words: string) => void
  readonly onCancel: () => void
}

export function DescribeBox({ state, onDescribe, onCancel }: DescribeBoxProps) {
  const [typed, setTyped] = useState('')
  // One ask runs at a time, wherever it was started from; its failure is shown where it was started.
  const busy = state.phase === 'run'
  const mine = state.kind === 'describe'
  const run = state.runs.at(-1) ?? null
  const failedRun = state.failedRun === null ? null : (state.runs.find((each) => each.id === state.failedRun) ?? null)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    onDescribe(typed)
  }
  // An example fills the input with its words first, so the box never shows the earlier request while this one runs.
  const describeExample = (example: string) => {
    setTyped(example)
    onDescribe(example)
  }
  return (
    <div className="flex flex-col gap-2">
      <form onSubmit={submit} className="flex flex-wrap items-center gap-2">
        <label htmlFor="describe-request" className="sr-only">
          Describe what to show
        </label>
        <Input
          id="describe-request"
          type="text"
          autoComplete="off"
          placeholder="Describe what to show, in your words"
          value={typed}
          disabled={busy}
          onChange={(event) => setTyped(event.target.value)}
          className="min-w-56 flex-1"
        />
        <Button type="submit" size="sm" disabled={busy}>
          Show the tasks
        </Button>
        <span className="text-xs text-muted-foreground">Uses your agent&apos;s plan or credit.</span>
        {busy || mine ? null : <TryExamples examples={DESCRIBE_EXAMPLES} onChoose={describeExample} />}
      </form>
      {busy && mine ? (
        <div role="status" className="flex items-center gap-2 text-sm">
          <span aria-hidden="true" className="size-2 animate-pulse rounded-full bg-c-active" />
          <span>{`Asking ${state.agent ?? run?.agentId ?? 'the agent'} to write this as a view…`}</span>
          <span className="flex-1" />
          <Button variant="outline" size="sm" onClick={onCancel}>
            Cancel
          </Button>
        </div>
      ) : null}
      {mine && state.phase === 'failed' && state.fail !== null ? (
        <Callout tone="warning" role="status" className="flex flex-col gap-1 px-2.5 py-1.5 text-sm">
          <div>
            <b>That did not turn into a view:</b> {state.fail}
            {failedRun !== null && failedRun.changes.length > 0 ? `. ${KEPT_WORDS}` : null}
          </div>
          {failedRun !== null && failedRun.words !== '' ? (
            <div>
              <Badge variant="outline" className="border-waiting/40 text-waiting">
                The agent&apos;s words, unverified
              </Badge>
              <Markdown text={failedRun.words} />
            </div>
          ) : null}
        </Callout>
      ) : null}
    </div>
  )
}
