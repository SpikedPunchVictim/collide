// One run in full: its card, its checkpoints, the step that is open, its tool calls, its output and the hosts it may
// reach. The Overview shows a part of it in each tab. Give it the run's id as its key: what is open belongs to one run.
import { Suspense, lazy, useState } from 'react'
import { ChoiceGroup } from '@/components/choice-group'
import { Button } from '@/components/ui/button'
import { AllowedHosts } from '../loop/HostCard.tsx'
import { Refusals } from '../loop/Refusals.tsx'
import { RunCard } from '../loop/RunCard.tsx'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'
import type { Followed, RunSummary } from '../loop/types.ts'
import type { OwnerClient } from '../owner/index.ts'
import { toOwnerError } from '../owner/index.ts'
import { Breakdown, type CallRef } from './Breakdown.tsx'
import type { SavedCommsSession } from '../comms/kept.ts'
import type { OptimizeDiscussNote } from './OptimizeDialog.tsx'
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
  readonly board?: string | null
  readonly state: LoopState
  readonly run: RunSummary
  readonly followed: Followed
  /** The step that is open, or null for the whole run. */
  readonly step: string | null
  readonly onStep?: (step: string | null) => void
  /** The one part to show: what the agent writes, its steps and calls, or what the run is. Left out, all of them show. */
  readonly part?: 'output' | 'workflow' | 'details'
  readonly nowMs?: number
  readonly onDiscussOptimize?: (session: SavedCommsSession, note: OptimizeDiscussNote) => void
  readonly actions: Pick<Loop, 'rewind' | 'revokeHost' | 'messageAgent' | 'answerText'>
}

const VIEWS = [
  { id: 'phases', word: 'Phases' },
  { id: 'timeline', word: 'Timeline' },
  { id: 'calls', word: 'Tool calls' },
] as const
type View = (typeof VIEWS)[number]['id']

export function RunDetail({ owner, board, state, run, followed, step, onStep = () => {}, part, nowMs = Date.now(), onDiscussOptimize, actions }: RunDetailProps) {
  const [transcript, setTranscript] = useState(false)
  const [focus, setFocus] = useState<CallRef | null>(null)
  const [view, setView] = useState<View>('phases')
  const [terminalDismissed, setTerminalDismissed] = useState<string | null>(null)
  const [takingOver, setTakingOver] = useState<string | null>(null)
  const [endingTakeOver, setEndingTakeOver] = useState(false)
  const [takeOverProblem, setTakeOverProblem] = useState<string | null>(null)
  const all = part === undefined
  const shows = (one: View) => all || (part === 'workflow' && view === one)
  // Setup is a step of the track with no phase behind it, so it opens nothing of its own.
  const openPhase = run.phases.find((each) => each.name === step) ?? null
  const phase = openPhase?.name ?? null
  const phaseKey = openPhase === null ? null : `${run.id}/${openPhase.name}`
  const phaseRunning =
    openPhase !== null &&
    !runIsOver(run) &&
    openPhase.instances.some((instance) => instance.state.state === 'running')
  const hasTakeOver = openPhase?.take_over != null
  const showTerminal =
    phaseKey !== null &&
    phaseRunning &&
    (takingOver === phaseKey || (hasTakeOver && terminalDismissed !== phaseKey))
  const endTakeOver = async () => {
    if (owner === undefined || openPhase === null || endingTakeOver) return
    setEndingTakeOver(true)
    setTakeOverProblem(null)
    try {
      await owner.rpc('run.end_take_over', { run: run.id, phase: openPhase.name })
      setTakingOver(null)
      setTerminalDismissed(null)
    } catch (failure) {
      setTakeOverProblem(toOwnerError(failure).message)
    } finally {
      setEndingTakeOver(false)
    }
  }
  return (
    <>
      {!all && part !== 'details' ? null : (
        <>
          <RunCard run={run} followed={followed} record={state.record} />
          <PhaseCheckpoints
            key={run.id}
            run={run}
            rewound={state.record?.rewound ?? null}
            onRewind={(commit) => actions.rewind(run.id, commit)}
          />
        </>
      )}
      {part !== 'workflow' ? null : (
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
      {part !== 'workflow' || view !== 'phases' || openPhase !== null ? null : (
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
          {part !== 'output' ? null : (
            <OutputTab key={`${run.id}/output`} owner={owner} run={run} items={state.items} actions={actions} />
          )}
          {!shows('timeline') && !shows('calls') ? null : (
            <Breakdown
              key={`${run.id}/${phase ?? ''}`}
              owner={owner}
              board={board}
              run={run.id}
              runTaskKeys={run.tasks.map((task) => task.key)}
              phase={phase}
              part={all || view === 'phases' ? undefined : view}
              onDiscussOptimize={onDiscussOptimize}
              onOpenCall={(call) => {
                setFocus(call)
                setTranscript(true)
                // The output is with the tool calls.
                setView('calls')
              }}
            />
          )}
          {!shows('phases') || openPhase === null || phaseKey === null ? null : (
            <>
              {takeOverProblem === null ? null : (
                <p role="alert" className="text-xs text-destructive">
                  {takeOverProblem}
                </p>
              )}
              {showTerminal ? (
                <Suspense fallback={<p className="text-sm text-muted-foreground">Opening the terminal…</p>}>
                  <TerminalPane
                    key={`${phaseKey}/terminal`}
                    owner={owner}
                    run={run.id}
                    phase={openPhase.name}
                    ending={endingTakeOver}
                    onClose={() => {
                      setTakingOver(null)
                      setTerminalDismissed(phaseKey)
                    }}
                    onEndTakeOver={() => void endTakeOver()}
                  />
                </Suspense>
              ) : hasTakeOver && phaseRunning ? (
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-xs text-muted-foreground">Take-over detached (session still running).</span>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => {
                      setTerminalDismissed(null)
                      setTakingOver(phaseKey)
                    }}
                  >
                    Reopen terminal
                  </Button>
                  <Button
                    variant="destructive"
                    size="sm"
                    disabled={endingTakeOver}
                    onClick={() => void endTakeOver()}
                  >
                    {endingTakeOver ? 'Ending…' : 'End take-over'}
                  </Button>
                </div>
              ) : phaseRunning ? (
                <Button
                  variant="outline"
                  size="sm"
                  className="self-start"
                  onClick={() => {
                    setTakeOverProblem(null)
                    setTerminalDismissed(null)
                    setTakingOver(phaseKey)
                  }}
                >
                  Take over
                </Button>
              ) : null}
            </>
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
      {!all && part !== 'details' ? null : (
        <>
          <AllowedHosts
            hosts={!runIsOver(run) ? (state.record?.held_hosts ?? []) : []}
            egress={!runIsOver(run) ? (state.record?.egress_decisions ?? []) : []}
            sending={state.sending}
            onRevoke={actions.revokeHost}
            refusal={state.hostRefusal?.item === null ? state.hostRefusal.message : null}
          />
          <Refusals decisions={state.record?.decisions ?? []} egress={state.record?.egress_decisions} />
        </>
      )}
    </>
  )
}
