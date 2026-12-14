// Queue surface (Stage 9a minimal slice; ts-0319-wy): renders waiting permission requests, host asks, source/status
// checks, confirmations, and final Review diffs with Accept, Re-prompt and Discard.
import { Callout } from '@/components/callout'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Queue, type QueueActions } from '../loop/Queue.tsx'
import { parseBudget } from '../loop/budget.ts'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'

export interface QueuePageProps {
  readonly state: LoopState
  readonly actions: QueueActions & Pick<Loop, 'dismissRefusal'>
  readonly onShowTracks?: () => void
  readonly onShowField?: () => void
}

export function QueuePage({ state, actions, onShowTracks, onShowField }: QueuePageProps) {
  const followedRun = state.followed?.run ?? null
  const fromFollowed =
    followedRun === null ? null : (state.items.find((item) => item.run === followedRun) ?? null)
  const open = fromFollowed ?? state.items.find((item) => item.run != null) ?? null
  const others = state.items.filter((item) => item.id !== open?.id)

  return (
    <TooltipProvider>
      <section aria-label="Queue" className="mx-auto flex w-full max-w-4xl flex-col gap-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-3">
            <h1 className="text-lg font-semibold">Queue</h1>
            <span className="text-xs text-muted-foreground">
              {state.items.length === 0
                ? 'Nothing waiting on you'
                : `${state.items.length} waiting`}
            </span>
          </div>
          {onShowTracks === undefined ? null : (
            <Button variant="outline" size="sm" onClick={onShowTracks}>
              View Tracks
            </Button>
          )}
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
              Dismiss
            </Button>
          </Callout>
        )}

        {state.notice === null ? null : (
          <Callout tone="info" role="status" className="p-3 text-sm">
            {state.notice}
          </Callout>
        )}

        {state.items.length === 0 ? (
          <Card>
            <CardHeader>
              <CardTitle>Queue is clear</CardTitle>
            </CardHeader>
            <CardContent className="flex flex-col items-start gap-3 text-sm text-muted-foreground">
              <p>Permission prompts, host asks, and finished runs ready to review appear here.</p>
              <div className="flex gap-2">
                {onShowField === undefined ? null : (
                  <Button size="sm" onClick={onShowField}>
                    Open Field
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
            hostRefusal={state.hostRefusal}
            sourceFacts={state.sourceFacts}
            confirmingDiscard={state.confirmingDiscard}
            budget={parseBudget(state.budget)}
            record={state.record}
            actions={actions}
          />
        )}
      </section>
    </TooltipProvider>
  )
}
