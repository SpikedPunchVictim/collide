// A run's row: its task, the model and the branch, where it stands, and its steps, time and cost.
import type { ReactNode } from 'react'
import { Badge } from '@/components/ui/badge'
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

/** The dot and the word of where a run stands. The word says it, and the colour repeats it. */
function toneOf({ run, needs, quiet }: OverviewRun): { dot: string; text: string } {
  if (needs.length > 0 || quiet) return { dot: 'bg-waiting', text: 'text-waiting' }
  switch (run.state.state) {
    case 'running':
      return { dot: 'bg-working', text: 'text-working' }
    case 'ended':
      return { dot: 'bg-done', text: 'text-done' }
    case 'failed':
      return { dot: 'bg-failed', text: 'text-failed' }
    default:
      return { dot: 'bg-muted-foreground', text: 'text-foreground' }
  }
}

export function RunRow({ entry, title, nowMs, open, onToggle, children }: RunRowProps) {
  const { run, needs, quiet } = entry
  const steps = trackOf(run, nowMs)
  const at = steps.findIndex((step) => step.status === 'running' || step.status === 'paused')
  const step = steps[at]
  const spent = spendOf(steps)
  const tone = toneOf(entry)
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
      onToggle={onToggle}
      state={
        <>
          <span className={cn('flex items-center gap-1.5 font-semibold', tone.text)}>
            <span aria-hidden="true" className={cn('size-2 shrink-0 rounded-full', tone.dot)} />
            {runStateWords(run.state)}
          </span>
          {needs.length === 0 ? null : (
            <Badge variant="destructive" className="text-2xs">{`${needs.length} waiting`}</Badge>
          )}
          {run.from_desk === true ? (
            <Badge variant="outline" className="text-2xs">
              From the Desk
            </Badge>
          ) : null}
          {quiet ? (
            <span className="font-medium">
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
              <span key={each.name} className={cn('h-1 flex-1 rounded-full', STEP[each.status])} />
            ))}
          </span>
          <span className="min-w-0">{facts.join(' · ')}</span>
        </>
      }
    >
      {children}
    </Row>
  )
}
