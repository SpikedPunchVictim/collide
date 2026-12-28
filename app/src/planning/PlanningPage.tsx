// The Planning tab (ts-0195-ju): what the board holds of the plan. It reads the sections, keeps which proposal
// Readiness shows and which task the drawer shows, and draws `PlanningView` beside the drawer, or, after Plan…
// (ts-0433-fz), the planning session beside its proposal.
import { Button } from '@/components/ui/button'
import { ListState } from '../components/list-state.tsx'
import { useEffect, useState } from 'react'
import { PlanSession } from './PlanSession.tsx'
import type { PlanTarget } from './session.ts'
import { usePlan } from './usePlan.ts'
import { Drawer } from '../drawer/Drawer.tsx'
import type { BoardNote } from '../drawer/types.ts'
import type { FoldStore } from '../tasks/folds.ts'
import type { TasksState } from '../tasks/useTasks.ts'
import type { OwnerClient } from '../owner/client.ts'
import { PlanningView } from './PlanningView.tsx'
import { useSections } from './useSections.ts'

export interface PlanningPageProps {
  readonly owner: OwnerClient
  readonly boardId: string | null
  readonly board?: BoardNote | null
  readonly tasksPage: TasksState
  /** Where the drawer keeps its folds and width. The webview's own, unless a test gives another. */
  readonly store?: FoldStore | null
  /** A decision in the drawer asks to answer in the Queue: the frame shows that tab. */
  readonly onShowQueue?: () => void
  /** A Plan… asked for on another tab. The page takes it once. */
  readonly request?: PlanTarget | null
  readonly onRequestTaken?: () => void
}

export function PlanningPage(props: PlanningPageProps) {
  const { owner, boardId, board = null, tasksPage, store, onShowQueue, request = null, onRequestTaken } = props
  const sections = useSections(owner, boardId, tasksPage.updatedAt)
  const [picked, setPicked] = useState<string | null>(null)
  const [selected, setSelected] = useState<string | null>(null)
  const plan = usePlan(owner, boardId)
  const { start } = plan
  // An item opened from a link in the proposal's pane. It holds only for the session it was opened in.
  const [linked, setLinked] = useState<{ readonly from: string; readonly key: string } | null>(null)
  const [acceptProblem, setAcceptProblem] = useState<string | null>(null)
  const acceptFromView = (key: string) => {
    if (boardId === null) return
    setAcceptProblem(null)
    void owner
      .rpc('task.get', { board: boardId, id: key })
      .then((read) =>
        owner.rpc('task.apply', {
          board: boardId,
          apply: { op: 'accept', id: key, ...(read.task?.version ? { version: read.task.version } : {}) },
        }),
      )
      .then(
        ({ result, queued }) => {
          if (result?.outcome === 'ok') tasksPage.reload()
          else if (result?.outcome === 'refused') setAcceptProblem(result.message)
          else setAcceptProblem(queued?.reason ?? 'The proposal could not be accepted.')
        },
        (failure: unknown) => setAcceptProblem(failure instanceof Error ? failure.message : String(failure)),
      )
  }
  useEffect(() => {
    if (request === null) return
    start(request)
    onRequestTaken?.()
  }, [request, start, onRequestTaken])
  const { data } = tasksPage
  if (boardId === null) return <p className="text-muted-foreground">No board is open.</p>
  if (data === null) {
    return (
      <section aria-label="Planning">
        {tasksPage.problem === null ? (
          <ListState kind="loading" label="Loading the plan" />
        ) : (
          <ListState kind="error" title="The plan could not be read." reason={tasksPage.problem} onRetry={tasksPage.reload} />
        )}
      </section>
    )
  }
  const every = data.corpus.length > 0 ? data.corpus : data.tasks
  const chosen = selected === null ? null : (every.find((task) => task.key === selected) ?? null)
  const proposal = plan.open === null ? null : (every.find((task) => task.key === plan.open) ?? null)
  if (plan.open !== null) {
    const from = plan.open
    const item = linked?.from === from ? (every.find((task) => task.key === linked.key) ?? null) : null
    const beside = item ?? proposal
    const leave = () => {
      setLinked(null)
      plan.close()
    }
    return (
      <PlanSession
        key={`${boardId}/${plan.open}`}
        owner={owner}
        boardId={boardId}
        proposalKey={plan.open}
        words={plan.words}
        agent={plan.agent}
        onBack={leave}
      >
        {beside === null ? (
          <ListState kind="loading" label="Reading the proposal" />
        ) : (
          <div className="flex h-full min-h-0 flex-col gap-2">
            {item === null ? null : (
              <Button variant="outline" size="sm" className="self-start" onClick={() => setLinked(null)}>
                Back to the proposal
              </Button>
            )}
            <div className="min-h-0 flex-1">
              <Drawer
                key={beside.key}
                inline
                owner={owner}
                boardId={boardId}
                shown={beside}
                data={data}
                board={board}
                stamp={tasksPage.updatedAt}
                store={store}
                onShowQueue={onShowQueue}
                onOpenTask={(key) => setLinked(key === from ? null : { from, key })}
                onClose={item === null ? leave : () => setLinked(null)}
                onReload={tasksPage.reload}
              />
            </div>
          </div>
        )}
      </PlanSession>
    )
  }
  return (
    <div className="flex items-start gap-3">
      <div className="min-w-0 flex-1">
        <PlanningView
          data={data}
          sections={sections}
          picked={picked}
          onPick={(key) => {
            setPicked(key)
            setSelected(key)
          }}
          onOpenTask={setSelected}
          onPlan={plan.start}
          starting={plan.starting}
          problem={plan.problem}
          onAcceptProposal={acceptFromView}
          acceptProblem={acceptProblem}
        />
      </div>
      {chosen === null ? null : (
        <Drawer
          owner={owner}
          boardId={boardId}
          shown={chosen}
          data={data}
          board={board}
          stamp={tasksPage.updatedAt}
          store={store}
          onShowQueue={onShowQueue}
          onPlan={(target) => {
            setSelected(null)
            plan.start(target)
          }}
          onOpenTask={setSelected}
          onClose={() => setSelected(null)}
          onReload={tasksPage.reload}
        />
      )}
    </div>
  )
}
