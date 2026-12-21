// The window's one page for the thin loop (Stage 3c; ts-0081-wm): the repository, the prompt box, the two `claude`
// version chips, the run and the one-item Queue. It is a function of `LoopState`, and what a person does is a call on
// `LoopActions`, so a test renders it for any state with no browser. Stage 6a brings the tabs, and Stage 9a replaces
// it.
import { Callout } from '@/components/callout'
import { Button } from '@/components/ui/button'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Chips } from './Chips.tsx'
import { AllowedHosts } from './HostCard.tsx'
import { PromptBox } from './PromptBox.tsx'
import { QUEUE_LOST_REASON, Queue, type QueueListState } from './Queue.tsx'
import type { Clock } from '../field/live.ts'
import { Repository } from './Repository.tsx'
import { RunCard } from './RunCard.tsx'
import type { Loop } from './loop.ts'
import { parseBudget } from './budget.ts'
import { shownFlags, shownGuard } from './guard.ts'
import type { LoopState } from './state.ts'
import type { RunSummary } from './types.ts'
import { versionChips } from './words.ts'

/** What the page calls. A `Loop` has all of it. */
export type LoopActions = Pick<
  Loop,
  | 'chooseBoard'
  | 'openFolder'
  | 'setBudget'
  | 'setGuardMode'
  | 'setPresence'
  | 'startRun'
  | 'allowOnce'
  | 'deny'
  | 'allowHostForRun'
  | 'allowHostForPhase'
  | 'denyHost'
  | 'revokeHost'
  | 'accept'
  | 'acceptLeavingPrivate'
  | 'keepAndAccept'
  | 'cancelAccept'
  | 'keepFollowUp'
  | 'dismiss'
  | 'retry'
  | 'reprompt'
  | 'discard'
  | 'keep'
  | 'dismissRefusal'
  | 'pickFile'
  | 'openItem'
  | 'refreshBoards'
>

export interface LoopPageProps {
  readonly state: LoopState
  readonly actions: LoopActions
  /** The wall clock "now", passed in so a render is the same every time. */
  readonly nowMs: number
  /**
   * The board's packs are not trusted yet, and this opens their review (ts-0309-ga): the Queue's denied state. Null or
   * left out when there is nothing to trust.
   */
  readonly onTrust?: (() => void) | null
  /** The clock of the Queue's loading delay, and the delay; a test passes 0 to draw the bars at once. */
  readonly clock?: Clock
  readonly loadingDelayMs?: number
}

/**
 * The Queue's list state (note 106): loading until the first reload, an error while a reload fails or contact is lost
 * (the cards of the last reload stay, as of its time), denied while the board's packs wait for trust, else read.
 */
export function queueListState(
  state: Pick<LoopState, 'loading' | 'problem' | 'connection' | 'readAt'>,
  retry: () => void,
  onTrust: (() => void) | null,
): QueueListState {
  if (state.problem !== null) return { kind: 'error', reason: state.problem, asOf: state.readAt, onRetry: retry }
  if (state.connection === 'lost') {
    return { kind: 'error', reason: QUEUE_LOST_REASON, asOf: state.readAt, onRetry: retry }
  }
  if (state.loading) return { kind: 'loading' }
  if (onTrust !== null) return { kind: 'denied', onTrust }
  return { kind: 'read' }
}

/** A run that has not reached an end: the daemon holds hosts for it, and drops them when it ends. */
const runIsLive = (run: RunSummary): boolean => !['ended', 'failed', 'stopped'].includes(run.state.state)

export function LoopPage({ state, actions, nowMs, onTrust = null, clock, loadingDelayMs }: LoopPageProps) {
  const chips = versionChips(state.versions, nowMs)
  const open = state.run === null ? null : (state.items.find((i) => i.run === state.run?.id) ?? null)
  const others = state.items.filter((i) => i !== open)
  return (
    <TooltipProvider>
      <div className="mx-auto flex min-h-screen max-w-3xl flex-col gap-6 p-4">
        <header className="flex flex-wrap items-center justify-between gap-2">
          <h1 className="text-xl font-semibold">Collide</h1>
          {chips === null ? null : <Chips inUse={chips.inUse} published={chips.published} />}
        </header>
        <div className="flex flex-col gap-2 empty:hidden">
          {state.refusal === null ? null : (
            <Callout tone="error" className="flex flex-wrap items-center justify-between gap-2 p-3">
              <p role="alert" className="text-sm">
                {state.refusal}
              </p>
              <Button variant="outline" size="sm" onClick={() => actions.dismissRefusal()}>
                Dismiss the message
              </Button>
            </Callout>
          )}
          {state.notice === null ? null : (
            <p role="status" className="rounded-md border p-3 text-sm">
              {state.notice}
            </p>
          )}
        </div>
        <Repository
          boards={state.boards}
          boardId={state.boardId}
          problems={state.folderProblems}
          onChoose={actions.chooseBoard}
          onOpenFolder={actions.openFolder}
        />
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
        {state.run === null || state.followed === null ? null : (
          <RunCard run={state.run} followed={state.followed} record={state.record} />
        )}
        <AllowedHosts
          hosts={state.run !== null && runIsLive(state.run) ? (state.record?.held_hosts ?? []) : []}
          sending={state.sending}
          onRevoke={actions.revokeHost}
          refusal={state.hostRefusal?.item === null ? state.hostRefusal.message : null}
        />
        <Queue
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
          hostRefusal={state.hostRefusal}
          sourceFacts={state.sourceFacts}
          confirmingDiscard={state.confirmingDiscard}
          budget={parseBudget(state.budget)}
          record={state.record}
          actions={actions}
          listState={queueListState(state, () => void actions.refreshBoards(), onTrust)}
          clock={clock}
          loadingDelayMs={loadingDelayMs}
        />
      </div>
    </TooltipProvider>
  )
}
