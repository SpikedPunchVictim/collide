// The person's snapshots of the board, for the view menu and the chip (ts-0204-ea): the list, Save snapshot, Open and
// Delete. The list is read again when the board changes, after a save or a delete, and when the menu is opened. It is
// the person's own files, so in defaults mode the daemon refuses it, and that is said in the menu's words.
import { useCallback, useEffect, useMemo, useState } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import { toOwnerError } from '../owner/index.ts'
import type { UiStore } from '../ui/store.ts'
import type { Lens } from '../ui/state.ts'
import { type SnapshotEntry, deleteSnapshot, loadSnapshots, openSnapshot, saveSnapshot } from './snapshots.ts'

export interface SnapshotsState {
  /** The snapshots of the board, newest first. Empty until they are read. */
  readonly entries: readonly SnapshotEntry[]
  /** The daemon's sentences about files it could not read as a snapshot. */
  readonly problems: readonly string[]
  /** Why the list could not be read, or null. */
  readonly why: string | null
  /** Reads the list again, as when the menu is opened. */
  readonly reload: () => void
  /** Writes the lens as the snapshot `name`, and lists it. A refusal is the words it throws. */
  readonly save: (lens: Lens, name: string, overwrite: boolean) => Promise<void>
  /** Draws a snapshot's lens again on the Tasks page. */
  readonly open: (name: string) => Promise<void>
  readonly remove: (name: string) => Promise<void>
}

interface Listed {
  readonly boardId: string
  readonly entries: readonly SnapshotEntry[]
  readonly problems: readonly string[]
  readonly why: string | null
}

/** `scope` is the Tasks page's scope (`tasksScopeOf`): an opened snapshot is drawn for the view that is shown. */
export function useSnapshots(owner: OwnerClient, boardId: string | null, ui: UiStore, scope: string): SnapshotsState {
  const [listed, setListed] = useState<Listed | null>(null)
  const [count, setCount] = useState(0)
  useEffect(() => {
    if (boardId === null) return
    let current = true
    loadSnapshots(owner, boardId).then(
      (found) => current && setListed({ boardId, entries: found.snapshots, problems: found.problems, why: null }),
      (failure: unknown) =>
        current && setListed({ boardId, entries: [], problems: [], why: toOwnerError(failure).message }),
    )
    return () => {
      current = false
    }
  }, [owner, boardId, count])
  const reload = useCallback(() => setCount((was) => was + 1), [])
  const save = useCallback(
    async (lens: Lens, name: string, overwrite: boolean) => {
      if (boardId === null) throw new Error('no board is open')
      await saveSnapshot(owner, boardId, name, lens, overwrite)
      reload()
    },
    [owner, boardId, reload],
  )
  const open = useCallback(
    async (name: string) => {
      if (boardId === null) return
      const opened = await openSnapshot(owner, boardId, name)
      ui.dispatch({ type: 'user/tasks_scoped', scope })
      ui.dispatch({ type: 'user/snapshot_opened', name: opened.name, lens: opened.lens, savedAt: opened.savedAt })
    },
    [owner, boardId, ui, scope],
  )
  const remove = useCallback(
    async (name: string) => {
      if (boardId === null) return
      await deleteSnapshot(owner, boardId, name)
      reload()
    },
    [owner, boardId, reload],
  )
  const here = listed !== null && listed.boardId === boardId ? listed : null
  return useMemo(
    () => ({
      entries: here?.entries ?? [],
      problems: here?.problems ?? [],
      why: here?.why ?? null,
      reload,
      save,
      open,
      remove,
    }),
    [here, reload, save, open, remove],
  )
}
