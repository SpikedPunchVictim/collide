// Where a run's time went in tool calls (0.11, Tool-call time breakdown; notes 25 and 26): the filters and their CEL,
// a table by tool, and a timeline with a bar for each call. A bar asks the output pane for its call.
import { useCallback, useEffect, useState } from 'react'
import { ListState } from '@/components/list-state'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/utils'
import { fieldTime, secondWords } from '../lib/format.ts'
import { CONNECTION_EVENT, type OwnerClient, toOwnerError } from '../owner/index.ts'
import {
  type BreakdownRow,
  type CallFilters,
  type Calls,
  NO_FILTERS,
  breakdownRows,
  callCel,
  callParams,
  durationWords,
  timeline,
  toolName,
} from './breakdown.ts'
import type { SavedCommsSession } from '../comms/kept.ts'
import { OptimizeDialog, type OptimizeDiscussNote } from './OptimizeDialog.tsx'
import { shownText } from './output.ts'

export type BreakdownPart = 'timeline' | 'calls'

export interface CallRef {
  readonly phase: string
  readonly callId: string
}

/** How long to gather a live run's notices before the calls are read again. */
const REREAD_MS = 1000

interface Read {
  readonly all: Calls
  readonly shown: Calls
}

export function Breakdown({
  owner,
  board,
  run,
  runTaskKeys,
  phase,
  part,
  onOpenCall,
  onDiscussOptimize,
}: {
  readonly owner: OwnerClient
  /** The board this run belongs to, used to launch Optimize… against the board's Claude entry. */
  readonly board?: string | null | undefined
  readonly run: string
  /** Task keys belonging to the run, used when scheduling Optimize options. */
  readonly runTaskKeys?: readonly string[] | undefined
  /** The one phase shown, or null for the whole run. */
  readonly phase: string | null
  /** One half alone: the bars over time, or the table with its filters. Both when absent. */
  readonly part?: BreakdownPart | undefined
  readonly onOpenCall: (call: CallRef) => void
  /** Opens a Comms session named for the step, run, and phase with the Optimize notes pre-filled. */
  readonly onDiscussOptimize?: ((session: SavedCommsSession, note: OptimizeDiscussNote) => void) | undefined
}) {
  const [filters, setFilters] = useState<CallFilters>(NO_FILTERS)
  const [read, setRead] = useState<Read | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [changes, setChanges] = useState(0)
  const [optimizeRow, setOptimizeRow] = useState<BreakdownRow | null>(null)
  const reread = useCallback(() => setChanges((count) => count + 1), [])

  useEffect(() => {
    let gone = false
    let timer: ReturnType<typeof setTimeout> | null = null
    let stop: (() => void) | null = null
    void owner
      .subscribe((event) => {
        const back = event.method === CONNECTION_EVENT && event.params.state === 'back'
        const called =
          event.method === 'run.output' &&
          event.params.run === run &&
          ['tool_call', 'tool_result_size', 'tool_refused'].includes(event.params.entry.event.type)
        if ((back || called) && timer === null) {
          timer = setTimeout(() => {
            timer = null
            reread()
          }, REREAD_MS)
        }
      })
      .then((unsubscribe) => {
        if (gone) unsubscribe()
        else stop = unsubscribe
      })
    return () => {
      gone = true
      if (timer !== null) clearTimeout(timer)
      stop?.()
    }
  }, [owner, run, reread])

  useEffect(() => {
    let gone = false
    void Promise.all([
      owner.rpc('run.calls', callParams(run, phase, NO_FILTERS)),
      owner.rpc('run.calls', callParams(run, phase, filters)),
    ]).then(
      ([all, shown]) => {
        if (gone) return
        setRead({ all, shown })
        setProblem(null)
      },
      (failure) => {
        if (!gone) setProblem(toOwnerError(failure).message)
      },
    )
    return () => {
      gone = true
    }
  }, [owner, run, phase, filters, changes])

  return (
    <Card role="region" aria-label="Time breakdown">
      <CardHeader>
        <CardTitle className="text-sm">{phase === null ? 'Where the time went' : `Where the time went: ${phase}`}</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        {problem === null ? null : (
          <ListState kind="error" title="The tool calls could not be read." reason={problem} onRetry={reread} />
        )}
        {read === null ? (
          problem === null ? <ListState kind="loading" label="Loading the tool calls" /> : null
        ) : read.all.calls.length === 0 ? (
          <ListState kind="empty" title="No timed tool calls" hint="They show here as the agent makes them. Runs from before Collide timed calls have none." />
        ) : (
          <BreakdownView
            all={read.all}
            shown={read.shown}
            phase={phase}
            part={part}
            filters={filters}
            onFilters={setFilters}
            onOpenCall={onOpenCall}
            onOptimize={board ? (row) => setOptimizeRow(row) : undefined}
          />
        )}
      </CardContent>
      {optimizeRow !== null && board ? (
        <OptimizeDialog
          key={`${run}/${phase ?? ''}/${optimizeRow.name}`}
          owner={owner}
          board={board}
          run={run}
          phase={phase}
          row={optimizeRow}
          runTaskKeys={runTaskKeys}
          onDiscussOptimize={onDiscussOptimize}
          onClose={() => setOptimizeRow(null)}
        />
      ) : null}
    </Card>
  )
}

export function BreakdownView({
  all,
  shown,
  phase,
  part,
  filters,
  onFilters,
  onOpenCall,
  onOptimize,
}: {
  readonly all: Calls
  readonly shown: Calls
  readonly phase: string | null
  readonly part?: BreakdownPart | undefined
  readonly filters: CallFilters
  readonly onFilters: (filters: CallFilters) => void
  readonly onOpenCall: (call: CallRef) => void
  readonly onOptimize?: ((row: BreakdownRow) => void) | undefined
}) {
  const rows = breakdownRows(shown.calls)
  const lines = timeline(all, shown.calls)
  const tools = [...new Set(all.calls.flatMap((call) => (call.tool == null ? [] : [call.tool])))].sort()
  const cel = callCel(phase, filters)
  const time = (value: string) => (value === '' ? null : new Date(value).getTime())
  const clear = Object.values(filters).some((value) => value !== null) ? (
    <Button size="sm" variant="ghost" onClick={() => onFilters(NO_FILTERS)}>
      Clear filters
    </Button>
  ) : null
  return (
    <>
      {part === 'timeline' ? (
        // The filters hold over both views, so the timeline says so when it leaves calls out.
        clear === null ? null : (
          <div className="flex items-center gap-2 text-xs">
            The filters set in Tool calls also apply here.
            {clear}
          </div>
        )
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3 text-xs">
            <label className="flex flex-col gap-1">
              Tool
              <NativeSelect
                value={filters.tool ?? ''}
                onChange={(event) => onFilters({ ...filters, tool: event.target.value || null })}
              >
                <option value="">All tools</option>
                {tools.map((tool) => (
                  <option key={tool} value={tool}>
                    {tool}
                  </option>
                ))}
              </NativeSelect>
            </label>
            <label className="flex flex-col gap-1">
              At least (seconds)
              <Input
                type="number"
                min="0"
                step="any"
                className="w-28"
                value={filters.minMs === null ? '' : filters.minMs / 1000}
                onChange={(event) => {
                  const seconds = event.target.valueAsNumber
                  onFilters({ ...filters, minMs: seconds >= 0 ? Math.round(seconds * 1000) : null })
                }}
              />
            </label>
            {(['fromMs', 'toMs'] as const).map((edge) => (
              <label key={edge} className="flex flex-col gap-1">
                {edge === 'fromMs' ? 'Window from' : 'Window to'}
                <Input
                  type="datetime-local"
                  step="1"
                  value={filters[edge] === null ? '' : fieldTime(filters[edge])}
                  onChange={(event) => onFilters({ ...filters, [edge]: time(event.target.value) })}
                />
              </label>
            ))}
            {clear}
          </div>
          <code aria-label="Filter as CEL" className="block rounded-md bg-muted px-2.5 py-1.5 text-xs whitespace-pre-wrap">
            {cel ?? 'No filter: every call shows.'}
          </code>
        </>
      )}
      <p className="text-xs text-muted-foreground">
        {`${shown.calls.length} of ${all.calls.length} calls. Sum of calls ${durationWords(shown.summed_ms)}, with a call running ${durationWords(shown.wall_ms)}.`}
        {shown.untimed > 0 ? ` ${shown.untimed} with no reported end.` : ''}
      </p>
      {shown.calls.length === 0 ? (
        <p className="text-sm">No call matches the filter.</p>
      ) : (
        <>
          {part === 'timeline' ? null : (
            <div className="overflow-x-auto">
              <table aria-label="Time by tool" className="w-full text-left text-xs tabular-nums">
                <thead className="text-muted-foreground">
                  <tr>
                    {[
                      'Tool',
                      ...(phase === null ? ['Phases'] : []),
                      'Calls',
                      'Total',
                      'Share',
                      'Median',
                      'Max',
                      'Errors',
                      ...(onOptimize === undefined ? [] : ['']),
                    ].map((heading, idx) => (
                      <th key={`${heading}-${idx}`} scope="col" className="py-1 pr-3 font-medium">
                        {heading}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {rows.map((row) => (
                    <tr key={row.name} className="border-t">
                      <th scope="row" className="py-1 pr-3 font-normal">
                        {row.tool === null ? (
                          row.name
                        ) : (
                          <button
                            type="button"
                            className="underline-offset-2 hover:underline"
                            aria-pressed={filters.tool === row.tool}
                            onClick={() => onFilters({ ...filters, tool: filters.tool === row.tool ? null : row.tool })}
                          >
                            {shownText(row.name)}
                          </button>
                        )}
                      </th>
                      {phase === null ? <td className="pr-3">{row.phases.join(', ')}</td> : null}
                      <td className="pr-3">{row.calls}</td>
                      <td className="pr-3">{durationWords(row.totalMs)}</td>
                      <td className="pr-3">{`${Math.round(row.share * 100)}%`}</td>
                      <td className="pr-3">{durationWords(row.medianMs)}</td>
                      <td className="pr-3">{durationWords(row.maxMs)}</td>
                      <td className={cn('pr-3', row.errors > 0 && 'text-destructive')}>{row.errors}</td>
                      {onOptimize === undefined ? null : (
                        <td className="py-1 text-right">
                          <Button
                            size="sm"
                            variant="outline"
                            aria-label={`Optimize ${row.name}`}
                            onClick={() => onOptimize(row)}
                          >
                            Optimize…
                          </Button>
                        </td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {part === 'calls' ? null : (
            <div aria-label="Timeline" role="group" className="flex flex-col gap-1 text-xs">
              {phase === null && lines.marks.length > 0 ? (
                <div className="flex gap-2">
                  <span className="w-24 shrink-0" />
                  <div className="relative h-4 flex-1">
                    {lines.marks.map((mark) => (
                      <span
                        key={mark.phase}
                        className="absolute top-0 border-l pl-1 text-muted-foreground"
                        style={{ left: `${mark.left}%` }}
                      >
                        {mark.phase}
                      </span>
                    ))}
                  </div>
                </div>
              ) : null}
              {lines.rows.map((line) => (
                <div key={line.tool} className="flex items-center gap-2">
                  <span className="w-24 shrink-0 truncate">{shownText(line.tool)}</span>
                  <div className="relative h-5 flex-1 rounded-sm bg-muted">
                    {line.bars.map((bar) => (
                      <Tooltip key={`${bar.call.phase}/${bar.call.call_id}`}>
                        <TooltipTrigger asChild>
                          <button
                            type="button"
                            data-failed={bar.failed || undefined}
                            aria-label={shownText(bar.words.join('. '))}
                            className={cn(
                              'absolute inset-y-0.5 min-w-1.5 rounded-sm text-2xs leading-4',
                              bar.failed ? 'bg-destructive text-background' : 'bg-foreground/50',
                            )}
                            style={{ left: `min(${bar.left}%, 100% - 0.375rem)`, width: `${bar.width}%` }}
                            onClick={() => onOpenCall({ phase: bar.call.phase, callId: bar.call.call_id })}
                          >
                            {bar.failed ? '✕' : null}
                          </button>
                        </TooltipTrigger>
                        <TooltipContent className="whitespace-pre-wrap">{shownText(bar.words.join('\n'))}</TooltipContent>
                      </Tooltip>
                    ))}
                  </div>
                </div>
              ))}
              <div className="flex justify-between pl-26 text-muted-foreground">
                <span>{secondWords(lines.startMs)}</span>
                <span>{secondWords(lines.endMs)}</span>
              </div>
            </div>
          )}
        </>
      )}
    </>
  )
}
