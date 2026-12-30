// What an open run's row shows (ts-0566-rw): what a person does to the run, and its tabs. What waits comes first, while
// something does. Give it the run's id as its key: the tab and the step that are open belong to one run.
import { type ReactNode, useEffect, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import type { SavedCommsSession } from '../comms/kept.ts'
import { DiscussButton } from '../desk/DiscussButton.tsx'
import { budgetWords } from '../loop/RunCard.tsx'
import type { QueueItem, RunSummary } from '../loop/types.ts'
import type { OptimizeDiscussNote } from '../runs/OptimizeDialog.tsx'
import { RunDetail, type RunDetailProps } from '../runs/RunDetail.tsx'
import { Track } from '../runs/Track.tsx'
import { runIsOver } from '../runs/runFilter.ts'
import { runWorks } from '../runs/working.ts'
import { RunControls, type RunControlsProps } from './RunControls.tsx'
import { discussRunBoard } from './model.ts'

export interface RunPaneProps extends Pick<RunDetailProps, 'owner' | 'state' | 'followed'> {
  readonly run: RunSummary
  readonly needs: readonly QueueItem[]
  /** The cards of what waits on the run. */
  readonly cards: ReactNode
  readonly nowMs: number
  readonly full: boolean
  readonly onFull: (full: boolean) => void
  /** Opens the run's task, or null when it is on no board that is read. */
  readonly onOpenTask: (() => void) | null
  /** Puts a Discuss reference line for this finished run in the Desk without sending (ts-0462-ap). */
  readonly onDiscuss?: (line: string, boardId?: string | null) => void
  /** Opens a Comms session named for the step, run, and phase with the Optimize notes pre-filled. */
  readonly onDiscussOptimize?: (session: SavedCommsSession, note: OptimizeDiscussNote) => void
  /** Incremented by key 3 (`show-waiting`) to switch back to the Needs you tab. */
  readonly focusNeedsSignal?: number
  readonly actions: RunDetailProps['actions'] & RunControlsProps['actions']
}

export function RunPane({
  run,
  needs,
  cards,
  nowMs,
  full,
  onFull,
  onOpenTask,
  onDiscuss,
  onDiscussOptimize,
  focusNeedsSignal = 0,
  ...rest
}: RunPaneProps) {
  const [picked, setPicked] = useState<string | null>(null)
  const [step, setStep] = useState<string | null>(null)
  useEffect(() => {
    if (focusNeedsSignal > 0 && needs.length > 0) setPicked('needs')
  }, [focusNeedsSignal, needs.length])
  const waits = needs.length > 0
  const tab = picked === null || (picked === 'needs' && !waits) ? (waits ? 'needs' : 'workflow') : picked
  const detail = { ...rest, board: discussRunBoard(run, rest.followed), run, nowMs, step, onStep: setStep, ...(onDiscussOptimize === undefined ? {} : { onDiscussOptimize }) }
  const handoffPath = rest.state.record?.run === run.id ? (rest.state.record.handoff_note_path ?? null) : null
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        {onOpenTask === null ? null : (
          <Button variant="outline" size="sm" onClick={onOpenTask}>
            Open the task
          </Button>
        )}
        {runIsOver(run) && onDiscuss !== undefined ? (
          <DiscussButton
            target={{ kind: 'run', runId: run.id, taskIds: run.tasks.map((task) => task.key), handoffPath }}
            onDiscuss={(line) => onDiscuss(line, discussRunBoard(run, rest.followed))}
          />
        ) : null}
        <div className="ml-auto flex flex-wrap items-center gap-2">
          {runIsOver(run) ? null : <RunControls run={run} sending={rest.state.sending} actions={rest.actions} />}
          <Button variant="ghost" size="sm" onClick={() => onFull(!full)}>
            {full ? 'Back to all runs' : 'Full view'}
          </Button>
        </div>
      </div>
      {rest.state.record?.failure === 'budget' ? (
        // Why it stopped is said whatever tab is open: it bears on the review.
        <p className="text-sm font-medium">{budgetWords(run, rest.state.record)}</p>
      ) : null}
      <Tabs value={tab} onValueChange={setPicked} className="gap-4">
        <TabsList variant="line" aria-label="About the run" className="border-b">
          {waits ? (
            <TabsTrigger value="needs">
              {needs[0]!.kind === 'review' ? 'Review' : 'Needs you'}
              {needs.length === 1 ? null : (
                <Badge variant="destructive" className="text-2xs">
                  {needs.length}
                </Badge>
              )}
            </TabsTrigger>
          ) : null}
          <TabsTrigger value="output">Output</TabsTrigger>
          <TabsTrigger value="workflow">Workflow</TabsTrigger>
          <TabsTrigger value="details">Details</TabsTrigger>
        </TabsList>
        {waits ? <TabsContent value="needs">{cards}</TabsContent> : null}
        <TabsContent value="output" className="flex flex-col gap-4">
          <RunDetail part="output" {...detail} />
        </TabsContent>
        <TabsContent value="workflow" className="flex flex-col gap-4">
          <Track
            run={run}
            nowMs={nowMs}
            openStep={step}
            needsYou={needs.length}
            works={runWorks(run, needs, nowMs)}
            onPick={setStep}
          />
          <RunDetail part="workflow" {...detail} />
        </TabsContent>
        <TabsContent value="details" className="flex flex-col gap-4">
          <RunDetail part="details" {...detail} />
        </TabsContent>
      </Tabs>
    </>
  )
}
