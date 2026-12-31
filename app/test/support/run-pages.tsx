// The parts of a run for the tests that read what they say: the quick prompt, open, then the cards of what waits, then
// the Overview with the followed run. The Overview shows only the cards of what is picked, so here all of them are drawn
// before it and one state shows everything.
import { PromptBox } from '../../src/loop/PromptBox.tsx'
import { shownFlags, shownGuard } from '../../src/loop/guard.ts'
import { Queue, answersInList, queueListState } from '../../src/loop/Queue.tsx'
import { parseBudget } from '../../src/loop/budget.ts'
import type { LoopState } from '../../src/loop/state.ts'
import { OverviewPage, type OverviewPageProps } from '../../src/overview/OverviewPage.tsx'
import { RunDetail } from '../../src/runs/RunDetail.tsx'
import { TasksWorld } from './tasks-world.ts'

export type RunActions = OverviewPageProps['actions']

export interface RunPagesProps {
  readonly state: LoopState
  readonly actions: RunActions
  readonly nowMs: number
  readonly onTrust?: (() => void) | null
  readonly loadingDelayMs?: number
}

const OWNER = new TasksWorld().owner

export function Overview({ state, actions, nowMs, onTrust, loadingDelayMs }: RunPagesProps) {
  return (
    <OverviewPage
      owner={OWNER}
      state={state}
      actions={actions}
      nowMs={nowMs}
      filter="all"
      onFilter={() => {}}
      onTrust={onTrust}
      onShowTasks={() => {}}
      drawer={null}
      loadingDelayMs={loadingDelayMs}
    />
  )
}

const openOf = (state: LoopState) => state.items.find((item) => state.run !== null && item.run === state.run.id) ?? null

/** Words about a card that is listed are said at the card. */
function refusalOf(state: LoopState) {
  const about = state.items.find((item) => item.id === state.refusalItem)
  if (state.refusal === null || about === undefined) return null
  return answersInList(about) || about.id !== openOf(state)?.id ? { item: about.id, message: state.refusal } : null
}

/** Every card that waits: the followed run's is open, and the others are listed. */
export function Cards({ state, actions, onTrust = null, loadingDelayMs }: RunPagesProps) {
  const open = openOf(state)
  return (
    <Queue
      open={open}
      others={state.items.filter((item) => item.id !== open?.id)}
      diff={open?.kind === 'review' ? state.diff : null}
      diffProblem={open?.kind === 'review' ? state.diffProblem : null}
      followUps={open?.kind === 'review' ? state.followUps : []}
      followUpsProblem={open?.kind === 'review' ? state.followUpsProblem : null}
      foldedAfterStart={open?.kind === 'review' ? state.foldedAfterStart : []}
      askingAccept={state.askingAccept}
      picked={state.picked}
      patch={state.patch}
      sending={state.sending}
      answering={state.answering}
      opening={state.opening}
      refusal={refusalOf(state)}
      hostRefusal={state.hostRefusal}
      sourceFacts={state.sourceFacts}
      confirmingDiscard={state.confirmingDiscard}
      budget={parseBudget(state.budget)}
      record={state.record}
      actions={actions}
      listState={queueListState(state, () => void actions.refreshBoards(), onTrust)}
      loadingDelayMs={loadingDelayMs}
    />
  )
}

/** The run in full, as its tabs show it a part at a time: a page drawn to text has only the tab that is open. */
const Parts = ({ state, actions, nowMs }: RunPagesProps) =>
  state.run === null || state.followed === null ? null : (
    <RunDetail
      owner={OWNER}
      state={state}
      run={state.run}
      followed={state.followed}
      step={null}
      nowMs={nowMs}
      actions={actions}
    />
  )

export function RunPages(props: RunPagesProps) {
  const { state, actions } = props
  const aboutCard = refusalOf(state) !== null
  return (
    <>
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
        onStart={actions.startRun}
      />
      {state.items.length === 0 ? (
        <>
          <Overview {...props} />
          <Parts {...props} />
        </>
      ) : (
        <>
          <Cards {...props} />
          <Overview
            {...props}
            onTrust={null}
            state={{ ...state, items: [], loading: false, connection: 'live', refusal: aboutCard ? null : state.refusal }}
          />
          <Parts {...props} />
        </>
      )}
    </>
  )
}
