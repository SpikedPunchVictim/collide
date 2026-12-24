// A run in the Overview's list: its task's words on a line of their own, then where it stands, and what waits on it.
import { Badge } from '@/components/ui/badge'
import { cn } from '@/lib/utils'
import { runStateWords } from '../components/words.ts'
import { dollarsWords } from '../loop/budget.ts'
import { durationWords, segmentLabel, spendOf, trackOf } from '../runs/track.ts'
import { runIsOver } from '../runs/runFilter.ts'
import { runWorks } from '../runs/working.ts'
import type { OverviewRun } from './model.ts'

export interface RunRowProps {
  readonly entry: OverviewRun
  /** The task's title, or null until it is read. */
  readonly title: string | null
  readonly nowMs: number
  readonly picked: boolean
  readonly onPick: () => void
}

export function RunRow({ entry, title, nowMs, picked, onPick }: RunRowProps) {
  const { run, needs, quiet } = entry
  const steps = trackOf(run, nowMs)
  const at = steps.findIndex((step) => step.status === 'running' || step.status === 'paused')
  const step = steps[at]
  const spent = spendOf(steps)
  const facts = [
    step === undefined ? null : `${segmentLabel(step.name, step.round)}, step ${at + 1} of ${steps.length}`,
    durationWords(Math.max(0, (run.ended_ms ?? nowMs) - run.started_ms)),
    spent === null ? null : dollarsWords(spent),
  ].filter((fact) => fact !== null)
  return (
    <button
      type="button"
      aria-current={picked ? 'true' : undefined}
      onClick={onPick}
      className={cn(
        'flex w-full cursor-pointer flex-col gap-1 rounded-lg border bg-card p-3 text-left hover:border-ring',
        run.from_desk === true && !runIsOver(run) && 'border-primary/50 bg-primary/5',
        picked && 'border-ring ring-1 ring-ring',
        // Slow here: the list can hold many at once.
        runWorks(run, needs, nowMs) && 'atwork [--orbit-time:9s]',
      )}
    >
      <span className="line-clamp-2 text-sm font-medium">{title ?? run.tasks[0]?.key ?? run.task_file ?? run.id}</span>
      <span className="flex flex-wrap items-center gap-2 text-xs">
        <Badge variant="secondary" className="text-2xs">
          {runStateWords(run.state)}
        </Badge>
        {run.from_desk === true ? (
          <Badge variant="outline" className="text-2xs">
            From the Desk
          </Badge>
        ) : null}
        {needs.length === 0 ? null : (
          <Badge variant="destructive" className="text-2xs">{`${needs.length} waiting`}</Badge>
        )}
        {quiet ? (
          <span className="font-medium text-foreground">
            {`May be stuck: no output for ${durationWords(nowMs - (run.last_output_ms ?? run.started_ms))}`}
          </span>
        ) : null}
      </span>
      <span className="text-xs text-muted-foreground">{facts.join(' · ')}</span>
    </button>
  )
}
