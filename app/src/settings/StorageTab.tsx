// The Storage tab of Settings (ts-0560-cc): what the board uses on disk. Its toolchain cache and the folders of its
// runs that are over, each with its size and a button that asks first and says what goes. `workspace.disk` is read each
// time the tab opens, not with the page: sizing a large cache takes a while. One that cannot be cleared says why.
import { useCallback, useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { ListState } from '../components/list-state.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type { WorkspaceDiskResultOutput } from '../owner/generated.ts'
import { formatBytes } from './CachePanel.tsx'
import { ConfirmWindow } from './ConfirmWindow.tsx'
import { EcosystemSettings } from './EcosystemCaches.tsx'
import { ImportedSessions } from '../runs/ImportedSessions.tsx'

export interface StorageTabProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly loadingDelayMs?: number
}

/** What a person is asked to clear: the cache (no run), or one run's folders. */
interface Target {
  readonly run?: string
  readonly bytes: number
}

export function StorageTab({ owner, boardId, loadingDelayMs }: StorageTabProps) {
  const [disk, setDisk] = useState<WorkspaceDiskResultOutput | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  const [target, setTarget] = useState<Target | null>(null)

  const load = useCallback(async () => {
    setFailed(null)
    try {
      setDisk(await owner.rpc('workspace.disk', { board: boardId }))
    } catch (failure) {
      setFailed(toOwnerError(failure).message)
    }
  }, [owner, boardId])
  useEffect(() => {
    void load()
  }, [load])

  // The daemon's words when it refused, or null.
  const clear = async ({ run }: Target): Promise<string | null> => {
    try {
      const result = await owner.rpc('workspace.clear', { board: boardId, run })
      if (result.outcome === 'refused') return result.message
    } catch (failure) {
      return toOwnerError(failure).message
    }
    void load()
    return null
  }

  if (failed !== null) {
    return (
      <div className="p-4">
        <ListState kind="error" title="The sizes could not be read." reason={failed} onRetry={() => void load()} />
      </div>
    )
  }
  if (disk === null) {
    return (
      <div className="p-4">
        <ListState kind="loading" label="Measuring the disk use" delayMs={loadingDelayMs} />
      </div>
    )
  }
  const { cache, runs } = disk
  return (
    <div className="flex flex-col gap-4 p-4">
      <EcosystemSettings owner={owner} boardId={boardId} />
      <ImportedSessions owner={owner} boardId={boardId} />
      <section aria-label="Toolchain cache" className="flex flex-col gap-2">
        <h3 className="text-sm font-semibold">Toolchain cache</h3>
        {cache === undefined || cache === null ? (
          <p className="text-muted-foreground">This board has no cache. The next run makes one.</p>
        ) : (
          <Row
            name="Cargo and pnpm caches"
            bytes={cache.bytes}
            blocked={cache.blocked}
            action="Clear cache…"
            onClear={() => setTarget({ bytes: cache.bytes })}
          />
        )}
      </section>
      <section aria-label="Run folders" className="flex flex-col gap-2">
        <h3 className="text-sm font-semibold">Folders of runs that are over</h3>
        {runs.length === 0 ? (
          <p className="text-muted-foreground">No run has folders left.</p>
        ) : (
          <ul className="flex flex-col gap-2">
            {runs.map((run) => (
              <li key={run.run}>
                <Row
                  name={run.run}
                  detail={run.workflow}
                  bytes={run.bytes}
                  blocked={run.blocked}
                  action="Clear folders…"
                  onClear={() => setTarget({ run: run.run, bytes: run.bytes })}
                />
              </li>
            ))}
          </ul>
        )}
      </section>
      {target === null ? null : (
        <ConfirmWindow
          title={target.run === undefined ? 'Clear the toolchain cache?' : `Clear the folders of ${target.run}?`}
          confirm={target.run === undefined ? 'Clear cache' : 'Clear folders'}
          onConfirm={() => clear(target)}
          onClosed={() => setTarget(null)}
        >
          <p>
            {target.run === undefined
              ? "This board's cargo, pnpm and build caches go. The next run makes them again, which can take minutes."
              : 'The logs, output, temporary files, and any leftover worktree folder of this run go. Its commits and its record are kept.'}
          </p>
          <p className="text-muted-foreground">Size: {formatBytes(target.bytes)}</p>
        </ConfirmWindow>
      )}
    </div>
  )
}

function Row({
  name,
  detail,
  bytes,
  blocked,
  action,
  onClear,
}: {
  name: string
  detail?: string
  bytes: number
  blocked?: string | null
  action: string
  onClear: () => void
}) {
  return (
    <div className="flex items-center gap-3 rounded-md border px-3 py-2">
      <span className="grow">
        <b>{name}</b>
        {detail === undefined ? null : <span className="ml-2 text-xs text-muted-foreground">{detail}</span>}
        {blocked == null ? null : <span className="block text-xs text-muted-foreground">Kept: {blocked}</span>}
      </span>
      <span className="tabular-nums">{formatBytes(bytes)}</span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={blocked != null}
        aria-label={`${action.replace('…', '')} of ${name}`}
        onClick={onClear}
      >
        {action}
      </Button>
    </div>
  )
}
