// The window's side of `desk.sync` (ts-0498-hb): tells the daemon what the person shares of the screen, and takes the
// focus the Desk asked for.
import { useEffect, useRef } from 'react'
import type { OwnerClient } from '../owner/index.ts'
import type { DeskSyncResultOutput } from '../owner/generated.ts'
import type { SharedScreenContext } from './context.ts'

/** How often a focus the Desk asked for is looked for. */
const SYNC_MS = 2_000

export function useDeskSync(
  owner: OwnerClient,
  boardId: string | null,
  screen: SharedScreenContext | null,
  onFocus: (boardId: string, focus: NonNullable<DeskSyncResultOutput['focus']>) => void,
): void {
  const take = useRef(onFocus)
  take.current = onFocus
  // Compared by what it says, since it is made again at each draw.
  const said = JSON.stringify(
    screen === null
      ? null
      : {
          page: screen.page,
          view: screen.viewName,
          tasks: screen.visibleTaskKeys,
          open_task: screen.openTaskKey,
          open_run: screen.openRunId,
        },
  )
  useEffect(() => {
    if (boardId === null) return
    let left = false
    const sync = () => {
      owner.rpc('desk.sync', { board: boardId, screen: JSON.parse(said) }).then(
        ({ focus }) => {
          if (!left && focus !== null) take.current(boardId, focus)
        },
        // A daemon that restarts or predates the method fails here; the next tick asks again.
        () => {},
      )
    }
    sync()
    const timer = setInterval(sync, SYNC_MS)
    return () => {
      left = true
      clearInterval(timer)
    }
  }, [owner, boardId, said])
}
