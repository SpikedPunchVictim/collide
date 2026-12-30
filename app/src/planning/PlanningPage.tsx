// The Planning tab (ts-0195-ju, ts-0544-pc): what the board holds of the plans. It reads the sections, keeps which plan
// is shown, what the person is typing and which task the drawer shows, carries out the person's ops, and draws
// `PlanningView` beside the drawer.
import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import { ListState } from '../components/list-state.tsx'
import { TASK_BODIES_MAX } from '../drawer/decisions.ts'
import { Drawer } from '../drawer/Drawer.tsx'
import type { BoardNote } from '../drawer/types.ts'
import type { OwnerClient } from '../owner/client.ts'
import { toOwnerError } from '../owner/index.ts'
import type { FoldStore } from '../tasks/folds.ts'
import type { TasksData } from '../tasks/types.ts'
import type { TasksState } from '../tasks/useTasks.ts'
import { featuresLensOf } from '../ui/reducer.ts'
import type { UiStore } from '../ui/store.ts'
import type { Apply, Drafts } from './PlanDoc.tsx'
import { PlanSession } from './PlanSession.tsx'
import { PlanningView, type Shown } from './PlanningView.tsx'
import type { PlanTarget } from './session.ts'
import {
  type SectionChip,
  type SortChip,
  type UndoWrite,
  mergeWritesOf,
  undoWritesForMove,
  undoWritesForSectionChip,
} from './sort.ts'
import { usePlan } from './usePlan.ts'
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
  /** Discuss with the Desk on the task shown in the drawer (ts-0462-ap). */
  readonly onDiscuss?: (line: string) => void
  /** The UI store that holds `screen.lens.features` for Sort. */
  readonly ui?: UiStore
  /** Starts the Sort ask over the features. */
  readonly onSort?: () => void
}

/** Reads proposal bodies in chunks of at most `TASK_BODIES_MAX` so `task.bodies` stays within the daemon cap. */
export async function readProposalBodies(
  owner: Pick<OwnerClient, 'rpc'>,
  boardId: string,
  keys: readonly string[],
): Promise<ReadonlyMap<string, string | null>> {
  const unique = [...new Set(keys)]
  const bodies = new Map<string, string | null>()
  for (let start = 0; start < unique.length; start += TASK_BODIES_MAX) {
    const chunk = unique.slice(start, start + TASK_BODIES_MAX)
    const got = await owner.rpc('task.bodies', { board: boardId, ids: chunk })
    for (const entry of got.bodies) {
      bodies.set(entry.id, entry.body ?? null)
    }
  }
  return bodies
}

/** Fetches bodies (chunked) for a `rename` or `merge` Sort chip and builds its scoped Undo writes. */
export async function prepareSectionChipUndo(
  owner: Pick<OwnerClient, 'rpc'>,
  boardId: string,
  chip: SectionChip,
  data: TasksData,
): Promise<{ readonly ok: true; readonly writes: UndoWrite[] } | { readonly ok: false; readonly error: string }> {
  const proposalKeys = [
    ...new Set(
      chip.featureIds.flatMap((id) => {
        const hash = id.lastIndexOf('#')
        return hash < 0 ? [] : [id.slice(0, hash)]
      }),
    ),
  ]
  let bodies: ReadonlyMap<string, string | null> | undefined
  if (proposalKeys.length > 0) {
    try {
      bodies = await readProposalBodies(owner, boardId, proposalKeys)
    } catch (failure) {
      return { ok: false, error: toOwnerError(failure).message }
    }
  }
  return { ok: true, writes: undoWritesForSectionChip(chip, data, bodies) }
}

/** What one board's plans hold is the board's own: another board starts again. */
export function PlanningPage(props: PlanningPageProps) {
  return <BoardPlanning key={props.boardId ?? ''} {...props} />
}

function BoardPlanning(props: PlanningPageProps) {
  const {
    owner,
    boardId,
    board = null,
    tasksPage,
    store,
    onShowQueue,
    request = null,
    onRequestTaken,
    onDiscuss,
    ui,
    onSort,
  } = props
  const sections = useSections(owner, boardId, tasksPage.updatedAt)
  const [shown, setShown] = useState<Shown>('new')
  const [selected, setSelected] = useState<string | null>(null)
  const [values, setValues] = useState<Readonly<Record<string, string>>>({})
  const [say, setSay] = useState<string | null>(null)
  const [undoSort, setUndoSort] = useState<{ readonly label: string; readonly writes: readonly UndoWrite[] } | null>(null)
  const readSortLens = () => (ui === undefined ? null : featuresLensOf(ui.get(), boardId))
  const sortLens = useSyncExternalStore(
    useCallback((listener) => (ui === undefined ? () => {} : ui.subscribe(listener)), [ui]),
    readSortLens,
    readSortLens,
  )
  const plan = usePlan(owner, boardId)
  const { start, close, open, words: started } = plan
  const { reload } = tasksPage
  const set = useCallback<Drafts['set']>((fields) => {
    setValues((held) => {
      const next = { ...held }
      for (const [name, value] of Object.entries(fields)) {
        if (value === null) delete next[name]
        else next[name] = value
      }
      return next
    })
  }, [])
  const said = useCallback(() => setSay(null), [])
  // A plan whose conversation opens is the one shown. The box's words are spent only when they started it.
  useEffect(() => {
    if (open === null) return
    setShown(open)
    if (started !== '') setValues((held) => (held.new?.trim() === started ? { ...held, new: '' } : held))
    // A plan that was just written may not be in what was read yet.
    reload()
  }, [open, started, reload])
  const show = (next: Shown) => {
    setSay(null)
    if (next !== open) close()
    setShown(next)
  }
  const apply: Apply = async (key, op, args, expectedVersion) => {
    if (boardId === null) return 'No board is open.'
    try {
      // Use the version captured when editing started so concurrent agent edits conflict instead of being overwritten (r1-A-2).
      const version =
        expectedVersion !== undefined
          ? expectedVersion
          : (await owner.rpc('task.get', { board: boardId, id: key })).task?.version
      const { result, queued } = await owner.rpc('task.apply', {
        board: boardId,
        apply: { op, id: key, ...(version ? { version } : {}), ...(args ? { args } : {}) },
      })
      if (result?.outcome === 'ok') {
        reload()
        return null
      }
      if (result?.outcome === 'refused') return result.message
      if (result?.outcome === 'conflict') return 'This changed since it was read. Try again.'
      return queued?.reason ?? 'It could not be written.'
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }
  const runRename = async (
    source: string,
    from: string,
    to: string,
    ids?: readonly string[],
  ): Promise<string | null> => {
    if (boardId === null) return 'No board is open.'
    try {
      const { result, queued } = await owner.rpc('task.apply', {
        board: boardId,
        source,
        apply: { op: 'renameSection', args: { from, to, ...(ids === undefined ? {} : { ids: [...ids] }) } },
      })
      if (result?.outcome === 'ok') {
        reload()
        return null
      }
      if (result?.outcome === 'refused') return result.message
      if (result?.outcome === 'conflict') return 'This changed since it was read. Try again.'
      return queued?.reason ?? 'It could not be written.'
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }
  const runWrites = async (writes: readonly UndoWrite[]): Promise<string | null> => {
    if (boardId === null) return 'No board is open.'
    for (const write of writes) {
      if (write.op === 'renameSection') {
        const err = await runRename(write.source, write.args.from, write.args.to, write.args.ids)
        if (err !== null) return err
        continue
      }
      try {
        const version = (await owner.rpc('task.get', { board: boardId, id: write.id })).task?.version
        const { result, queued } = await owner.rpc('task.apply', {
          board: boardId,
          apply: { op: 'moveFeature', id: write.id, ...(version ? { version } : {}), args: write.args },
        })
        if (result?.outcome === 'ok') continue
        if (result?.outcome === 'refused') return result.message
        if (result?.outcome === 'conflict') return 'This changed since it was read. Try again.'
        return queued?.reason ?? 'It could not be written.'
      } catch (failure) {
        return toOwnerError(failure).message
      }
    }
    reload()
    return null
  }
  const mergeSection = async (names: readonly string[], keep: string, source: string): Promise<string | null> => {
    for (const write of mergeWritesOf(names, keep, source)) {
      const err = await runRename(write.source, write.args.from, write.args.to)
      if (err !== null) return err
    }
    setUndoSort(null)
    return null
  }
  const applySortChip = async (chip: SortChip): Promise<string | null> => {
    if (boardId === null) return 'No board is open.'
    if (tasksPage.data === null) return 'The plan has not been read yet.'
    if (chip.kind === 'move') {
      let got: { task?: { body?: string | null; version?: string } | null }
      try {
        got = await owner.rpc('task.get', { board: boardId, id: chip.proposalKey })
      } catch (failure) {
        return toOwnerError(failure).message
      }
      const writes = undoWritesForMove(chip, tasksPage.data, got.task?.body)
      const err = await apply(
        chip.proposalKey,
        'moveFeature',
        {
          feature: chip.shortFeatureId,
          section: chip.section,
        },
        got.task?.version,
      )
      if (err !== null) return err
      setUndoSort({ label: `${chip.shortFeatureId} move`, writes })
      return null
    }
    const prepared = await prepareSectionChipUndo(owner, boardId, chip, tasksPage.data)
    if (!prepared.ok) return prepared.error
    const err = await runRename(chip.source, chip.from, chip.to)
    if (err !== null) return err
    setUndoSort({ label: `${chip.from} → ${chip.to}`, writes: prepared.writes })
    return null
  }
  const undoLastSort = async (): Promise<string | null> => {
    if (undoSort === null) return null
    const err = await runWrites(undoSort.writes)
    if (err === null) setUndoSort(null)
    return err
  }
  const closeSort = () => {
    ui?.dispatch({ type: 'user/lens_cleared', surface: 'features' })
  }
  useEffect(() => {
    if (request === null) return
    // A plan that does not start says why on the new plan's page.
    setShown(request.kind === 'proposal' ? request.key : 'new')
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
          <ListState kind="error" title="The plan could not be read." reason={tasksPage.problem} onRetry={reload} />
        )}
      </section>
    )
  }
  const every = data.corpus.length > 0 ? data.corpus : data.tasks
  const chosen = selected === null ? null : (every.find((task) => task.key === selected) ?? null)
  const talking = open !== null && open === shown
  const talk = () => start({ kind: 'proposal', key: shown })
  return (
    <div className="flex min-h-0 min-w-0 flex-1 gap-3">
      <PlanningView
        data={data}
        sections={sections}
        shown={shown}
        onShow={show}
        drafts={{ values, set }}
        onOpenTask={setSelected}
        onStart={(from) => start({ kind: 'epic', ...from })}
        starting={plan.starting}
        problem={plan.problem}
        apply={apply}
        onMergeSection={mergeSection}
        onSort={onSort}
        sortLens={sortLens}
        onCloseSort={ui === undefined ? undefined : closeSort}
        onApplySortChip={applySortChip}
        undoSortLabel={undoSort?.label ?? null}
        onUndoSort={undoSort === null ? undefined : undoLastSort}
        conversation={
          talking ? (
            <PlanSession
              key={open}
              owner={owner}
              boardId={boardId}
              proposalKey={open}
              words={plan.words}
              agent={plan.agent}
              say={say}
              onSaid={said}
            />
          ) : null
        }
        onTalk={talking ? undefined : talk}
        onAskTasks={(words) => {
          if (!talking) talk()
          setSay(words)
        }}
      />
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
          onPlan={(target: PlanTarget) => {
            setSelected(null)
            if (target.kind === 'proposal') setShown(target.key)
            start(target)
          }}
          onDiscuss={onDiscuss}
          onOpenTask={setSelected}
          onClose={() => setSelected(null)}
          onReload={reload}
        />
      )}
    </div>
  )
}
