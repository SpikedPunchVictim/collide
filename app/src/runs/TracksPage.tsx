// Tracks surface (Stage 9a minimal slice; ts-0319-wy): lists active and recent runs on the board, shows the selected
// run's phase progress, round badge, allowed hosts, stop control, and a collapsible quick-prompt launcher.
import { useState } from 'react'
import { Callout } from '@/components/callout'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { TooltipProvider } from '@/components/ui/tooltip'
import { cn } from '@/lib/utils'
import { runStateWords } from '../components/words.ts'
import { Chips } from '../loop/Chips.tsx'
import { AllowedHosts } from '../loop/HostCard.tsx'
import { PromptBox } from '../loop/PromptBox.tsx'
import { RunCard } from '../loop/RunCard.tsx'
import { Breakdown, type CallRef } from './Breakdown.tsx'
import { OutputPane } from './OutputPane.tsx'
import { PhaseCheckpoints } from './PhaseCheckpoints.tsx'
import { shownFlags, shownGuard } from '../loop/guard.ts'
import type { OwnerClient } from '../owner/index.ts'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'
import type { RunSummary } from '../loop/types.ts'
import { versionChips } from '../loop/words.ts'

export type TracksActions = Pick<
  Loop,
  | 'setBudget'
  | 'setGuardMode'
  | 'setPresence'
  | 'startRun'
  | 'selectRun'
  | 'stopRun'
  | 'revokeHost'
  | 'dismissRefusal'
>

export interface TracksPageProps {
  readonly owner?: OwnerClient
  readonly state: LoopState
  readonly actions: TracksActions
  readonly nowMs: number
  readonly onShowQueue?: () => void
  readonly onShowField?: () => void
}

function runIsLive(run: RunSummary): boolean {
  return run.state.state === 'running' || run.state.state === 'paused'
}

function phaseBadgeText(run: RunSummary): string | null {
  const phase = run.phases[run.phases.length - 1]
  if (phase === undefined) return null
  return phase.round > 1 ? `${phase.name} · r${phase.round}` : phase.name
}

export function TracksPage({ owner, state, actions, nowMs, onShowQueue, onShowField }: TracksPageProps) {
  const [promptOpen, setPromptOpen] = useState(false)
  /** The one phase whose time is shown, of which run; with none, the whole run's. */
  const [picked, setPicked] = useState<{ run: string; phase: string } | null>(null)
  const [focus, setFocus] = useState<(CallRef & { run: string }) | null>(null)
  const chips = versionChips(state.versions, nowMs)
  const selectedId = state.run?.id ?? state.followed?.run ?? null
  const waitingForSelected =
    selectedId === null ? [] : state.items.filter((item) => item.run === selectedId)
  const selectedLive = state.run !== null && runIsLive(state.run)
  const phase = picked !== null && picked.run === state.run?.id ? picked.phase : null

  return (
    <TooltipProvider>
      <section aria-label="Tracks" className="mx-auto flex w-full max-w-6xl flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-3">
            <h1 className="text-lg font-semibold">Tracks</h1>
            <span className="text-xs text-muted-foreground">
              {state.runs.length === 0
                ? 'No runs yet'
                : `${state.runs.length} ${state.runs.length === 1 ? 'run' : 'runs'}`}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {chips === null ? null : <Chips inUse={chips.inUse} published={chips.published} />}
            <Button
              variant="outline"
              size="sm"
              aria-expanded={promptOpen}
              onClick={() => setPromptOpen((open) => !open)}
            >
              {promptOpen ? 'Hide quick prompt' : 'New quick prompt'}
            </Button>
          </div>
        </div>

        {state.connection === 'lost' ? (
          <Callout tone="warning" role="status" className="p-3 text-sm">
            Connection to Collide was lost. Reconnecting…
          </Callout>
        ) : null}

        {state.problem === null ? null : (
          <Callout tone="error" role="alert" className="p-3 text-sm">
            {state.problem}
          </Callout>
        )}

        {state.refusal === null ? null : (
          <Callout tone="error" role="alert" className="flex items-center justify-between gap-3 p-3 text-sm">
            <span className="whitespace-pre-wrap">{state.refusal}</span>
            <Button variant="ghost" size="sm" onClick={actions.dismissRefusal}>
              Dismiss the message
            </Button>
          </Callout>
        )}

        {state.notice === null ? null : (
          <Callout tone="info" role="status" className="p-3 text-sm">
            {state.notice}
          </Callout>
        )}

        {promptOpen ? (
          <PromptBox
            ready={state.boardId !== null}
            sending={state.sending}
            budget={state.budget}
            onBudget={actions.setBudget}
            guard={shownGuard(state.guardChoice, state.guard, state.boardId)}
            onGuard={actions.setGuardMode}
            flags={shownFlags(state.guardChoice, state.guard, state.boardId)}
            presence={state.presence}
            onPresence={actions.setPresence}
            onStart={async (prompt) => {
              const started = await actions.startRun(prompt)
              if (started) setPromptOpen(false)
              return started
            }}
          />
        ) : null}

        {state.runs.length === 0 && state.run === null ? (
          <Card>
            <CardHeader>
              <CardTitle>No runs on this board yet</CardTitle>
            </CardHeader>
            <CardContent className="flex flex-col items-start gap-3 text-sm text-muted-foreground">
              <p>Open any ready task in Field and press Launch, or start a quick prompt here.</p>
              <div className="flex gap-2">
                {onShowField === undefined ? null : (
                  <Button size="sm" onClick={onShowField}>
                    Go to Field
                  </Button>
                )}
                <Button variant="outline" size="sm" onClick={() => setPromptOpen(true)}>
                  New quick prompt
                </Button>
              </div>
            </CardContent>
          </Card>
        ) : (
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-[20rem_1fr]">
            <div aria-label="Run list" className="flex flex-col gap-2">
              {state.runs.map((run) => {
                const isSelected = run.id === selectedId
                const taskKey = run.tasks[0]?.key ?? run.task_file ?? 'ad-hoc'
                const phaseText = phaseBadgeText(run)
                const pendingCount = state.items.filter((i) => i.run === run.id).length
                return (
                  <div
                    key={run.id}
                    className={cn(
                      'rounded-lg border bg-card transition-colors',
                      isSelected && 'border-ring ring-1 ring-ring',
                    )}
                  >
                    <button
                      type="button"
                      aria-current={isSelected ? 'true' : undefined}
                      onClick={() => {
                        setPicked(null)
                        void actions.selectRun(run.id)
                      }}
                      className="flex w-full flex-col gap-1.5 rounded-lg p-3 text-left hover:bg-accent/50"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-mono text-xs font-medium">{taskKey}</span>
                        <Badge variant={runIsLive(run) ? 'default' : 'secondary'} className="text-2xs">
                          {runStateWords(run.state)}
                        </Badge>
                      </div>
                      <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
                        <span>{run.workflow}</span>
                        {phaseText === null ? null : (
                          <Badge variant="outline" className="text-2xs">
                            {phaseText}
                          </Badge>
                        )}
                        {pendingCount > 0 ? (
                          <Badge variant="destructive" className="text-2xs">
                            {`${pendingCount} waiting`}
                          </Badge>
                        ) : null}
                      </div>
                    </button>
                    {run.phases.length === 0 ? null : (
                      <div className="flex flex-wrap gap-1 px-3 pb-2">
                        {[...new Set(run.phases.map((each) => each.name))].map((name) => (
                          <Button
                            key={name}
                            variant="ghost"
                            size="sm"
                            aria-label={`Time of phase ${name}`}
                            aria-pressed={isSelected && phase === name}
                            className={cn(isSelected && phase === name && 'bg-accent')}
                            onClick={() => {
                              setPicked({ run: run.id, phase: name })
                              void actions.selectRun(run.id)
                            }}
                          >
                            {name}
                          </Button>
                        ))}
                      </div>
                    )}
                  </div>
                )
              })}
            </div>

            <div className="flex min-w-0 flex-col gap-3">
              {state.run === null || state.followed === null ? (
                <Card>
                  <CardContent className="p-6 text-sm text-muted-foreground">
                    Select a run to inspect its progress and controls.
                  </CardContent>
                </Card>
              ) : (
                <>
                  <div className="flex flex-wrap items-center justify-end gap-2">
                    {waitingForSelected.length > 0 && onShowQueue !== undefined ? (
                      <Button size="sm" onClick={onShowQueue}>
                        {`Answer in Queue (${waitingForSelected.length})`}
                      </Button>
                    ) : null}
                    {selectedLive ? (
                      <Button
                        variant="destructive"
                        size="sm"
                        disabled={state.sending}
                        onClick={() => void actions.stopRun(state.run!.id)}
                      >
                        Stop run
                      </Button>
                    ) : null}
                  </div>
                  <RunCard run={state.run} followed={state.followed} record={state.record} />
                  <PhaseCheckpoints run={state.run} />
                  {owner === undefined ? null : (
                    <>
                      <Breakdown
                        key={`${state.run.id}/${phase ?? ''}`}
                        owner={owner}
                        run={state.run.id}
                        phase={phase}
                        onOpenCall={(call) => setFocus({ ...call, run: state.run!.id })}
                      />
                      <OutputPane
                        key={state.run.id}
                        owner={owner}
                        run={state.run}
                        focus={focus?.run === state.run.id ? focus : null}
                      />
                    </>
                  )}
                  <AllowedHosts
                    hosts={selectedLive ? (state.record?.held_hosts ?? []) : []}
                    sending={state.sending}
                    onRevoke={actions.revokeHost}
                    refusal={state.hostRefusal?.item === null ? state.hostRefusal.message : null}
                  />
                </>
              )}
            </div>
          </div>
        )}
      </section>
    </TooltipProvider>
  )
}
