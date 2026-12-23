// Queue surface (Stage 9a minimal slice; ts-0319-wy): renders waiting permission requests, host asks, source/status
// checks, confirmations, and final Review diffs with Accept, Re-prompt and Discard.
import { Callout } from '@/components/callout'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Queue, answersInList, queueListState, type QueueActions } from '../loop/Queue.tsx'
import { parseBudget } from '../loop/budget.ts'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'

export interface QueuePageProps {
  readonly state: LoopState
  readonly actions: QueueActions & Pick<Loop, 'refreshBoards'>
  /** Opens the trust window of the board's packs; null when there is nothing to trust. */
  readonly onTrust?: (() => void) | null
  readonly onShowTracks?: () => void
  readonly onShowField?: () => void
  /** The delay before the loading bars show; a test passes 0 to draw them at once. */
  readonly loadingDelayMs?: number
}

export function QueuePage({ state, actions, onTrust = null, onShowTracks, onShowField, loadingDelayMs }: QueuePageProps) {
  // The changes, the follow-ups and the cost read are the followed run's, so only its item opens here. Any other is
  // listed with "Open the run", which follows it first.
  const open = state.run === null ? null : (state.items.find((item) => item.run === state.run?.id) ?? null)
  const others = state.items.filter((item) => item.id !== open?.id)
  const listState = queueListState(state, () => void actions.refreshBoards(), onTrust)
  // Opening a run empties the page until its cards are read, which is not a clear Queue.
  const opening = state.opening !== null && state.items.length === 0
  const clear = state.items.length === 0 && listState.kind === 'read' && !opening
  // Words about a card are said at the card while it is on the page, else in the banner: they are never lost.
  const about = state.items.find((item) => item.id === state.refusalItem)
  const refusal =
    state.refusal !== null && about !== undefined && (answersInList(about) || about.id !== open?.id)
      ? { item: about.id, message: state.refusal }
      : null
  const answered =
    state.notice !== null && state.noticeAfter !== null && !clear && !opening
      ? { notice: state.notice, after: state.noticeAfter }
      : null

  return (
    <TooltipProvider>
      <section aria-label="Queue" className="mx-auto flex w-full max-w-4xl flex-col gap-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-3">
            <h1 className="text-lg font-semibold">Queue</h1>
            <span className="text-xs text-muted-foreground">
              {clear ? 'Nothing waiting on you' : state.items.length === 0 ? null : `${state.items.length} waiting`}
            </span>
          </div>
          {onShowTracks === undefined ? null : (
            <Button variant="outline" size="sm" onClick={onShowTracks}>
              View Tracks
            </Button>
          )}
        </div>

        {state.refusal === null || refusal !== null ? null : (
          <Callout tone="error" role="alert" className="flex items-center justify-between gap-3 p-3 text-sm">
            <span className="whitespace-pre-wrap">{state.refusal}</span>
            <Button variant="ghost" size="sm" onClick={actions.dismissRefusal}>
              Dismiss the message
            </Button>
          </Callout>
        )}

        {state.notice === null || answered !== null ? null : (
          <Callout tone="info" role="status" className="p-3 text-sm">
            {state.notice}
          </Callout>
        )}

        {opening ? (
          <p role="status" className="text-sm text-muted-foreground">
            Opening the run…
          </p>
        ) : clear ? (
          <Card>
            <CardHeader>
              <CardTitle>Queue is clear</CardTitle>
            </CardHeader>
            <CardContent className="flex flex-col items-start gap-3 text-sm text-muted-foreground">
              <p>Permission prompts, host asks, and finished runs ready to review appear here.</p>
              <div className="flex gap-2">
                {onShowField === undefined ? null : (
                  <Button size="sm" onClick={onShowField}>
                    Open Tasks
                  </Button>
                )}
                {onShowTracks === undefined ? null : (
                  <Button variant="outline" size="sm" onClick={onShowTracks}>
                    Open Tracks
                  </Button>
                )}
              </div>
            </CardContent>
          </Card>
        ) : (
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
            answering={state.answering}
            opening={state.opening}
            refusal={refusal}
            answered={answered}
            hostRefusal={state.hostRefusal}
            sourceFacts={state.sourceFacts}
            confirmingDiscard={state.confirmingDiscard}
            budget={parseBudget(state.budget)}
            record={state.record}
            actions={actions}
            listState={listState}
            loadingDelayMs={loadingDelayMs}
          />
        )}
      </section>
    </TooltipProvider>
  )
}
