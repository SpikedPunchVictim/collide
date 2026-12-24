// The Overview (ts-0540-ov): what runs and what waits on every open board. The runs are at the left in a section for
// each board, and the one picked is at the right with its decision first. A decision is the Queue's own card, and the
// rest is the run's detail, so there is one way to answer and one way to look at a run.
import { useEffect, useRef, useState } from 'react'
import { Callout } from '@/components/callout'
import { ChoiceGroup } from '@/components/choice-group'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Drawer, type DrawerProps } from '../drawer/Drawer.tsx'
import { QUEUE_KIND_WORDS } from '../components/words.ts'
import { boardName } from '../frame/boards.ts'
import { Chips } from '../loop/Chips.tsx'
import { PromptBox } from '../loop/PromptBox.tsx'
import { Queue, answersInList, queueListState, type QueueActions } from '../loop/Queue.tsx'
import { parseBudget } from '../loop/budget.ts'
import { shownFlags, shownGuard } from '../loop/guard.ts'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'
import type { QueueItem } from '../loop/types.ts'
import { versionChips } from '../loop/words.ts'
import type { OwnerClient } from '../owner/index.ts'
import { RunDetail } from '../runs/RunDetail.tsx'
import { Track } from '../runs/Track.tsx'
import { type RunFilter, runIsOver, runsShown } from '../runs/runFilter.ts'
import { runWorks } from '../runs/working.ts'
import { RunRow } from './RunRow.tsx'
import { type OverviewSection, longestWaiting, overviewSections } from './model.ts'
import { useTitles } from './useTitles.ts'

export interface OverviewPageProps {
  readonly owner: OwnerClient
  readonly state: LoopState
  readonly actions: QueueActions &
    Pick<
      Loop,
      | 'refreshBoards'
      | 'selectRun'
      | 'stopRun'
      | 'rewind'
      | 'revokeHost'
      | 'holdChosen'
      | 'setBudget'
      | 'setGuardMode'
      | 'setPresence'
      | 'startRun'
    >
  readonly nowMs: number
  /** Which runs are listed. The app holds it, so it lasts when the person goes to another page and back. */
  readonly filter: RunFilter
  readonly onFilter: (filter: RunFilter) => void
  readonly onTrust?: (() => void) | null
  readonly onShowTasks: () => void
  /** What the task's panel reads. It is of the board of the run picked, which picking a run shows. */
  readonly drawer: Pick<DrawerProps, 'boardId' | 'data' | 'board' | 'stamp'> | null
  /** The delay before the loading bars show; a test passes 0 to draw them at once. */
  readonly loadingDelayMs?: number
}

const itemsOf = (sections: readonly OverviewSection[]) => sections.flatMap((section) => section.items)

export function OverviewPage(props: OverviewPageProps) {
  const { owner, state, actions, nowMs, filter, onFilter, onTrust = null, onShowTasks, drawer, loadingDelayMs } = props
  const sections = overviewSections(state.boards, state.runs, state.items, nowMs)
  const [promptOpen, setPromptOpen] = useState(false)
  const chips = versionChips(state.versions, nowMs)
  const board = state.boards.find((each) => each.id === state.boardId)
  const count = (each: RunFilter) => runsShown(state.runs, each).length
  const filters = [
    { id: 'all', word: `All ${count('all')}` },
    { id: 'running', word: `Running ${count('running')}` },
    { id: 'finished', word: `Finished ${count('finished')}` },
  ] as const
  const listed = new Set(runsShown(state.runs, filter).map((each) => each.id))
  const titleOf = useTitles(owner, state.runs)
  const [folded, setFolded] = useState<ReadonlySet<string | null>>(new Set())
  /** An item with no run that is open in place of a run. */
  const [loose, setLoose] = useState<string | null>(null)
  const [step, setStep] = useState<{ run: string; name: string | null } | null>(null)
  const [taskOpen, setTaskOpen] = useState(false)
  /** What the last answer did, kept while the page goes on to the next thing that waits. */
  const [said, setSaid] = useState<string | null>(null)

  useEffect(() => {
    actions.holdChosen(true)
    return () => actions.holdChosen(false)
  }, [actions])

  const pickRun = (run: string) => {
    setLoose(null)
    void actions.selectRun(run)
  }
  const pickItem = (item: QueueItem) => {
    if (item.run != null && state.runs.some((run) => run.id === item.run)) pickRun(item.run)
    else setLoose(item.id)
  }

  const run = state.run
  const needs = state.items.filter((item) => run !== null && item.run === run.id)
  const items = itemsOf(sections)
  // With no run to show, what waits is shown without being picked.
  const item = items.find((each) => each.id === loose) ?? (run === null ? (items[0] ?? null) : null)

  // An answer that leaves nothing on the run goes on to the run that has waited longest.
  const waited = useRef<string | null>(null)
  const next = longestWaiting(state.items)
  const shownId = run?.id ?? null
  useEffect(() => {
    if (state.sending) return
    if (needs.length > 0) waited.current = shownId
    else if (waited.current === shownId && shownId !== null && state.notice !== null) {
      waited.current = null
      setSaid(state.notice)
      if (next !== null) pickItem(next)
    }
  })

  const waiting = state.items.length
  // An empty list is only called clear once it was read.
  const listState = queueListState(state, () => void actions.refreshBoards(), onTrust)
  const unread = waiting === 0 && listState.kind !== 'read'
  const quiet = sections.flatMap((section) => section.runs).filter((each) => each.quiet).length
  const going = state.runs.filter((each) => !runIsOver(each)).length
  const fold = (id: string | null) =>
    setFolded((now) => {
      const then = new Set(now)
      if (!then.delete(id)) then.add(id)
      return then
    })
  // The whole board, so a filter on the Tasks page does not hide the task here.
  const taskOf = (key: string | undefined) =>
    [...(drawer?.data.corpus ?? []), ...(drawer?.data.tasks ?? [])].find((each) => each.key === key)
  const task = taskOf(run?.tasks[0]?.key)
  // Words about a card that answers in a list are said at that card, while it shows; else in the banner.
  const shownItems = item !== null ? [item] : needs
  const about = shownItems.find((each) => each.id === state.refusalItem)
  const refusal =
    state.refusal !== null &&
    about !== undefined &&
    about.id !== (item === null ? needs[0]?.id : undefined) &&
    answersInList(about)
      ? { item: about.id, message: state.refusal }
      : null
  const queue = (open: QueueItem | null, others: readonly QueueItem[]) => (
    <Queue
      refusal={refusal}
      open={open}
      others={others}
      diff={open?.kind === 'review' ? state.diff : null}
      diffProblem={open?.kind === 'review' ? state.diffProblem : null}
      followUps={open?.kind === 'review' ? state.followUps : []}
      followUpsProblem={open?.kind === 'review' ? state.followUpsProblem : null}
      askingAccept={state.askingAccept}
      picked={state.picked}
      patch={state.patch}
      sending={state.sending}
      answering={state.answering}
      opening={state.opening}
      hostRefusal={state.hostRefusal}
      sourceFacts={state.sourceFacts}
      confirmingDiscard={state.confirmingDiscard}
      budget={parseBudget(state.budget)}
      record={state.record}
      actions={actions}
      listState={listState}
      loadingDelayMs={loadingDelayMs}
    />
  )
  const notice = state.notice ?? said

  return (
    <TooltipProvider>
      <section aria-label="Overview" className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-lg font-semibold">Overview</h1>
          <span className="text-xs text-muted-foreground">
            {[
              ...(unread ? [] : [waiting === 0 ? 'Nothing needs you' : `${waiting} waiting for you`]),
              `${going} going`,
              ...(quiet === 0 ? [] : [`${quiet} may be stuck`]),
            ].join(' · ')}
          </span>
          <div className="ml-auto flex flex-wrap items-center gap-2">
            {chips === null ? null : <Chips inUse={chips.inUse} published={chips.published} />}
            <ChoiceGroup label="Runs shown" choices={filters} chosen={filter} onChoose={onFilter} />
            <Button variant="outline" size="sm" aria-expanded={promptOpen} onClick={() => setPromptOpen(!promptOpen)}>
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
        {promptOpen ? (
          <section aria-label="Quick prompt" className="flex flex-col gap-2">
            {board === undefined ? null : (
              <p className="text-sm text-muted-foreground">
                The run starts in <b className="text-foreground">{boardName(board)}</b>. Choose another project in the menu
                above.
              </p>
            )}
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
                if (started) {
                  setPromptOpen(false)
                  setLoose(null)
                }
                return started
              }}
            />
          </section>
        ) : null}
        <div className="flex flex-col items-start gap-4 lg:flex-row">
          <nav
            aria-label="Runs by project"
            className="flex max-h-[40vh] w-full shrink-0 flex-col gap-4 overflow-y-auto p-0.5 lg:sticky lg:top-4 lg:max-h-[calc(100vh-9rem)] lg:w-96"
          >
            {sections.map((section) => (
              <section key={section.id ?? ''} aria-label={section.name} className="flex flex-col gap-2">
                <button
                  type="button"
                  aria-expanded={!folded.has(section.id)}
                  onClick={() => fold(section.id)}
                  className="flex cursor-pointer items-center gap-2 text-left text-sm font-semibold"
                >
                  <span aria-hidden="true">{folded.has(section.id) ? '▸' : '▾'}</span>
                  {section.name}
                  {section.waiting === 0 ? null : (
                    <Badge variant="destructive" className="text-2xs">{`${section.waiting} waiting`}</Badge>
                  )}
                </button>
                {folded.has(section.id) ? null : (
                  <>
                    {section.missing ? (
                      <p className="text-xs text-muted-foreground">
                        Its folder was not found. Choose the project in the menu above to locate it.
                      </p>
                    ) : section.runs.length + section.items.length === 0 ? (
                      <p className="text-xs text-muted-foreground">No runs yet.</p>
                    ) : null}
                    {section.items.map((each) => (
                      <button
                        key={each.id}
                        type="button"
                        aria-current={item?.id === each.id ? 'true' : undefined}
                        onClick={() => setLoose(each.id)}
                        className="flex w-full cursor-pointer flex-col gap-1 rounded-lg border bg-card p-3 text-left hover:border-ring aria-[current]:border-ring aria-[current]:ring-1 aria-[current]:ring-ring"
                      >
                        <span className="text-sm font-medium">{each.title}</span>
                        <span className="text-xs text-muted-foreground">{QUEUE_KIND_WORDS[each.kind]}</span>
                      </button>
                    ))}
                    {section.runs.length > 0 && !section.runs.some((each) => listed.has(each.run.id)) ? (
                      <p className="text-xs text-muted-foreground">
                        {filter === 'running' ? 'No run is going.' : 'No run has finished.'}
                      </p>
                    ) : null}
                    {section.runs.filter((each) => listed.has(each.run.id)).map((each) => (
                      <RunRow
                        key={each.run.id}
                        entry={each}
                        title={titleOf(each.run)}
                        nowMs={nowMs}
                        picked={item === null && run?.id === each.run.id}
                        onPick={() => pickRun(each.run.id)}
                      />
                    ))}
                  </>
                )}
              </section>
            ))}
          </nav>
          <div className="flex w-full min-w-0 flex-1 flex-col gap-4">
            {state.refusal === null || refusal !== null ? null : (
              <Callout tone="error" role="alert" className="flex items-center justify-between gap-3 p-3 text-sm">
                <span className="whitespace-pre-wrap">{state.refusal}</span>
                <Button variant="ghost" size="sm" onClick={actions.dismissRefusal}>
                  Dismiss the message
                </Button>
              </Callout>
            )}
            {notice === null ? null : (
              <Callout tone="info" role="status" className="p-3 text-sm">
                {notice}
              </Callout>
            )}
            {unread ? queue(null, []) : null}
            {item !== null ? (
              queue(null, [item])
            ) : run === null || state.followed === null ? (
              <div className="flex flex-col items-start gap-3 text-sm text-muted-foreground">
                <p>Nothing has run yet. Open a ready task and press Launch, or start a quick prompt here.</p>
                <div className="flex gap-2">
                  <Button size="sm" onClick={onShowTasks}>
                    Open Tasks
                  </Button>
                  <Button variant="outline" size="sm" onClick={() => setPromptOpen(true)}>
                    New quick prompt
                  </Button>
                </div>
              </div>
            ) : (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h2 className="min-w-0 text-base font-semibold">{titleOf(run) ?? run.tasks[0]?.key ?? run.id}</h2>
                  <div className="flex gap-2">
                    {task === undefined ? null : (
                      <Button variant="outline" size="sm" onClick={() => setTaskOpen(true)}>
                        Open the task
                      </Button>
                    )}
                    {runIsOver(run) ? null : (
                      <Button
                        variant="destructive"
                        size="sm"
                        disabled={state.sending}
                        onClick={() => void actions.stopRun(run.id)}
                      >
                        Stop run
                      </Button>
                    )}
                  </div>
                </div>
                {needs.length === 0 ? null : queue(needs[0]!, needs.slice(1))}
                <Track
                  run={run}
                  nowMs={nowMs}
                  openStep={step?.run === run.id ? step.name : null}
                  needsYou={needs.length}
                  works={runWorks(run, needs, nowMs)}
                  onPick={(name) => setStep({ run: run.id, name })}
                />
                <RunDetail
                  key={run.id}
                  owner={owner}
                  state={state}
                  run={run}
                  followed={state.followed}
                  step={step?.run === run.id ? step.name : null}
                  onStep={(name) => setStep({ run: run.id, name })}
                  nowMs={nowMs}
                  actions={actions}
                />
              </>
            )}
          </div>
          {!taskOpen || drawer === null || task === undefined ? null : (
            <div className="fixed inset-y-0 right-0 z-30 overflow-y-auto bg-background shadow-modal">
              <Drawer {...drawer} owner={owner} shown={task} onOpenTask={() => {}} onClose={() => setTaskOpen(false)} />
            </div>
          )}
        </div>
      </section>
    </TooltipProvider>
  )
}
