// What a step of a track opens to (0.11, Drill-down): the gate verdicts, the commands with how they ended, the report
// and the run's diff. The transcript is the output pane, behind the page's toggle. The diff's collapsed folders and
// lock files are the daemon's, drawn by the drawer's own list.
import { useEffect, useRef, useState } from 'react'
import { ListState } from '../components/list-state.tsx'
import type { PhaseSummary } from '../components/types.ts'
import { DiffLines } from '../drawer/DiffLines.tsx'
import { patchLines } from '../drawer/diff.ts'
import { Files } from '../drawer/Changes.tsx'
import type { DiffResult } from '../loop/types.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import type { OwnerClient } from '../owner/index.ts'
import type { RunCallsResultOutput } from '../owner/generated.ts'
import { callParams, NO_FILTERS } from './breakdown.ts'
import { segmentLabel } from './track.ts'
import { type PhaseCostSummary, summarizePhaseCost, summarizeRecordedCalls } from './usage.ts'

export type Command = RunCallsResultOutput['calls'][number]

export interface PhaseDigestProps {
  readonly phase: PhaseSummary
  /** Null while the calls are read. */
  readonly commands: readonly Command[] | null
  readonly report: string | null
  /** Null while the diff is read. */
  readonly diff: DiffResult | null
  readonly problem: string | null
  /** Optional recorded cost summary from `run.record` calls (ts-0442-er). */
  readonly runCost?: PhaseCostSummary | null
  readonly onOpenFile: (path: string) => void
}

const RESULT_WORDS = { ok: 'Passed', failed: 'Failed', refused: 'Refused' } as const

export function PhaseDigest({ phase, commands, report, diff, problem, runCost = null, onOpenFile }: PhaseDigestProps) {
  const gates = Object.entries(phase.gate_results ?? {})
  const wallMs =
    phase.started_ms != null && phase.ended_ms != null
      ? Math.max(0, phase.ended_ms - phase.started_ms)
      : null
  const baseCost = summarizePhaseCost({
    inputTokens: null,
    outputTokens: null,
    cacheReadTokens: null,
    costUsd: phase.spend_usd ?? null,
    // Keep model/active time unknown until model-only spans are passed; never conflate with wall time.
    activeMs: null,
    waitMs: null,
    cpuMs: null,
    peakMemoryBytes: null,
    workspaceBytes: null,
  })
  // Preserve known `phase.spend_usd` if `run.record` calls lack a USD cost; label run-wide metrics explicitly.
  const cost =
    runCost === null
      ? baseCost
      : {
          ...runCost,
          costLabel: runCost.costLabel.startsWith('unknown') ? baseCost.costLabel : runCost.costLabel,
        }
  const memLabel =
    cost.peakMemoryBytes === null
      ? 'unknown'
      : `${(cost.peakMemoryBytes / 1_048_576).toFixed(1)} MB`
  return (
    <section aria-label="Phase digest" className="flex flex-col gap-3 rounded-lg border bg-card p-3 text-sm">
      <h3 className="font-semibold">{segmentLabel(phase.name, phase.round)}</h3>
      {runCost === null ? null : (
        <p className="text-xs text-muted-foreground">
          Cost, tokens, cache hit, active, and wait show run totals (all phases).
        </p>
      )}
      <dl aria-label="Phase cost" className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
        <div>
          <dt className="inline font-medium">Cost: </dt>
          <dd className="inline">{cost.costLabel}</dd>
        </div>
        <div>
          <dt className="inline font-medium">Tokens: </dt>
          <dd className="inline">{cost.totalTokens === null ? 'unknown' : cost.totalTokens}</dd>
        </div>
        <div>
          <dt className="inline font-medium">Cache hit: </dt>
          <dd className="inline">
            {cost.cacheHitRate === null ? 'unknown' : `${Math.round(cost.cacheHitRate * 100)}%`}
          </dd>
        </div>
        <div>
          <dt className="inline font-medium">Phase wall: </dt>
          <dd className="inline">{wallMs === null ? 'unknown' : `${Math.round(wallMs / 1000)}s`}</dd>
        </div>
        <div>
          <dt className="inline font-medium">Active: </dt>
          <dd className="inline">
            {cost.activeMs === null ? 'unknown' : `${Math.round(cost.activeMs / 1000)}s`}
          </dd>
        </div>
        <div>
          <dt className="inline font-medium">Wait: </dt>
          <dd className="inline">
            {cost.waitMs === null ? 'unknown' : `${Math.round(cost.waitMs / 1000)}s`}
          </dd>
        </div>
        <div>
          <dt className="inline font-medium">Memory peak: </dt>
          <dd className="inline">{memLabel}</dd>
        </div>
      </dl>
      {problem === null ? null : <ListState kind="error" title="Some of this could not be read." reason={problem} />}
      {gates.length === 0 ? null : (
        <ul aria-label="Gate verdicts">
          {gates.map(([gate, verdict]) => (
            <li key={gate}>
              {gate}: {verdict}
            </li>
          ))}
        </ul>
      )}
      <div>
        <h4 className="text-xs font-medium text-muted-foreground">Commands</h4>
        {commands === null ? (
          <p className="text-muted-foreground">Reading…</p>
        ) : commands.length === 0 ? (
          <p className="text-muted-foreground">No commands yet.</p>
        ) : (
          <ul className="max-h-48 overflow-auto">
            {commands.map((call) => (
              <li key={call.call_id} className="flex items-baseline gap-2">
                <code className="min-w-0 flex-1 truncate font-mono text-xs" title={call.command ?? undefined}>
                  {call.command}
                </code>
                <span className={call.result === 'failed' ? 'text-destructive' : 'text-muted-foreground'}>
                  {call.result == null ? 'No result yet' : RESULT_WORDS[call.result]}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>
      <div>
        <h4 className="text-xs font-medium text-muted-foreground">Report</h4>
        {report === null ? <p className="text-muted-foreground">No report yet.</p> : <Markdown text={report} />}
      </div>
      <div>
        <h4 className="text-xs font-medium text-muted-foreground">What the run changed</h4>
        {diff === null ? (
          <p className="text-muted-foreground">{problem === null ? 'Reading…' : 'Not read.'}</p>
        ) : diff.files.length === 0 && diff.collapsed.length === 0 && diff.more === 0 ? (
          <p className="text-muted-foreground">No files changed.</p>
        ) : (
          <Files
            files={diff.files}
            collapsed={diff.collapsed}
            more={diff.more}
            onOpen={(file) => onOpenFile(file.path)}
          />
        )}
      </div>
    </section>
  )
}

export interface PhasePanelProps {
  readonly owner: OwnerClient
  readonly run: string
  readonly phase: PhaseSummary
  readonly report: string | null
  /** When the page last read the daemon: a new value reads the phase again. */
  readonly stamp: number | null
}

export function PhasePanel({ owner, run, phase, report, stamp }: PhasePanelProps) {
  const [commands, setCommands] = useState<readonly Command[] | null>(null)
  const [diff, setDiff] = useState<DiffResult | null>(null)
  const [runCost, setRunCost] = useState<PhaseCostSummary | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [patch, setPatch] = useState<NonNullable<DiffResult['patch']> | null>(null)
  const prevTargetRef = useRef<string>('')
  const patchReqRef = useRef(0)

  useEffect(() => () => {
    patchReqRef.current += 1
  }, [])

  useEffect(() => {
    let gone = false
    const target = `${run}\0${phase.name}`
    if (prevTargetRef.current !== target) {
      prevTargetRef.current = target
      setCommands(null)
      setDiff(null)
      setRunCost(null)
      setPatch(null)
      patchReqRef.current += 1
    }
    const failed = (error: unknown) => {
      if (!gone) setProblem(error instanceof Error ? error.message : String(error))
    }
    setProblem(null)
    owner.rpc('run.calls', callParams(run, phase.name, NO_FILTERS)).then((read) => {
      if (!gone) setCommands(read.calls.filter((call) => call.command != null))
    }, failed)
    owner.rpc('run.diff', { run }).then((read) => {
      if (!gone) setDiff(read)
    }, failed)
    owner.rpc('run.record', { run }).then((record) => {
      if (!gone) {
        setRunCost(record.calls.length > 0 ? summarizeRecordedCalls(record.calls) : null)
      }
    }, failed)
    return () => {
      gone = true
    }
  }, [owner, run, phase.name, stamp])

  const open = (path: string) => {
    const req = ++patchReqRef.current
    owner.rpc('run.diff', { run, path }).then(
      (read) => {
        if (patchReqRef.current === req) setPatch(read.patch ?? null)
      },
      (error: unknown) => {
        if (patchReqRef.current === req) setProblem(error instanceof Error ? error.message : String(error))
      },
    )
  }

  return (
    <>
      <PhaseDigest
        phase={phase}
        commands={commands}
        report={report}
        diff={diff}
        problem={problem}
        runCost={runCost}
        onOpenFile={open}
      />
      {patch === null ? null : (
        <div aria-label={`Diff of ${patch.path}`} className="overflow-auto rounded-lg border bg-card">
          <p className="border-b px-3 py-1 font-mono text-xs">{patch.path}</p>
          <DiffLines lines={patchLines(patch.text)} first={-1} view="changes" />
          {patch.truncated ? <p className="px-3 py-1 text-xs">The rest of this patch is not shown.</p> : null}
        </div>
      )}
    </>
  )
}
