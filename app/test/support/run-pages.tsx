// The live pages of a run for the tests that read what they say: the quick prompt of Tracks, open, then Tracks, then
// Queue. They are drawn one after the other, so one state shows everything a person can see of it.
import { PromptBox } from '../../src/loop/PromptBox.tsx'
import { shownFlags, shownGuard } from '../../src/loop/guard.ts'
import type { LoopState } from '../../src/loop/state.ts'
import { QueuePage, type QueuePageProps } from '../../src/runs/QueuePage.tsx'
import { TracksPage, type TracksActions } from '../../src/runs/TracksPage.tsx'

export type RunActions = TracksActions & QueuePageProps['actions']

export interface RunPagesProps {
  readonly state: LoopState
  readonly actions: RunActions
  readonly nowMs: number
  readonly onTrust?: (() => void) | null
  readonly loadingDelayMs?: number
}

export function RunPages({ state, actions, nowMs, onTrust, loadingDelayMs }: RunPagesProps) {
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
      <TracksPage filter="all" onFilter={() => {}} state={state} actions={actions} nowMs={nowMs} />
      <QueuePage state={state} actions={actions} onTrust={onTrust} loadingDelayMs={loadingDelayMs} />
    </>
  )
}
