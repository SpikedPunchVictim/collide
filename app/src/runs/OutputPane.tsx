// The output pane of a run (0.11, Agent output): one phase's stream, opened at its newest page, followed as it grows
// and paged back on request. All of it is untrusted text and is drawn as text: no markup, no links, no terminal codes.
import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { Callout } from '@/components/callout'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { OutputEntry, RunSummary } from '../components/types.ts'
import type { CallRef } from './Breakdown.tsx'
import { CONNECTION_EVENT, type OwnerClient, toOwnerError } from '../owner/index.ts'
import { atEnd, emptyOutput, grouped, hasOlder, reduceOutput, shownText } from './output.ts'

/** The most entries one `run.output` page holds. */
const PAGE = 200

export function OutputPane({
  owner,
  run,
  focus = null,
}: {
  readonly owner: OwnerClient
  readonly run: RunSummary
  /** A tool call to show, from the time breakdown. A new object asks again. */
  readonly focus?: CallRef | null
}) {
  const names = [...new Set(run.phases.map((phase) => phase.name))]
  const [chosen, setChosen] = useState<string | null>(null)
  useEffect(() => {
    if (focus !== null) setChosen(focus.phase)
  }, [focus])
  const phase = chosen !== null && names.includes(chosen) ? chosen : names.at(-1)
  if (phase === undefined) return null
  return (
    <Card>
      <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
        <CardTitle className="text-sm">Output</CardTitle>
        {names.length > 1 ? (
          <div role="group" aria-label="Phase" className="flex flex-wrap gap-1">
            {names.map((name) => (
              <Button
                key={name}
                size="sm"
                variant={name === phase ? 'secondary' : 'ghost'}
                aria-pressed={name === phase}
                onClick={() => setChosen(name)}
              >
                {name}
              </Button>
            ))}
          </div>
        ) : null}
      </CardHeader>
      <CardContent>
        <PhaseOutput
          key={`${run.id}/${phase}`}
          owner={owner}
          run={run.id}
          phase={phase}
          callId={focus?.phase === phase ? focus.callId : null}
          focus={focus}
        />
      </CardContent>
    </Card>
  )
}

export function PhaseOutput({
  owner,
  run,
  phase,
  callId = null,
  focus = null,
  onShown,
}: {
  owner: OwnerClient
  run: string
  phase: string
  /** Told once, when the first page is drawn. */
  onShown?: () => void
  callId?: string | null
  focus?: CallRef | null
}) {
  const [state, dispatch] = useReducer(reduceOutput, emptyOutput)
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  /** Whether the list is scrolled to its end, so new output is loaded and scrolled to. */
  const [following, setFollowing] = useState(true)
  const list = useRef<HTMLOListElement>(null)
  const loading = useRef(false)
  /** A call was asked for, so the newest page is not what to open at. */
  const asked = useRef(callId !== null)
  /** The call still to be scrolled to. */
  const sought = useRef<string | null>(null)

  const load = useCallback(
    async (page: { from?: number; before?: number }) => {
      if (loading.current) return
      loading.current = true
      setBusy(true)
      try {
        const { entries } = await owner.rpc('run.output', { run, phase, ...page })
        dispatch({ type: 'page', entries })
        setProblem(null)
      } catch (failure) {
        setProblem(toOwnerError(failure).message)
      } finally {
        loading.current = false
        setBusy(false)
      }
    },
    [owner, run, phase],
  )
  const newest = useCallback(() => load({ before: Number.MAX_SAFE_INTEGER }), [load])
  const last = state.entries?.at(-1)?.index ?? -1

  useEffect(() => {
    let stop: (() => void) | null = null
    let gone = false
    void owner
      .subscribe((event) => {
        if (event.method === 'run.output' && event.params.run === run && event.params.phase === phase) {
          dispatch({ type: 'live', entry: event.params.entry })
        } else if (event.method === CONNECTION_EVENT && event.params.state === 'back') {
          // Notices sent while the connection was down are lost, so the newest page is read again.
          // A read that is under way is new enough, and a reset would leave its page alone on screen.
          if (loading.current) return
          dispatch({ type: 'reset' })
          void newest()
        }
      })
      .then((unsubscribe) => {
        if (gone) return unsubscribe()
        stop = unsubscribe
        // Read after the subscription, so no entry falls between the two.
        if (!asked.current) void newest()
      })
    return () => {
      gone = true
      stop?.()
    }
  }, [owner, run, phase, newest])

  // `run.output` pages by place, not by call, so the log is read from its start until the call is found.
  useEffect(() => {
    if (callId === null) return
    let gone = false
    asked.current = true
    setFollowing(false)
    void (async () => {
      let from = 0
      for (;;) {
        const { entries } = await owner.rpc('run.output', { run, phase, from })
        if (gone) return
        const found = entries.find((entry) => entry.event.type === 'tool_call' && entry.event.id === callId)
        if (found !== undefined) {
          const page = await owner.rpc('run.output', { run, phase, from: Math.max(0, found.index - 20) })
          if (gone) return
          sought.current = callId
          dispatch({ type: 'open', entries: page.entries, more: page.entries.length >= PAGE })
          setProblem(null)
          return
        }
        if (entries.length < PAGE) return setProblem('This call is not in the output of its phase.')
        from = entries.at(-1)!.index + 1
      }
    })().catch((failure) => {
      if (!gone) setProblem(toOwnerError(failure).message)
    })
    return () => {
      gone = true
    }
  }, [owner, run, phase, callId, focus])

  useEffect(() => {
    if (sought.current === null) return
    const row = list.current?.querySelector<HTMLElement>(`[data-call="${CSS.escape(sought.current)}"]`)
    if (row == null) return
    sought.current = null
    row.scrollIntoView({ block: 'center' })
    row.focus({ preventScroll: true })
  }, [state.entries])

  // A window short of the log's end, with its reader at the end, loads what is missing.
  const behind = state.entries !== null && !atEnd(state)
  useEffect(() => {
    if (behind && following && !busy && problem === null) void load({ from: last + 1 })
  }, [behind, following, busy, problem, last, load])

  // Before the paint: a scroll event between new lines and the scroll to them would read as the reader scrolling up.
  useLayoutEffect(() => {
    if (following && list.current !== null) list.current.scrollTop = list.current.scrollHeight
  }, [following, last])

  const drawn = state.entries !== null
  const shown = useRef(onShown)
  useLayoutEffect(() => {
    if (drawn) shown.current?.()
  }, [drawn])

  return (
    <div className="flex flex-col gap-2">
      {problem === null ? null : (
        <Callout tone="error" role="alert" className="p-3 text-sm">
          {problem}
        </Callout>
      )}
      {hasOlder(state) ? (
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => {
            setFollowing(false)
            void load({ before: state.entries![0]!.index })
          }}
        >
          Load older output
        </Button>
      ) : null}
      {state.entries?.length === 0 ? <p className="text-sm text-muted-foreground">No output yet.</p> : null}
      <ol
        ref={list}
        aria-label="Agent output"
        tabIndex={0}
        className="flex max-h-96 flex-col gap-1 overflow-y-auto font-mono text-xs"
        onScroll={(event) => {
          const at = event.currentTarget
          setFollowing(at.scrollHeight - at.scrollTop - at.clientHeight < 8)
        }}
      >
        {grouped(state.entries ?? []).map(({ quiet, entries }) => (
          <li
            key={entries[0]!.index}
            data-call={entries[0]!.event.type === 'tool_call' ? entries[0]!.event.id : undefined}
            tabIndex={entries[0]!.event.type === 'tool_call' ? -1 : undefined}
            className="whitespace-pre-wrap wrap-anywhere focus:bg-accent"
          >
            {quiet ? (
              <details className="text-muted-foreground">
                <summary>
                  {entries.length} status {entries.length === 1 ? 'line' : 'lines'}
                </summary>
                {entries.map((entry) => (
                  <div key={entry.index}>
                    <Entry entry={entry} />
                  </div>
                ))}
              </details>
            ) : (
              <Entry entry={entries[0]!} />
            )}
          </li>
        ))}
      </ol>
      {following ? null : (
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => {
            setFollowing(true)
            dispatch({ type: 'reset' })
            void newest()
          }}
        >
          Jump to the newest output
        </Button>
      )}
    </div>
  )
}

function Entry({ entry }: { readonly entry: OutputEntry }) {
  const { label, text } = described(entry.event)
  return (
    <>
      <span className="text-muted-foreground">{shownText(label)}</span>
      {text === '' ? null : ` ${shownText(text)}`}
      {entry.cut_bytes == null ? null : (
        <span className="text-muted-foreground">{` … ${entry.cut_bytes} more bytes not shown`}</span>
      )}
    </>
  )
}

function described(event: OutputEntry['event']): { label: string; text: string } {
  switch (event.type) {
    case 'user_message':
      return { label: 'You, read by the agent', text: event.text }
    case 'message':
      return { label: 'Agent', text: event.text }
    case 'final_report':
      return { label: 'Report', text: event.text }
    case 'tool_call': {
      const input = event.input == null ? '' : typeof event.input === 'string' ? event.input : JSON.stringify(event.input)
      return { label: event.tool ?? event.kind, text: input }
    }
    default: {
      const { type, ...rest } = event
      return { label: type.replaceAll('_', ' '), text: Object.keys(rest).length === 0 ? '' : JSON.stringify(rest) }
    }
  }
}
