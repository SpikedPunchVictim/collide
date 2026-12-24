// One run in full: its card, its checkpoints, the step that is open, its tool calls, its output and the hosts it may
// reach. The Overview shows it. Give it the run's id as its key: what is open belongs to one run.
import { Suspense, lazy, useState } from 'react'
import { ChoiceGroup } from '@/components/choice-group'
import { Button } from '@/components/ui/button'
import { AllowedHosts } from '../loop/HostCard.tsx'
import { RunCard } from '../loop/RunCard.tsx'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'
import type { Followed, RunSummary } from '../loop/types.ts'
import type { OwnerClient } from '../owner/index.ts'
import { Breakdown, type CallRef } from './Breakdown.tsx'
import { OutputPane } from './OutputPane.tsx'
import { OutputTab } from './OutputTab.tsx'
import { PhaseCheckpoints } from './PhaseCheckpoints.tsx'
import { PhaseList } from './PhaseList.tsx'
import { PhasePanel } from './PhasePanel.tsx'
import { runIsOver } from './runFilter.ts'
import { runWorks } from './working.ts'

/** Loaded when a terminal is first shown: xterm is a third of a megabyte. */
const TerminalPane = lazy(() => import('./TerminalPane.tsx'))

export interface RunDetailProps {
  readonly owner?: OwnerClient
  readonly state: LoopState
  readonly run: RunSummary
  readonly followed: Followed
  /** The step that is open, or null for the whole run. */
  readonly step: string | null
  /** Set to show one view of the run at a time, each over the step that is open. Left out, all of them show. */
  readonly onStep?: (step: string | null) => void
  readonly nowMs?: number
  readonly actions: Pick<Loop, 'rewind' | 'revokeHost' | 'messageAgent' | 'answerText'>
}

const VIEWS = [
  { id: 'phases', word: 'Phases' },
  { id: 'timeline', word: 'Timeline' },
  { id: 'calls', word: 'Tool calls' },
  { id: 'output', word: 'Output' },
] as const
type View = (typeof VIEWS)[number]['id']

export function RunDetail({ owner, state, run, followed, step, onStep, nowMs = Date.now(), actions }: RunDetailProps) {
  const [transcript, setTranscript] = useState(false)
  const [focus, setFocus] = useState<CallRef | null>(null)
  const [view, setView] = useState<View>('phases')
  const shows = (one: View) => onStep === undefined || view === one
  // Setup is a step of the track with no phase behind it, so it opens nothing of its own.
  const openPhase = run.phases.find((each) => each.name === step) ?? null
  const phase = openPhase?.name ?? null
  return (
    <>
      <RunCard run={run} followed={followed} record={state.record} />
      <PhaseCheckpoints
        key={run.id}
        run={run}
        rewound={state.record?.rewound ?? null}
        onRewind={(commit) => actions.rewind(run.id, commit)}
      />
      {onStep === undefined ? null : (
        <div className="flex flex-wrap items-center gap-3">
          <ChoiceGroup label="Ways to look at the run" choices={VIEWS} chosen={view} onChoose={setView} />
          <span className="text-xs text-muted-foreground">
            {openPhase === null ? 'The whole run' : `Only the phase ${openPhase.name}`}
          </span>
          {openPhase === null ? null : (
            <Button variant="ghost" size="sm" onClick={() => onStep(null)}>
              Show the whole run
            </Button>
          )}
        </div>
      )}
      {onStep === undefined || view !== 'phases' || openPhase !== null ? null : (
        <PhaseList run={run} nowMs={nowMs} works={runWorks(run, state.items, nowMs)} onPick={onStep} />
      )}
      {owner === undefined ? null : (
        <>
          {openPhase === null || !shows('phases') ? null : (
            <PhasePanel
              key={`${run.id}/${openPhase.name}`}
              owner={owner}
              run={run.id}
              phase={openPhase}
              // The record keeps one report, the single phase's; with more, it is not said to be any one's.
              report={run.phases.length === 1 ? (state.record?.report ?? null) : null}
              stamp={state.readAt}
            />
          )}
          {onStep === undefined || view !== 'output' ? null : (
            <OutputTab key={`${run.id}/output`} owner={owner} run={run} items={state.items} actions={actions} />
          )}
          {onStep !== undefined && (view === 'phases' || view === 'output') ? null : (
            <Breakdown
              key={`${run.id}/${phase ?? ''}`}
              owner={owner}
              run={run.id}
              phase={phase}
              part={onStep === undefined || view === 'phases' || view === 'output' ? undefined : view}
              onOpenCall={(call) => {
                setFocus(call)
                setTranscript(true)
                // The output is with the tool calls.
                setView('calls')
              }}
            />
          )}
          {openPhase?.take_over == null || !shows('phases') ? null : (
            <Suspense fallback={<p className="text-sm text-muted-foreground">Opening the terminal…</p>}>
              <TerminalPane
                key={`${run.id}/${openPhase.name}/terminal`}
                owner={owner}
                run={run.id}
                phase={openPhase.name}
              />
            </Suspense>
          )}
          {openPhase === null || !shows('calls') ? null : (
            <Button
              variant="outline"
              size="sm"
              className="self-start"
              aria-expanded={transcript}
              onClick={() => setTranscript((shown) => !shown)}
            >
              {transcript ? 'Hide transcript' : 'Show transcript'}
            </Button>
          )}
          {!shows('calls') || (openPhase !== null && !transcript) ? null : (
            <OutputPane
              key={run.id}
              owner={owner}
              run={run}
              focus={focus}
            />
          )}
        </>
      )}
      <AllowedHosts
        hosts={!runIsOver(run) ? (state.record?.held_hosts ?? []) : []}
        sending={state.sending}
        onRevoke={actions.revokeHost}
        refusal={state.hostRefusal?.item === null ? state.hostRefusal.message : null}
      />
    </>
  )
}
