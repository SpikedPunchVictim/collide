// The Optimize… dialog (ts-0448-az, ts-0449-mg; 0.11; notes 24, 27 and 28).
// Asks the board's Claude agent (read-only, no write tools, no Bash) for checked options to speed up a breakdown row.
// Lets the person Schedule picked options as private tasks or Discuss the answer in Comms.
// "No spend cap" and "No time limit" reset to off every time this dialog mounts/opens.
// Bake-off is intentionally absent until Stage 15.
import { useEffect, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import type { SavedCommsSession } from '../comms/kept.ts'
import { useAskToOpen } from '../markdown/ExternalLinks.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type { BreakdownRow } from './breakdown.ts'
import {
  type OptimizeAnswer,
  type OptimizeOutcome,
  type OptimizePhase,
  type OptimizeStarted,
  buildOptimizeCommsSession,
  buildOptimizeFacts,
  buildOptimizeTaskInput,
  checkOptimizeAnswer,
  initialOptimizeForm,
  initialOptimizePhase,
  moneyLabel,
  optimizeCapWords,
  optimizeCostWords,
  optimizeDurationWords,
  optimizeOptionKeys,
  optimizeTimeWords,
  resolveScheduleEpic,
  safeSourceUrl,
  sourceLabel,
} from './optimize.ts'
import { shownText } from './output.ts'

export interface OptimizeDiscussNote {
  readonly purpose: string
  readonly body: string
}

export interface OptimizeDialogProps {
  readonly owner: OwnerClient
  readonly board: string
  readonly run: string
  readonly phase: string | null
  readonly row: BreakdownRow
  /** Task keys belonging to the run, used to resolve the epic and `raisedBy` when scheduling. */
  readonly runTaskKeys?: readonly string[]
  /** Opens a named Comms session with pre-filled notes from this Optimize answer. */
  readonly onDiscussOptimize?: (session: SavedCommsSession, note: OptimizeDiscussNote) => void
  readonly onClose: () => void
}

export function OptimizeDialog({
  owner,
  board,
  run,
  phase,
  row,
  runTaskKeys = [],
  onDiscussOptimize,
  onClose,
}: OptimizeDialogProps) {
  const [state, setState] = useState<OptimizePhase>(initialOptimizePhase)
  const [pickedIds, setPickedIds] = useState<ReadonlySet<string>>(() => new Set())
  const [scheduledIds, setScheduledIds] = useState<ReadonlySet<string>>(() => new Set())
  const [scheduling, setScheduling] = useState(false)
  const [scheduleNotice, setScheduleNotice] = useState<string | null>(null)
  const [scheduleError, setScheduleError] = useState<string | null>(null)
  const phaseRef = useRef<OptimizePhase>(state)
  phaseRef.current = state
  // Buffer outcomes that arrive while run.optimize is still awaiting its RPC response.
  const earlyOutcomes = useRef<Map<string, OptimizeOutcome>>(new Map())
  const mountedRef = useRef(true)
  const activeRequestRef = useRef(0)

  const resetPicks = () => {
    setPickedIds(new Set())
    setScheduledIds(new Set())
    setScheduling(false)
    setScheduleNotice(null)
    setScheduleError(null)
  }

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      activeRequestRef.current += 1
    }
  }, [])

  useEffect(() => {
    // Always reset the two lift checkboxes and any picks when opened for a new step/run.
    activeRequestRef.current += 1
    earlyOutcomes.current.clear()
    const next = initialOptimizePhase()
    phaseRef.current = next
    setState(next)
    resetPicks()
  }, [board, run, phase, row.name])

  useEffect(() => {
    let gone = false
    let stop: (() => void) | null = null
    void owner
      .subscribe((event) => {
        if (event.method !== 'run.optimize_done') return
        const outcome = event.params
        if (phaseRef.current.kind === 'starting') {
          earlyOutcomes.current.set(outcome.optimize_id, outcome)
          return
        }
        setState((current) => {
          if (current.kind !== 'running' || current.started.optimize_id !== outcome.optimize_id) {
            return current
          }
          return { kind: 'done', outcome, started: current.started }
        })
      })
      .then((unsubscribe) => {
        if (gone) unsubscribe()
        else stop = unsubscribe
      })
    return () => {
      gone = true
      earlyOutcomes.current.clear()
      stop?.()
    }
  }, [owner])

  const start = async () => {
    if (state.kind !== 'form') return
    const form = state.form
    const requestId = ++activeRequestRef.current
    earlyOutcomes.current.clear()
    resetPicks()
    const starting: OptimizePhase = { kind: 'starting', form }
    phaseRef.current = starting
    setState(starting)
    try {
      const started = await owner.rpc('run.optimize', {
        board,
        run,
        ...(phase === null ? {} : { phase }),
        step: row.name,
        ...(row.tool === null ? {} : { tool: row.tool }),
        no_spend_cap: form.noSpendCap,
        no_time_limit: form.noTimeLimit,
        web_search: form.webSearch,
      })
      if (!mountedRef.current || activeRequestRef.current !== requestId) {
        void owner.rpc('run.optimize_cancel', { optimize_id: started.optimize_id }).catch(() => {})
        return
      }
      const buffered = earlyOutcomes.current.get(started.optimize_id)
      earlyOutcomes.current.delete(started.optimize_id)
      const next: OptimizePhase =
        buffered !== undefined ? { kind: 'done', outcome: buffered, started } : { kind: 'running', started }
      phaseRef.current = next
      setState(next)
    } catch (failure) {
      if (!mountedRef.current || activeRequestRef.current !== requestId) {
        return
      }
      earlyOutcomes.current.clear()
      const next: OptimizePhase = { kind: 'form', form, error: toOwnerError(failure).message }
      phaseRef.current = next
      setState(next)
    }
  }

  const cancel = async () => {
    const current = phaseRef.current
    if (current.kind === 'starting') {
      activeRequestRef.current += 1
      earlyOutcomes.current.clear()
      onClose()
      return
    }
    if (current.kind !== 'running') {
      onClose()
      return
    }
    const id = current.started.optimize_id
    activeRequestRef.current += 1
    try {
      await owner.rpc('run.optimize_cancel', { optimize_id: id })
    } catch {
      // Closing anyway; the daemon treats missing ids as already ended.
    }
    onClose()
  }

  const reopen = () => {
    activeRequestRef.current += 1
    earlyOutcomes.current.clear()
    const next: OptimizePhase = { kind: 'form', form: initialOptimizeForm(), error: null }
    phaseRef.current = next
    setState(next)
    resetPicks()
  }

  const validDone: {
    readonly outcome: OptimizeOutcome
    readonly started: OptimizeStarted | null
    readonly answer: OptimizeAnswer
  } | null =
    state.kind === 'done' && state.outcome.end.type === 'finished'
      ? (() => {
          const checked = checkOptimizeAnswer(state.outcome.end.answer)
          return checked.ok ? { outcome: state.outcome, started: state.started, answer: checked.answer } : null
        })()
      : null

  const togglePick = (id: string) => {
    setPickedIds((current) => {
      const next = new Set(current)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const pickedOptions = (() => {
    if (validDone === null) return []
    const keys = optimizeOptionKeys(validDone.answer.options)
    return validDone.answer.options
      .map((option, index) => ({ option, id: keys[index]! }))
      .filter(({ id }) => pickedIds.has(id) && !scheduledIds.has(id))
  })()

  const schedule = async () => {
    if (validDone === null || pickedOptions.length === 0 || scheduling) return
    const { outcome, started, answer } = validDone
    const requestId = activeRequestRef.current
    setScheduling(true)
    setScheduleNotice(null)
    setScheduleError(null)
    try {
      const list = await owner.rpc('task.list', { board })
      if (!mountedRef.current || activeRequestRef.current !== requestId) return
      const epic = resolveScheduleEpic(list.tasks, runTaskKeys)
      if (epic === null) {
        setScheduleError('No epic found on this board to file scheduled tasks into.')
        setScheduling(false)
        return
      }
      const facts = buildOptimizeFacts(started, outcome)
      const filed: string[] = []
      const queuedCount = { value: 0 }
      const succeeded = new Set<string>()
      const failures: string[] = []
      for (const { id, option } of pickedOptions) {
        try {
          const params = buildOptimizeTaskInput({
            board,
            run,
            phase,
            step: row.name,
            facts,
            epic,
            runTaskKeys,
            outcome,
            answer,
            option,
          })
          const res = await owner.rpc('task.create', params)
          if (res.result?.outcome === 'ok') {
            filed.push(res.result.task.key)
            succeeded.add(id)
          } else if (res.queued != null) {
            queuedCount.value += 1
            succeeded.add(id)
          } else {
            const msg =
              res.result?.outcome === 'refused'
                ? res.result.message
                : 'the task was not created'
            failures.push(`${option.title}: ${msg}`)
          }
        } catch (failure) {
          failures.push(`${option.title}: ${toOwnerError(failure).message}`)
        }
      }
      if (!mountedRef.current || activeRequestRef.current !== requestId) return
      if (succeeded.size > 0) {
        setScheduledIds((current) => {
          const next = new Set(current)
          for (const id of succeeded) next.add(id)
          return next
        })
        setPickedIds((current) => {
          const next = new Set(current)
          for (const id of succeeded) next.delete(id)
          return next
        })
      }
      const parts: string[] = []
      if (filed.length > 0) {
        parts.push(
          `Filed ${filed.length} task${filed.length === 1 ? '' : 's'} in private (${epic}): ${filed.join(', ')}.`,
        )
      }
      if (queuedCount.value > 0) {
        parts.push(
          `Queued ${queuedCount.value} task${queuedCount.value === 1 ? '' : 's'} for private (${epic}) while the checkout is busy.`,
        )
      }
      if (parts.length > 0) setScheduleNotice(parts.join(' '))
      if (failures.length > 0) setScheduleError(failures.join('; '))
    } catch (failure) {
      if (!mountedRef.current || activeRequestRef.current !== requestId) return
      setScheduleError(toOwnerError(failure).message)
    } finally {
      if (mountedRef.current && activeRequestRef.current === requestId) {
        setScheduling(false)
      }
    }
  }

  const discuss = () => {
    if (validDone === null || onDiscussOptimize === undefined) return
    const { outcome, started, answer } = validDone
    const facts = buildOptimizeFacts(started, outcome)
    const { session, note } = buildOptimizeCommsSession({
      run,
      phase,
      step: row.name,
      facts,
      outcome,
      answer,
      pickedIds,
    })
    onDiscussOptimize(session, note)
    onClose()
  }

  const scheduleLabel =
    pickedOptions.length > 1 ? `Schedule ${pickedOptions.length} as tasks` : 'Schedule as a task'

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`Optimize ${row.name}`}
      className="fixed inset-0 z-50 flex items-center justify-center bg-overlay p-4"
    >
      <Card className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden">
        <CardHeader className="border-b">
          <CardTitle className="text-base">
            {state.kind === 'running' || state.kind === 'starting'
              ? `Researching ${shownText(row.name)}`
              : `Optimize ${shownText(row.name)}`}
          </CardTitle>
        </CardHeader>
        <CardContent className="flex flex-col gap-3 overflow-y-auto py-4 text-sm">
          {state.kind === 'form' || state.kind === 'starting' ? (
            <>
              <p className="text-muted-foreground">
                {`From ${run}, ${phase === null ? 'whole run' : `${phase} phase`}. A read-only agent inspects the timings, the workflow step, and the repo's build/test settings. It has no write tool and no Bash, changes nothing, and starts no run.`}
              </p>
              <div className="flex flex-col gap-2 rounded-md border p-3">
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={state.form.noSpendCap}
                    disabled={state.kind === 'starting'}
                    onChange={(event) => {
                      const noSpendCap = event.target.checked
                      setState((current) =>
                        current.kind === 'form' ? { ...current, form: { ...current.form, noSpendCap } } : current,
                      )
                    }}
                  />
                  <span>No spend cap</span>
                </label>
                {state.form.noSpendCap ? (
                  <p className="pl-6 text-xs text-muted-foreground">
                    {"The repo's budget still applies, if it sets one."}
                  </p>
                ) : null}
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={state.form.noTimeLimit}
                    disabled={state.kind === 'starting'}
                    onChange={(event) => {
                      const noTimeLimit = event.target.checked
                      setState((current) =>
                        current.kind === 'form' ? { ...current, form: { ...current.form, noTimeLimit } } : current,
                      )
                    }}
                  />
                  <span>No time limit</span>
                </label>
                {state.form.noTimeLimit ? (
                  <p className="pl-6 text-xs text-muted-foreground">
                    It runs until it is done, or until you stop it.
                  </p>
                ) : null}
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={state.form.webSearch}
                    disabled={state.kind === 'starting'}
                    onChange={(event) => {
                      const webSearch = event.target.checked
                      setState((current) =>
                        current.kind === 'form' ? { ...current, form: { ...current.form, webSearch } } : current,
                      )
                    }}
                  />
                  <span>Let it search the web</span>
                </label>
              </div>
              <p className="text-xs text-muted-foreground">
                {`${optimizeCapWords(state.form.noSpendCap, null)} · ${optimizeTimeWords(state.form.noTimeLimit)}`}
              </p>
              {state.kind === 'form' && state.error !== null ? (
                <p role="alert" className="text-sm text-destructive">
                  {state.error}
                </p>
              ) : null}
            </>
          ) : null}

          {state.kind === 'running' ? (
            <div className="flex flex-col gap-2">
              <p className="text-muted-foreground">
                {state.started.budget_usd == null
                  ? 'No spend cap'
                  : state.started.budget_from_repo
                    ? `Repo budget ${moneyLabel(state.started.budget_usd)}`
                    : `Cap ${moneyLabel(state.started.budget_usd)}`}
                {' · '}
                {state.started.timeout_s == null ? 'no time limit' : `${state.started.timeout_s} s limit`}
                {' · '}
                {state.started.agent}
                {state.started.model ? ` (${state.started.model})` : ''}
              </p>
              <p className="text-xs text-muted-foreground">{state.started.facts}</p>
            </div>
          ) : null}

          {state.kind === 'done' ? (
            <>
              <OptimizeResult
                outcome={state.outcome}
                pickedIds={pickedIds}
                scheduledIds={scheduledIds}
                scheduling={scheduling}
                onTogglePick={togglePick}
              />
              {scheduleNotice !== null ? (
                <p role="status" className="text-xs text-foreground">
                  {scheduleNotice}
                </p>
              ) : null}
              {scheduleError !== null ? (
                <p role="alert" className="text-xs text-destructive">
                  {scheduleError}
                </p>
              ) : null}
            </>
          ) : null}
        </CardContent>
        <CardFooter className="flex-wrap justify-end gap-2 border-t">
          {state.kind === 'form' || state.kind === 'starting' ? (
            <>
              <Button variant="outline" onClick={() => void cancel()}>
                Cancel
              </Button>
              <Button disabled={state.kind === 'starting'} onClick={() => void start()}>
                Start research
              </Button>
            </>
          ) : null}
          {state.kind === 'running' ? (
            <Button variant="outline" onClick={() => void cancel()}>
              Stop the research
            </Button>
          ) : null}
          {state.kind === 'done' ? (
            <>
              <Button variant="outline" onClick={reopen} disabled={scheduling}>
                Run again
              </Button>
              {validDone !== null && onDiscussOptimize !== undefined ? (
                <Button variant="outline" onClick={discuss} disabled={scheduling}>
                  Discuss in Comms
                </Button>
              ) : null}
              {validDone !== null && validDone.answer.options.length > 0 ? (
                <Button
                  disabled={pickedOptions.length === 0 || scheduling}
                  onClick={() => void schedule()}
                >
                  {scheduling ? 'Scheduling…' : scheduleLabel}
                </Button>
              ) : null}
              <Button variant={validDone !== null && validDone.answer.options.length > 0 ? 'outline' : 'default'} onClick={onClose}>
                Close
              </Button>
            </>
          ) : null}
        </CardFooter>
      </Card>
    </div>
  )
}

function OptimizeResult({
  outcome,
  pickedIds,
  scheduledIds,
  scheduling,
  onTogglePick,
}: {
  readonly outcome: OptimizeOutcome
  readonly pickedIds: ReadonlySet<string>
  readonly scheduledIds: ReadonlySet<string>
  readonly scheduling: boolean
  readonly onTogglePick: (id: string) => void
}) {
  const ask = useAskToOpen()
  const meta = `${optimizeDurationWords(outcome.duration_ms)} · ${optimizeCostWords(outcome.cost)} · ${outcome.files_read} files read · ${outcome.web_searches} web searches`
  const { end } = outcome
  if (end.type === 'stopped_at_budget') {
    const scope = outcome.budget_from_repo ? "the repo's budget" : 'its spend cap'
    return (
      <div className="flex flex-col gap-2">
        <p role="alert" className="font-medium text-destructive">
          {`Stopped at ${scope} of ${moneyLabel(end.budget.amount, end.budget.currency)}.`}
        </p>
        <p className="text-xs text-muted-foreground">{meta}</p>
      </div>
    )
  }
  if (end.type === 'timed_out') {
    return (
      <div className="flex flex-col gap-2">
        <p role="alert" className="font-medium text-destructive">
          {`Timed out after ${end.after_s} s.`}
        </p>
        <p className="text-xs text-muted-foreground">{meta}</p>
      </div>
    )
  }
  if (end.type === 'cancelled') {
    return (
      <div className="flex flex-col gap-2">
        <p className="font-medium">Research cancelled.</p>
        <p className="text-xs text-muted-foreground">{meta}</p>
      </div>
    )
  }
  if (end.type === 'failed') {
    return (
      <div className="flex flex-col gap-2">
        <p role="alert" className="font-medium text-destructive">
          {shownText(end.text)}
        </p>
        <p className="text-xs text-muted-foreground">{meta}</p>
      </div>
    )
  }
  if (end.type === 'invalid_answer') {
    return (
      <div className="flex flex-col gap-2">
        <p role="alert" className="font-medium text-destructive">
          The agent&apos;s answer did not fit the expected shape.
        </p>
        <p className="text-xs text-destructive">{shownText(end.problem)}</p>
        <pre className="max-h-60 overflow-auto rounded-md bg-muted p-2 text-xs whitespace-pre-wrap">
          {shownText(end.raw_text || '(empty reply)')}
        </pre>
        <p className="text-xs text-muted-foreground">{meta}</p>
      </div>
    )
  }
  const checked = checkOptimizeAnswer(end.answer)
  if (!checked.ok) {
    return (
      <div className="flex flex-col gap-2">
        <p role="alert" className="font-medium text-destructive">
          The agent&apos;s answer did not fit the expected shape.
        </p>
        <p className="text-xs text-destructive">{shownText(checked.problem)}</p>
        <pre className="max-h-60 overflow-auto rounded-md bg-muted p-2 text-xs whitespace-pre-wrap">
          {JSON.stringify(end.answer, null, 2)}
        </pre>
        <p className="text-xs text-muted-foreground">{meta}</p>
      </div>
    )
  }
  const { answer } = checked
  const keys = optimizeOptionKeys(answer.options)
  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-muted-foreground">{meta}</p>
      {answer.summary ? <p>{shownText(answer.summary)}</p> : null}
      {answer.options.length === 0 ? (
        <p className="text-muted-foreground">No faster options were reported.</p>
      ) : (
        <>
          <p className="text-xs text-muted-foreground">
            Pick one or more to schedule each as a private task, or discuss all of it in Comms.
          </p>
          <ul aria-label="Optimize options" className="flex flex-col gap-2">
            {answer.options.map((option, index) => {
              const id = keys[index]!
              const scheduled = scheduledIds.has(id)
              const picked = pickedIds.has(id)
              return (
                <li key={id} className="flex flex-col gap-1.5 rounded-md border p-3">
                  <div className="flex items-center justify-between gap-2">
                    <label className="flex cursor-pointer items-center gap-2 font-medium">
                      <input
                        type="checkbox"
                        checked={picked}
                        disabled={scheduling || scheduled}
                        onChange={() => onTogglePick(id)}
                      />
                      <span>{`${index + 1}. ${shownText(option.title)}`}</span>
                    </label>
                    {scheduled ? <Badge variant="secondary">Scheduled</Badge> : null}
                  </div>
                  <p>{shownText(option.how)}</p>
                  <div className="flex flex-wrap gap-1.5 text-xs">
                    <Badge variant="secondary">{`Saves ${shownText(option.saving)}`}</Badge>
                    <Badge variant="outline">{`Effort: ${shownText(option.effort)}`}</Badge>
                    <Badge variant="outline">{`Risk: ${shownText(option.risk)}`}</Badge>
                  </div>
                  {option.sources.length > 0 ? (
                    <p className="text-xs text-muted-foreground">
                      Sources:{' '}
                      {option.sources.map((src, sidx) => {
                        const safe = safeSourceUrl(src)
                        return (
                          <span key={`${id}-s-${sidx}`}>
                            {sidx > 0 ? ', ' : ''}
                            {safe !== null ? (
                              <button
                                type="button"
                                title={safe}
                                className="underline underline-offset-2"
                                onClick={() => ask(safe)}
                              >
                                {sourceLabel(src)}
                              </button>
                            ) : (
                              <code>{shownText(src)}</code>
                            )}
                          </span>
                        )
                      })}
                    </p>
                  ) : null}
                </li>
              )
            })}
          </ul>
        </>
      )}
      {answer.sources && answer.sources.length > 0 ? (
        <p className="text-xs text-muted-foreground">
          All sources:{' '}
          {answer.sources.map((src, sidx) => {
            const safe = safeSourceUrl(src)
            return (
              <span key={`all-s-${sidx}`}>
                {sidx > 0 ? ', ' : ''}
                {safe !== null ? (
                  <button
                    type="button"
                    title={safe}
                    className="underline underline-offset-2"
                    onClick={() => ask(safe)}
                  >
                    {sourceLabel(src)}
                  </button>
                ) : (
                  <code>{shownText(src)}</code>
                )}
              </span>
            )
          })}
        </p>
      ) : null}
    </div>
  )
}
