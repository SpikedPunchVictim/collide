// Tracks surface (Stage 9a minimal slice; ts-0319-wy): lists active and recent runs on the board, shows each as a phase
// track (`Track`), with the selected run's detail, allowed hosts, stop control, and a collapsible quick-prompt launcher.
import { Suspense, lazy, useState } from 'react'
import { Callout } from '@/components/callout'
import { ChoiceGroup } from '@/components/choice-group'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Drawer, type DrawerProps } from '../drawer/Drawer.tsx'
import { Chips } from '../loop/Chips.tsx'
import { AllowedHosts } from '../loop/HostCard.tsx'
import { PromptBox } from '../loop/PromptBox.tsx'
import { RunCard } from '../loop/RunCard.tsx'
import { Breakdown, type CallRef } from './Breakdown.tsx'
import { OutputPane } from './OutputPane.tsx'
import { PhaseCheckpoints } from './PhaseCheckpoints.tsx'
import { PhasePanel } from './PhasePanel.tsx'
import { Track } from './Track.tsx'
import { type RunFilter, runsShown } from './runFilter.ts'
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
  | 'rewind'
  | 'dismissRefusal'
>

/** Loaded when a terminal is first shown: xterm is a third of a megabyte. */
const TerminalPane = lazy(() => import('./TerminalPane.tsx'))

export interface TracksPageProps {
  readonly owner?: OwnerClient
  readonly state: LoopState
  readonly actions: TracksActions
  readonly nowMs: number
  /** Which runs are listed. The app holds it, so it lasts when the person goes to another page and back. */
  readonly filter: RunFilter
  readonly onFilter: (filter: RunFilter) => void
  /** What the task drawer reads, for the board shown; with none, a row has no drawer to open. */
  readonly drawer?: Pick<DrawerProps, 'boardId' | 'data' | 'board' | 'stamp'> | null
  readonly onShowQueue?: () => void
  readonly onShowField?: () => void
}

function runIsLive(run: RunSummary): boolean {
  return run.state.state === 'running' || run.state.state === 'paused'
}

export function TracksPage({
  owner,
  state,
  actions,
  nowMs,
  filter,
  onFilter,
  onShowQueue,
  onShowField,
  drawer,
}: TracksPageProps) {
  const [promptOpen, setPromptOpen] = useState(false)
  /** The one phase whose time is shown, of which run; with none, the whole run's. */
  const [picked, setPicked] = useState<{ run: string; phase: string } | null>(null)
  const [focus, setFocus] = useState<(CallRef & { run: string }) | null>(null)
  const chips = versionChips(state.versions, nowMs)
  const selectedId = state.run?.id ?? state.followed?.run ?? null
  const waitingForSelected =
    selectedId === null ? [] : state.items.filter((item) => item.run === selectedId)
  const selectedLive = state.run !== null && runIsLive(state.run)
  const step = picked !== null && picked.run === state.run?.id ? picked.phase : null
  // Setup is a step of the track with no phase behind it, so it opens nothing of its own.
  const openPhase = state.run?.phases.find((each) => each.name === step) ?? null
  const phase = openPhase?.name ?? null
  const [transcript, setTranscript] = useState(false)
  const [drawerKey, setDrawerKey] = useState<string | null>(null)
  const taskOf = (key: string | undefined) =>
    key === undefined ? undefined : drawer?.data.tasks.find((each) => each.key === key)
  const drawerTask = taskOf(drawerKey ?? undefined)

  const shown = runsShown(state.runs, filter)
  const count = (each: RunFilter) => runsShown(state.runs, each).length
  const filters = [
    { id: 'all', word: `All ${count('all')}` },
    { id: 'running', word: `Running ${count('running')}` },
    { id: 'finished', word: `Finished ${count('finished')}` },
  ] as const

  return (
    <TooltipProvider>
      <div className="flex items-start gap-4">
      <section aria-label="Tracks" className="mx-auto flex w-full min-w-0 max-w-6xl flex-1 flex-col gap-4">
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
              <p>Open any ready task on the Tasks page and press Launch, or start a quick prompt here.</p>
              <div className="flex gap-2">
                {onShowField === undefined ? null : (
                  <Button size="sm" onClick={onShowField}>
                    Go to Tasks
                  </Button>
                )}
                <Button variant="outline" size="sm" onClick={() => setPromptOpen(true)}>
                  New quick prompt
                </Button>
              </div>
            </CardContent>
          </Card>
        ) : (
          <div className="flex flex-col gap-4">
            <ChoiceGroup
              label="Runs shown"
              choices={filters}
              chosen={filter}
              onChoose={onFilter}
              className="self-start"
            />
            {shown.length > 0 ? null : (
              <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
                {filter === 'running' ? 'No run is going.' : 'No run has finished.'}
                <Button variant="outline" size="sm" onClick={() => onFilter('all')}>
                  Show all runs
                </Button>
              </p>
            )}
            {/* Its own scroll, so a long list keeps the picked run's detail in sight. */}
            <div aria-label="Run list" className="flex max-h-[40vh] flex-col gap-2 overflow-y-auto p-0.5">
              {shown.map((run) => {
                const isSelected = run.id === selectedId
                const task = taskOf(run.tasks[0]?.key)
                return (
                  <Track
                    key={run.id}
                    run={run}
                    nowMs={nowMs}
                    selected={isSelected}
                    openStep={isSelected ? step : null}
                    needsYou={state.items.filter((i) => i.run === run.id).length}
                    onPick={(name) => {
                      setPicked(name === null ? null : { run: run.id, phase: name })
                      void actions.selectRun(run.id)
                    }}
                    onOpenTask={task === undefined ? null : () => setDrawerKey(task.key)}
                  />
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
                  <PhaseCheckpoints
                    key={state.run.id}
                    run={state.run}
                    rewound={state.record?.rewound ?? null}
                    onRewind={(commit) => actions.rewind(state.run!.id, commit)}
                  />
                  {owner === undefined ? null : (
                    <>
                      {openPhase === null ? null : (
                        <PhasePanel
                          key={`${state.run.id}/${openPhase.name}`}
                          owner={owner}
                          run={state.run.id}
                          phase={openPhase}
                          // The record keeps one report, the single phase's; with more, it is not said to be any one's.
                          report={state.run.phases.length === 1 ? (state.record?.report ?? null) : null}
                          stamp={state.readAt}
                        />
                      )}
                      <Breakdown
                        key={`${state.run.id}/${phase ?? ''}`}
                        owner={owner}
                        run={state.run.id}
                        phase={phase}
                        onOpenCall={(call) => {
                          setFocus({ ...call, run: state.run!.id })
                          setTranscript(true)
                        }}
                      />
                      {openPhase?.take_over == null ? null : (
                        <Suspense fallback={<p className="text-sm text-muted-foreground">Opening the terminal…</p>}>
                          <TerminalPane
                            key={`${state.run.id}/${openPhase.name}/terminal`}
                            owner={owner}
                            run={state.run.id}
                            phase={openPhase.name}
                          />
                        </Suspense>
                      )}
                      {openPhase === null ? null : (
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
                      {openPhase !== null && !transcript ? null : (
                        <OutputPane
                          key={state.run.id}
                          owner={owner}
                          run={state.run}
                          focus={focus?.run === state.run.id ? focus : null}
                        />
                      )}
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
      {owner === undefined || drawer == null || drawerTask === undefined ? null : (
        <Drawer
          owner={owner}
          boardId={drawer.boardId}
          shown={drawerTask}
          data={drawer.data}
          board={drawer.board}
          stamp={drawer.stamp}
          onShowQueue={onShowQueue}
          onOpenTask={(key) => {
            if (taskOf(key) !== undefined) setDrawerKey(key)
          }}
          onClose={() => setDrawerKey(null)}
        />
      )}
      </div>
    </TooltipProvider>
  )
}
