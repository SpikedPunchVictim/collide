// The task drawer, which lies over the page's right side on every page (ts-0184-hv, ts-0557-pn; 0.11, Task drawer): it
// reads the selected task, keeps which parts are folded and how wide it is across tasks, and closes on Escape or on a
// click outside it. Its edge is dragged, or moved by the arrow keys (named in `../frame/actions.ts`), or reset by a
// double-click. The width is set with a CSS variable, which the content security policy allows; the drawing itself is
// `DrawerView`.
import type { PlanTarget } from '../planning/session.ts'
import {
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  type RefObject,
  useContext,
  useEffect,
  useRef,
  useState,
} from 'react'
import { useKeptStore } from '../defaults/mode.ts'
import { type FoldStore } from '../tasks/folds.ts'
import type { TasksData, Task } from '../tasks/types.ts'
import { actionForKey } from '../frame/actions.ts'
import type { OwnerClient } from '../owner/client.ts'
import { toOwnerError } from '../owner/index.ts'
import { openIncludedQuestionsOf } from '../planning/model.ts'
import { useOfferRuling } from '../runs/ruling-offer.tsx'
import {
  type DrawerQuestionAnswer,
  WaitingQuestionsContext,
  waitingQuestionsForTask,
} from '../runs/questions.ts'
import type { QueueItem } from '../loop/types.ts'
import type { DiffTarget } from './changes.ts'
import { DiffWindow } from './DiffWindow.tsx'
import { DrawerView } from './DrawerView.tsx'
import { Operations } from './Operations.tsx'
import { readShut, toggleShut } from './folds.ts'
import { decisionsOf } from './decisions.ts'
import { useDecisionBodies, useTaskGet } from './load.ts'
import type { BoardNote } from './types.ts'
import { useChanges } from './useChanges.ts'
import {
  BIG_STEP,
  DEFAULT_WIDTH,
  MIN_WIDTH,
  STEP,
  clampWidth,
  maxWidth,
  readWidth,
  writeWidth,
} from './width.ts'

export interface DrawerProps {
  readonly owner: OwnerClient
  readonly boardId: string
  /** The task as the board lists it. */
  readonly shown: Task
  readonly data: TasksData
  readonly board: BoardNote | null
  /** When the Tasks page last changed: the drawer reads its task again with it. */
  readonly stamp: number | null
  /** Where folds and the width are kept. The webview's own, unless a test gives another. */
  readonly store?: FoldStore | null
  /** Shows the Queue tab, which a decision's "Answer in the Queue" asks for. With none, the part has no button. */
  readonly onShowQueue?: () => void
  /** Opens the Launch preview dialog for a ready task (Stage 9a). */
  readonly onLaunch?: (task: { readonly key: string; readonly title: string; readonly status: string }) => void
  readonly onOpenTask: (key: string) => void
  readonly onClose: () => void
  /** The path back through the drawer (`Crumbs`), drawn at the top of the header. With none, no bar. */
  readonly crumbs?: ReactNode
  /** Plan… on the task or proposal shown (ts-0433-fz). */
  readonly onPlan?: (target: PlanTarget) => void
  /** Discuss with the Desk on the task shown (ts-0462-ap). */
  readonly onDiscuss?: (line: string) => void
  /** Drawn in the page's own column, with no overlay. */
  readonly inline?: boolean
  /** Reloads board tasks after an inline decision or proposal accept. */
  readonly onReload?: () => void
}

const roomNow = () => (typeof window === 'undefined' ? 1280 : window.innerWidth)

/** The width the person set, held within what the window allows, and the window's own width to hold it by. */
function useWidth(store: FoldStore | null) {
  const [want, setWant] = useState(() => readWidth(store) ?? DEFAULT_WIDTH)
  const [room, setRoom] = useState(roomNow)
  useEffect(() => {
    const onResize = () => setRoom(roomNow())
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])
  const set = (next: number, keep: boolean) => {
    const width = clampWidth(next, roomNow())
    setWant(width)
    if (keep) writeWidth(store, width)
  }
  return { width: clampWidth(want, room), room, set }
}

/** Escape closes the drawer, unless something above it took the key: the link window, or a menu that closed. */
function useEscape(onClose: () => void) {
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return
      if (actionForKey(event.key, 'drawer') !== 'drawer-close') return
      if (document.querySelector('dialog[open]') !== null) return
      onClose()
    }
    document.addEventListener('keydown', onKey)
    return () => document.removeEventListener('keydown', onKey)
  }, [onClose])
}

/** What an outside click may land on and leave the drawer open: the Desk, which a person talks to about the task, and
 * the status bar, whose sheet opens over the page and leaves it as it was. */
const KEEPS = '[aria-label="Dock"], [data-status-bar]'
/** What lies above the drawer. While one is open, a click is its own. */
const ABOVE = 'dialog[open], [role="dialog"], [role="menu"], [role="listbox"]'

/**
 * A click outside the drawer closes it, unless that same click showed something else in it: another card, or another
 * run. So it looks once the click has been handled. A press that began inside, as a text selection does, is not one.
 */
function useOutsideClick(box: RefObject<HTMLElement | null>, shown: string, onClose: () => void) {
  const now = useRef({ shown, onClose })
  useEffect(() => {
    now.current = { shown, onClose }
  })
  useEffect(() => {
    let outside = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const onDown = (event: globalThis.PointerEvent) => {
      const at = event.target as Element
      outside =
        event.button === 0 &&
        box.current?.contains(at) === false &&
        at.closest(KEEPS) === null &&
        document.querySelector(ABOVE) === null
    }
    const onClick = () => {
      if (!outside) return
      outside = false
      const was = now.current.shown
      timer = setTimeout(() => {
        if (now.current.shown === was) now.current.onClose()
      })
    }
    document.addEventListener('pointerdown', onDown, true)
    document.addEventListener('click', onClick, true)
    return () => {
      clearTimeout(timer)
      document.removeEventListener('pointerdown', onDown, true)
      document.removeEventListener('click', onClick, true)
    }
  }, [box])
}

export interface DrawerShellProps {
  /** What it shows, by a name of its own: a click that changes it leaves the drawer open. */
  readonly shown: string
  /** Where the width is kept. */
  readonly store: FoldStore
  readonly onClose: () => void
  readonly children: ReactNode
}

/**
 * The box the drawer sits in, whichever it shows (a task, or a picked epic): over the right side of the page, with its
 * edge to drag, and Escape or a click outside it to close.
 */
export function DrawerShell({ shown, store, onClose, children }: DrawerShellProps) {
  const { width, room, set } = useWidth(store)
  const box = useRef<HTMLDivElement>(null)
  useEscape(onClose)
  useOutsideClick(box, shown, onClose)
  return (
    <div
      ref={box}
      style={{ '--drawer-w': `${width}px` } as CSSProperties}
      className={
        'drawer-in fixed top-0 right-0 bottom-8 z-40 w-(--drawer-w) shadow-modal max-[900px]:w-[min(460px,100vw)]'
      }
    >
      <Edge width={width} room={room} onSet={set} />
      {children}
    </div>
  )
}

/** Whether the open drawer should re-read `task.get` because this task's waiting questions changed. */
export function waitingQuestionsChanged(
  prev: { readonly boardId: string; readonly key: string; readonly sig: string } | null,
  boardId: string,
  key: string,
  sig: string,
): boolean {
  return prev !== null && prev.boardId === boardId && prev.key === key && prev.sig !== sig
}

/** Sends a drawer answer and always refreshes `task.get`, even on refusal (a concurrent answer may have won). */
export function createDrawerQuestionAnswerer(
  onAnswer: (item: QueueItem, answer: DrawerQuestionAnswer) => Promise<string | null>,
  onRefresh: () => void,
): (item: QueueItem, answer: DrawerQuestionAnswer) => Promise<string | null> {
  return async (item, answer) => {
    const refused = await onAnswer(item, answer)
    onRefresh()
    return refused
  }
}

export function Drawer({
  owner,
  boardId,
  shown,
  data,
  board,
  stamp,
  store,
  onShowQueue,
  onLaunch,
  onOpenTask,
  onClose,
  crumbs,
  onPlan,
  onDiscuss,
  inline = false,
  onReload,
}: DrawerProps) {
  const kept = useKeptStore(store)
  // The folds are read each time, so a change to them is seen with no state of their own to keep in step.
  const [, remember] = useState(0)
  const [questionRefresh, setQuestionRefresh] = useState(0)
  const { got, problem } = useTaskGet(owner, boardId, shown.key, stamp, questionRefresh)
  const waitingCtx = useContext(WaitingQuestionsContext)
  const waitingQuestions = waitingQuestionsForTask(boardId, shown.key, waitingCtx.runs, waitingCtx.items)
  const waitingSig = waitingQuestions.map((item) => item.id).join('\n')
  const prevWaiting = useRef<{ boardId: string; key: string; sig: string } | null>(null)
  useEffect(() => {
    const prev = prevWaiting.current
    prevWaiting.current = { boardId, key: shown.key, sig: waitingSig }
    if (waitingQuestionsChanged(prev, boardId, shown.key, waitingSig)) {
      setQuestionRefresh((count) => count + 1)
    }
  }, [boardId, shown.key, waitingSig])
  const answerQuestion =
    waitingCtx.onAnswer === undefined
      ? undefined
      : createDrawerQuestionAnswerer(waitingCtx.onAnswer, () => {
          // Refresh even on refusal: a concurrent answer may have won and recorded its answer.
          setQuestionRefresh((count) => count + 1)
          onReload?.()
        })
  const shut = readShut(kept)
  // The answers of the decisions are read with one call for the answered ones, and none for a task with no such one.
  const wanted = got === null || shut.includes('decisions') ? [] : decisionsOf(got, data, null, Date.now()).bodyKeys
  const bodies = useDecisionBodies(owner, boardId, wanted, stamp)
  // Changes is read while its part is open, for a task the daemon names (a collided key has no changes to ask for).
  const changes = useChanges(owner, boardId, shown.key, got?.task != null && !shut.includes('changes'))
  // The diff window is for one task: another task shown closes it.
  const [diff, setDiff] = useState<{ key: string; target: DiffTarget } | null>(null)
  const offerRuling = useOfferRuling()
  const answerDecision = inline
    ? async (
        key: string,
        answer: { readonly choice?: string; readonly text?: string },
      ): Promise<string | null> => {
        try {
          const read = await owner.rpc('task.get', { board: boardId, id: key })
          const version = read.task?.version
          const args: Record<string, string> =
            answer.choice !== undefined ? { choice: answer.choice } : { text: answer.text ?? '' }
          const { result, queued } = await owner.rpc('task.apply', {
            board: boardId,
            apply: { op: 'resolve', id: key, ...(version ? { version } : {}), args },
          })
          if (result?.outcome === 'ok') {
            onReload?.()
            const said = answer.choice ?? answer.text ?? ''
            offerRuling({ source: key, rule: `${read.task?.title ?? key}: ${said}` })
            return null
          }
          if (result?.outcome === 'refused') return result.message
          if (result?.outcome === 'conflict') return 'This question changed; please try again.'
          return queued?.reason ?? 'The decision could not be recorded.'
        } catch (failure) {
          return toOwnerError(failure).message
        }
      }
    : undefined
  const acceptProposal =
    shown.kind === 'proposal' && (inline || onReload !== undefined)
      ? async (): Promise<string | null> => {
          const open = openIncludedQuestionsOf(got?.task ?? shown, data)
          if (open.length > 0) {
            return `Cannot accept while open questions remain: ${open.map((q) => q.id).join(', ')}`
          }
          try {
            const version = got?.task?.version
            const { result, queued } = await owner.rpc('task.apply', {
              board: boardId,
              apply: { op: 'accept', id: shown.key, ...(version ? { version } : {}) },
            })
            if (result?.outcome === 'ok') {
              onReload?.()
              return null
            }
            if (result?.outcome === 'refused') return result.message
            if (result?.outcome === 'conflict') return 'This proposal changed; please try again.'
            return queued?.reason ?? 'The proposal could not be accepted.'
          } catch (failure) {
            return toOwnerError(failure).message
          }
        }
      : undefined
  // Beside a planning session the drawer is a column of the page: a click in the chat must not close it.
  const content = (
    <>
      <DrawerView
        shown={shown}
        got={got}
        problem={problem}
        data={data}
        board={board}
        now={Date.now()}
        shut={shut}
        changes={changes}
        bodies={bodies}
        onShowQueue={onShowQueue}
        onLaunch={onLaunch}
        onPlan={onPlan}
        onDiscuss={onDiscuss}
        operations={
          got?.task == null ? null : (
            <Operations
              key={shown.key}
              owner={owner}
              boardId={boardId}
              taskKey={shown.key}
              ops={got.ops ?? []}
              create={data.sources.find((source) => shown.key.startsWith(`${source.name}:`))?.create ?? null}
              stamp={stamp}
              onOpenTask={onOpenTask}
              onDone={onReload}
            />
          )
        }
        onAnswerDecision={answerDecision}
        onAcceptProposal={acceptProposal}
        waitingQuestions={waitingQuestions}
        questionSending={waitingCtx.sending}
        answeringQuestion={waitingCtx.answering}
        onAnswerQuestion={answerQuestion}
        onFlip={(part) => {
          toggleShut(kept, part)
          remember((count) => count + 1)
        }}
        onOpenTask={onOpenTask}
        onOpenFile={(target) => setDiff({ key: shown.key, target })}
        onClose={onClose}
        crumbs={crumbs}
      />
      {diff === null || diff.key !== shown.key ? null : (
        <DiffWindow
          key={`${shown.key}|${JSON.stringify(diff.target.source)}|${diff.target.file.path}`}
          owner={owner}
          boardId={boardId}
          task={shown.key}
          target={diff.target}
          onClosed={() => setDiff(null)}
        />
      )}
    </>
  )
  if (inline) return <div className="h-full min-h-0 min-w-0">{content}</div>
  return (
    <DrawerShell shown={shown.key} store={kept} onClose={onClose}>
      {content}
    </DrawerShell>
  )
}

interface EdgeProps {
  readonly width: number
  readonly room: number
  readonly onSet: (width: number, keep: boolean) => void
}

/** The drawer's left edge, which is a splitter: dragged, moved by the arrow keys, and reset by a double-click. */
function Edge({ width, room, onSet }: EdgeProps) {
  // Where a drag began: the pointer's place and the width then, so the drawer follows the pointer by how far it moved.
  const from = useRef<{ x: number; width: number } | null>(null)
  const widthAt = (event: PointerEvent) =>
    from.current === null ? width : from.current.width + (from.current.x - event.clientX)
  const onKeyDown = (event: KeyboardEvent) => {
    const action = actionForKey(event.key, 'drawer-edge')
    if (action === null) return
    event.preventDefault()
    const step = event.shiftKey ? BIG_STEP : STEP
    onSet(width + (action === 'drawer-wider' ? step : -step), true)
  }
  return (
    // A window splitter is focusable and takes the arrow keys; its value is on it for a reader of the page.
    // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Task drawer width"
      aria-valuemin={MIN_WIDTH}
      aria-valuemax={maxWidth(room)}
      aria-valuenow={width}
      tabIndex={0}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId)
        from.current = { x: event.clientX, width }
      }}
      onPointerMove={(event) => {
        if (from.current !== null) onSet(widthAt(event), false)
      }}
      onPointerUp={(event) => {
        if (from.current === null) return
        onSet(widthAt(event), true)
        from.current = null
      }}
      onPointerCancel={() => {
        from.current = null
      }}
      onDoubleClick={() => onSet(DEFAULT_WIDTH, true)}
      onKeyDown={onKeyDown}
      className={
        'absolute inset-y-0 -left-1.5 z-10 w-3 cursor-col-resize touch-none outline-none max-[900px]:hidden ' +
        'after:absolute after:inset-y-0 after:left-1/2 after:w-0.5 after:-translate-x-1/2 after:rounded-full ' +
        'hover:after:bg-ring focus-visible:after:bg-ring'
      }
    />
  )
}
