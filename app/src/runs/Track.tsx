// The bar of a run (0.11): its steps in order, each a button that opens it, with its state named in words, and the run's
// time and spend.
import { Badge } from '@/components/ui/badge'
import { useStateChanged } from '@/lib/motion'
import { cn } from '@/lib/utils'
import { runStateWords } from '../components/words.ts'
import { DOT, TEXT } from '../tasks/colours.ts'
import { dollarsWords } from '../loop/budget.ts'
import type { RunSummary } from '../loop/types.ts'
import { durationWords, type SegmentStatus, segmentLabel, spendOf, statusWords, trackOf } from './track.ts'

const TONE: Record<SegmentStatus, keyof typeof DOT | null> = {
  pending: null,
  running: 'active',
  paused: 'active',
  done: 'done',
  failed: null,
  stopped: null,
  lost: null,
}

export interface TrackProps {
  readonly run: RunSummary
  readonly nowMs: number
  /** The step that is open. */
  readonly openStep: string | null
  readonly needsYou: number
  /** An agent works on the run now, so the step it is on moves its border. */
  readonly works?: boolean
  readonly onPick: (step: string) => void
}

export function Track({ run, nowMs, openStep, needsYou, works = false, onPick }: TrackProps) {
  const segments = trackOf(run, nowMs)
  const spent = spendOf(segments)
  const budget = run.budget_usd ?? null
  const stateChanged = useStateChanged(`${run.state.state}|${needsYou}`)
  return (
    <article
      aria-label={`Run ${run.id}`}
      className="rounded-lg border bg-card p-3"
    >
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-xs text-muted-foreground">{run.workflow}</span>
        <Badge
          variant="secondary"
          data-run-state={run.state.state}
          data-state-changed={stateChanged ? 'true' : undefined}
          className={cn(
            'text-2xs transition-[color,background-color,border-color] duration-(--dur-normal) ease-(--ease-in-out)',
            stateChanged && 'state-in',
          )}
        >
          {runStateWords(run.state)}
        </Badge>
        {needsYou > 0 ? (
          <Badge variant="destructive" className="text-2xs">
            {`${needsYou} waiting`}
          </Badge>
        ) : null}
        <span className="ml-auto flex items-center gap-2 text-xs text-muted-foreground">
          <span>{durationWords(Math.max(0, (run.ended_ms ?? nowMs) - run.started_ms))}</span>
          {spent === null ? null : (
            <span>
              {budget === null ? dollarsWords(spent) : `${dollarsWords(spent)} of ${dollarsWords(budget)}`}
            </span>
          )}
          {spent === null || budget === null || budget <= 0 ? null : (
            <meter aria-label="Spend against the cap" className="w-20" min={0} max={budget} value={spent} />
          )}
        </span>
      </div>
      <ol className="mt-2 flex gap-1">
        {segments.map((step) => {
          const tone = TONE[step.status]
          const bad = step.status === 'failed' || step.status === 'lost'
          return (
            <li key={step.name} className="min-w-0 flex-1">
              <button
                type="button"
                data-step={step.name}
                data-status={step.status}
                aria-pressed={openStep === step.name}
                onClick={() => onPick(step.name)}
                className={cn(
                  'flex h-full w-full cursor-pointer flex-col gap-0.5 rounded-md border p-2 text-left text-xs',
                  'transition-[color,background-color,border-color] duration-(--dur-normal) ease-(--ease-in-out)',
                  'hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-ring',
                  step.status === 'pending' && 'border-dashed text-muted-foreground',
                  openStep === step.name && 'border-ring bg-accent/50',
                  works && step.status === 'running' && 'atwork',
                )}
              >
                <span className="flex items-center gap-1.5 font-medium">
                  {tone === null ? null : <span className={cn('size-1.5 rounded-full', DOT[tone])} />}
                  {segmentLabel(step.name, step.round)}
                </span>
                <span className={cn(bad && 'text-destructive', tone !== null && TEXT[tone])}>
                  {statusWords(step.status)}
                </span>
                <span className="text-muted-foreground">
                  {[
                    step.ms === null ? null : durationWords(step.ms),
                    step.spendUsd === null ? null : dollarsWords(step.spendUsd),
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </span>
                {step.agents.map((agent) => (
                  <span key={agent.name} className="text-muted-foreground">
                    {agent.name}: {statusWords(agent.status)}
                  </span>
                ))}
                {step.progress === null ? null : (
                  <span className="flex flex-col gap-0.5">
                    <progress
                      aria-label={`Progress of ${step.name}`}
                      className="w-full"
                      max={step.progress.total ?? undefined}
                      value={step.progress.total == null ? undefined : step.progress.done}
                    />
                    <span>
                      {step.progress.total == null
                        ? `${step.progress.done} done`
                        : `${step.progress.done} of ${step.progress.total}`}
                    </span>
                  </span>
                )}
              </button>
            </li>
          )
        })}
      </ol>
    </article>
  )
}
