// What a step of a track opens to (0.11, Drill-down): the gate verdicts, the commands with how they ended, the report
// and the run's diff. The transcript is the output pane, behind the page's toggle. The diff's collapsed folders and
// lock files are the daemon's, drawn by the drawer's own list.
import { useEffect, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { ListState } from '../components/list-state.tsx'
import type { PhaseSummary } from '../components/types.ts'
import { DiffLines } from '../drawer/DiffLines.tsx'
import { patchLines } from '../drawer/diff.ts'
import { Files } from '../drawer/Changes.tsx'
import type { DiffResult } from '../loop/types.ts'
import { countWords } from '../lib/format.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import type { OwnerClient } from '../owner/index.ts'
import type { RunCallsResultOutput, RunRecordResultOutput } from '../owner/generated.ts'
import { callParams, NO_FILTERS } from './breakdown.ts'
import { segmentLabel } from './track.ts'
import { summarizePhaseContext } from './context.ts'
import { type CostSummary, type Figure, summarizeCost } from './usage.ts'

export type Command = RunCallsResultOutput['calls'][number]
export type DigestRecord = Parameters<typeof summarizeCost>[0] & {
  readonly imported?: RunRecordResultOutput['imported']
}

export interface PhaseDigestProps {
  readonly phase: PhaseSummary
  /** Null while the calls are read. */
  readonly commands: readonly Command[] | null
  readonly report: string | null
  /** Null while the diff is read. */
  readonly diff: DiffResult | null
  readonly problem: string | null
  /** The record's calls and phases, absent until `run.record` is read. */
  readonly record?: DigestRecord | null
  readonly onOpenFile: (path: string) => void
}

const RESULT_WORDS = { ok: 'Passed', failed: 'Failed', refused: 'Refused' } as const

const UNKNOWN = 'unknown'

function figureWords(figure: Figure, words: (value: number) => string): string {
  if (figure.value === null) return UNKNOWN
  return `${figure.atLeast ? 'at least ' : ''}${words(figure.value)}`
}

const known = (value: number | null, words: (value: number) => string) => (value === null ? UNKNOWN : words(value))
const minutes = (ms: number) => `${(ms / 60_000).toFixed(1)} m`
const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`
const megabytes = (bytes: number) => `${(bytes / 1_048_576).toFixed(1)} MB`
const tokens = (count: number) => `${countWords(count)} tokens`

/** Context figures (start weight, peak, compactions, cold returns) and the seven 0.13 waste detectors. */
function ContextSection({
  phaseName,
  record,
}: {
  phaseName: string
  record: Parameters<typeof summarizeCost>[0]
}) {
  const summary = summarizePhaseContext(record, phaseName)
  const compactions = summary?.compactions ?? []
  const midTaskCount = compactions.filter((c) => c.mid_task).length
  const coldReturns = summary?.coldReturns ?? []
  const entries: [string, string][] = [
    ['Start weight', summary === null ? UNKNOWN : known(summary.startWeight, (n) => `${tokens(n)} (measured)`)],
    ['Peak context', summary === null ? UNKNOWN : known(summary.peakContext, (n) => `${tokens(n)} (measured)`)],
    [
      'Compactions',
      summary === null
        ? UNKNOWN
        : `${countWords(compactions.length)}${midTaskCount > 0 ? ` (${countWords(midTaskCount)} mid-task)` : ''}`,
    ],
    [
      'Cold returns',
      summary === null
        ? UNKNOWN
        : `${countWords(coldReturns.length)}${
            coldReturns.length > 0 ? ` (${[...new Set(coldReturns.map((c) => c.cause))].join(', ')})` : ''
          }`,
    ],
  ]
  return (
    <div className="flex flex-col gap-1.5">
      <h4 className="text-xs font-medium text-muted-foreground">Phase context</h4>
      <dl aria-label="Phase context" className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
        {entries.map(([name, value]) => (
          <div key={name}>
            <dt className="inline font-medium">{name}: </dt>
            <dd className="inline">{value}</dd>
          </div>
        ))}
      </dl>
      {compactions.length === 0 ? null : (
        <ul aria-label="Compactions" className="flex flex-col gap-0.5 text-xs text-muted-foreground">
          {compactions.map((c, index) => (
            <li key={`${c.wall_ms}-${index}`}>
              {c.trigger ?? 'unknown trigger'}
              {c.mid_task ? ' (mid-task)' : ''}:{' '}
              {c.tokens_before == null ? UNKNOWN : tokens(c.tokens_before)} →{' '}
              {c.tokens_after == null ? UNKNOWN : tokens(c.tokens_after)},{' '}
              {c.duration_ms == null ? UNKNOWN : seconds(c.duration_ms)}
              {c.cost?.currency === 'USD' ? `, $${c.cost.amount.toFixed(4)} (measured)` : ''}
            </li>
          ))}
        </ul>
      )}
      {coldReturns.length === 0 ? null : (
        <ul aria-label="Cold returns" className="flex flex-col gap-0.5 text-xs text-muted-foreground">
          {coldReturns.map((c, index) => (
            <li key={`${c.wall_ms}-${index}`}>
              {c.cause}: {minutes(c.idle_ms)} idle,{' '}
              {c.context_before == null ? 'rewrite context unknown' : `${tokens(c.context_before)} before (measured)`}
            </li>
          ))}
        </ul>
      )}
      {summary === null ? null : summary.findings.length === 0 ? (
        <p className="text-xs text-muted-foreground">No context waste findings.</p>
      ) : (
        <ul aria-label="Context findings" className="flex flex-col gap-1.5 text-xs">
          {summary.findings.map((finding) => (
            <li key={finding.detector} className="rounded border p-2">
              <p className="font-medium">{finding.title}</p>
              <p className="text-muted-foreground">{finding.summary}</p>
              <p className="text-muted-foreground">
                Cost ({finding.measuredCost.label}): {finding.measuredCost.text}
              </p>
              <p className="text-muted-foreground">
                Potential saving ({finding.estimatedSaving.label}): {finding.estimatedSaving.text} —{' '}
                {finding.estimatedSaving.how}
              </p>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** One line of figures. Cost, tokens and the times are written as `pnpm dogfood` writes them. */
function CostStrip({
  label,
  cost,
  wallMs,
  costLabel = 'Cost (API-equivalent)',
}: {
  label: string
  cost: CostSummary
  wallMs?: number | null
  costLabel?: string
}) {
  const entries: [string, string][] = [
    [costLabel, figureWords(cost.costUsd, (usd) => `$${usd.toFixed(4)}`)],
    ['Input', figureWords(cost.input, countWords)],
    ['Output', figureWords(cost.output, countWords)],
    ['Cache read', figureWords(cost.cacheRead, countWords)],
    ['Cache write', figureWords(cost.cacheWrite, countWords)],
    ['Cache hit', known(cost.cacheHitRate, (rate) => `${Math.round(rate * 100)}%`)],
    ...(wallMs === undefined ? [] : [['Wall', known(wallMs, minutes)] as [string, string]]),
    ['Active', known(cost.activeMs, minutes)],
    ['Waiting', known(cost.waitMs, minutes)],
    ['CPU', known(cost.cpuMs, seconds)],
    ['Peak memory', known(cost.peakMemoryBytes, megabytes)],
    ['Workspace disk', known(cost.workspaceBytes, megabytes)],
  ]
  return (
    <div>
      <h4 className="text-xs font-medium text-muted-foreground">{label}</h4>
      <dl aria-label={label} className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
        {entries.map(([name, value]) => (
          <div key={name}>
            <dt className="inline font-medium">{name}: </dt>
            <dd className="inline">{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  )
}

export function PhaseDigest({ phase, commands, report, diff, problem, record = null, onOpenFile }: PhaseDigestProps) {
  const gates = Object.entries(phase.gate_results ?? {})
  const wallMs =
    phase.started_ms != null && phase.ended_ms != null
      ? Math.max(0, phase.ended_ms - phase.started_ms)
      : null
  const read = record ?? { calls: [] }
  const imported = record?.imported ?? null
  const costLabel =
    imported === null ? 'Cost (API-equivalent)' : `Cost (estimated, rate card ${imported.rate_card_date})`
  return (
    <section aria-label="Phase digest" className="flex flex-col gap-3 rounded-lg border bg-card p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="font-semibold">{segmentLabel(phase.name, phase.round)}</h3>
        {imported === null ? null : (
          <Badge variant="outline" className="text-xs">
            Imported
          </Badge>
        )}
      </div>
      {imported === null ? null : (
        <p className="text-xs text-muted-foreground">
          {`Imported past Claude session baseline (${imported.file_name}). Figures only; cost estimated from rate card ${imported.rate_card_date}.`}
        </p>
      )}
      <CostStrip label="Phase cost" cost={summarizeCost(read, phase.name)} wallMs={wallMs} costLabel={costLabel} />
      {imported === null ? (
        <CostStrip label="Run cost" cost={summarizeCost(read)} costLabel={costLabel} />
      ) : null}
      <ContextSection phaseName={phase.name} record={read} />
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
  const [record, setRecord] = useState<PhaseDigestProps['record']>(null)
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
      setRecord(null)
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
    owner.rpc('run.record', { run }).then((read) => {
      if (!gone) setRecord(read)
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
        record={record}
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
