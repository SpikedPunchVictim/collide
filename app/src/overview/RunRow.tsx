// A run's row: its task, the model and the branch, where it stands, and its steps, time and cost.
import type { ReactNode } from 'react'
import { Badge } from '@/components/ui/badge'
import { useStateChanged } from '@/lib/motion'
import { cn } from '@/lib/utils'
import { runStateWords } from '../components/words.ts'
import { dollarsWords } from '../loop/budget.ts'
import { type SegmentStatus, durationWords, segmentLabel, spendOf, trackOf } from '../runs/track.ts'
import { runIsOver } from '../runs/runFilter.ts'
import { runWorks } from '../runs/working.ts'
import { Row } from './Row.tsx'
import { type OverviewRun, modelWords, runModels } from './model.ts'

export interface RunRowProps {
  readonly entry: OverviewRun
  /** The task's title, or null until it is read. */
  readonly title: string | null
  readonly nowMs: number
  readonly open: boolean
  /** When shown while hidden by the Lines control, names the board and line it came from. */
  readonly hiddenLineTag?: string
  /** Formatted value of the active Tracks sort, shown on each row of a lens band. */
  readonly sortLabel?: string | null
  readonly marked?: boolean
  readonly dimmed?: boolean
  readonly onToggle: () => void
  readonly children: ReactNode
}

const STEP: Record<SegmentStatus, string> = {
  pending: 'bg-border',
  running: 'bg-working',
  paused: 'bg-waiting',
  done: 'bg-done',
  failed: 'bg-failed',
  stopped: 'bg-muted-foreground',
  lost: 'bg-failed',
}

/** The dot or icon and the word of where a run stands. Shape and words tell them apart without colour. */
function toneOf({ run, needs, quiet }: OverviewRun): {
  dot: string
  text: string
  icon: 'failed' | 'stuck' | 'dot'
} {
  if (run.state.state === 'failed') return { dot: 'bg-failed', text: 'text-failed', icon: 'failed' }
  if (quiet) return { dot: 'bg-waiting', text: 'text-waiting', icon: 'stuck' }
  if (needs.length > 0) return { dot: 'bg-waiting', text: 'text-waiting', icon: 'dot' }
  switch (run.state.state) {
    case 'running':
      return { dot: 'bg-working', text: 'text-working', icon: 'dot' }
    case 'ended':
      return { dot: 'bg-done', text: 'text-done', icon: 'dot' }
    default:
      return { dot: 'bg-muted-foreground', text: 'text-foreground', icon: 'dot' }
  }
}

export function RunRow({ entry, title, nowMs, open, hiddenLineTag, sortLabel = null, marked = false, dimmed = false, onToggle, children }: RunRowProps) {
  const { run, needs, quiet } = entry
  const steps = trackOf(run, nowMs)
  const at = steps.findIndex((step) => step.status === 'running' || step.status === 'paused')
  const step = steps[at]
  const spent = spendOf(steps)
  const tone = toneOf(entry)
  const stateKey = `${run.state.state}|${quiet ? 'quiet' : ''}|${needs.length}`
  const stateChanged = useStateChanged(stateKey)
  const facts = [
    step === undefined ? null : `${segmentLabel(step.name, step.round)}, step ${at + 1} of ${steps.length}`,
    durationWords(Math.max(0, (run.ended_ms ?? nowMs) - run.started_ms)),
    spent === null ? null : dollarsWords(spent),
  ].filter((fact) => fact !== null)
  return (
    <Row
      name={title ?? run.tasks[0]?.key ?? run.task_file ?? run.id}
      under={[runModels(run).map(modelWords).join(', '), run.line].filter((word) => word !== '').join(' · ')}
      open={open}
      works={runWorks(run, needs, nowMs)}
      fromDesk={run.from_desk === true && !runIsOver(run)}
      marked={marked}
      dimmed={dimmed}
      onToggle={onToggle}
      state={
        <>
          <span
            data-run-state={run.state.state}
            data-state-changed={stateChanged ? 'true' : undefined}
            className={cn(
              'flex items-center gap-1.5 font-semibold transition-colors duration-(--dur-normal) ease-(--ease-in-out)',
              tone.text,
              stateChanged && 'state-in',
            )}
          >
            {tone.icon === 'failed' ? (
              <svg aria-hidden="true" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.75" className="size-3.5 shrink-0">
                <circle cx="8" cy="8" r="6" />
                <path d="M5.75 5.75l4.5 4.5M10.25 5.75l-4.5 4.5" strokeLinecap="round" />
              </svg>
            ) : tone.icon === 'stuck' ? (
              <svg aria-hidden="true" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.75" className="size-3.5 shrink-0">
                <path d="M8 2L14.5 13.5H1.5L8 2z" strokeLinejoin="round" />
                <path d="M8 6.5v3.25" strokeLinecap="round" />
                <circle cx="8" cy="11.7" r="0.6" fill="currentColor" stroke="none" />
              </svg>
            ) : (
              <span aria-hidden="true" className={cn('size-2 shrink-0 rounded-full', tone.dot)} />
            )}
            {runStateWords(run.state)}
          </span>
          {needs.length === 0 ? null : (
            <Badge variant="destructive" className="text-xs">{`${needs.length} waiting`}</Badge>
          )}
          {hiddenLineTag === undefined || hiddenLineTag === '' ? null : (
            <Badge variant="outline" className="text-xs">{hiddenLineTag}</Badge>
          )}
          {run.from_desk === true ? (
            <Badge variant="outline" className="text-xs">
              From the Desk
            </Badge>
          ) : null}
          {quiet ? (
            <span className="font-medium text-waiting">
              {`May be stuck: no output for ${durationWords(nowMs - (run.last_output_ms ?? run.started_ms))}`}
            </span>
          ) : null}
          {needs[0] === undefined ? null : <span className="line-clamp-1 text-muted-foreground">{needs[0].title}</span>}
        </>
      }
      progress={
        <>
          <span aria-hidden="true" className="flex w-20 shrink-0 gap-0.5">
            {steps.map((each) => (
              <span
                key={each.name}
                className={cn(
                  'h-1 flex-1 rounded-full transition-colors duration-(--dur-normal) ease-(--ease-in-out)',
                  STEP[each.status],
                )}
              />
            ))}
          </span>
          <span className="min-w-0">{facts.join(' · ')}</span>
          {sortLabel === null ? null : (
            <Badge variant="outline" data-sort-value={sortLabel} className="shrink-0 font-mono text-xs">
              {sortLabel}
            </Badge>
          )}
        </>
      }
    >
      {children}
    </Row>
  )
}
