// A run's phases, each with who worked, how long, what it cost and what came of it (ts-0542-wv). What the daemon does not
// hold is left out.
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { dollarsWords } from '../loop/budget.ts'
import type { RunSummary } from '../loop/types.ts'
import { durationWords, segmentLabel, statusWords, trackOf } from './track.ts'

export function PhaseList({
  run,
  nowMs,
  works,
  onPick,
}: {
  readonly run: RunSummary
  readonly nowMs: number
  readonly works: boolean
  readonly onPick: (phase: string) => void
}) {
  const segments = trackOf(run, nowMs)
  return (
    <ol aria-label="Phases" className="flex flex-col gap-2">
      {run.phases.map((phase) => {
        const segment = segments.find((each) => each.name === phase.name && each.round === phase.round)
        const models = [...new Set(phase.instances.flatMap((each) => (each.model == null ? [] : [each.model])))]
        const facts = [
          ...(segment === undefined ? [] : [statusWords(segment.status)]),
          ...models,
          ...(phase.started_ms == null ? [] : [durationWords((phase.ended_ms ?? nowMs) - phase.started_ms)]),
          ...(phase.spend_usd == null ? [] : [dollarsWords(phase.spend_usd)]),
          ...Object.entries(phase.gate_results ?? {}).map(([gate, verdict]) => `${gate}: ${verdict}`),
        ]
        return (
          <li
            key={`${phase.name}/${phase.round}`}
            className={cn(
              'flex items-center gap-3 rounded-lg border bg-card p-3 text-sm',
              works && segment?.status === 'running' && 'atwork',
            )}
          >
            <div className="min-w-0 flex-1">
              <h4 className="font-medium">{segmentLabel(phase.name, phase.round)}</h4>
              <p className="text-xs text-muted-foreground">{facts.join(' · ')}</p>
            </div>
            <Button variant="outline" size="sm" onClick={() => onPick(phase.name)}>
              Open the phase
            </Button>
          </li>
        )
      })}
    </ol>
  )
}
