// Toolchain cache disk-usage display with Refresh and Clear controls for Settings (ts-0334-qs).
import { useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'

export interface ToolchainCacheEntry {
  readonly folder: string
  readonly bytes: number
  readonly modifiedMs?: number | null
}

export interface ToolchainCacheStats {
  readonly board: string
  readonly totalBytes: number
  readonly lastModifiedMs?: number | null
  readonly entries: readonly ToolchainCacheEntry[]
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = bytes
  let idx = 0
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024
    idx++
  }
  return idx === 0 ? `${Math.round(value)} B` : `${value.toFixed(1)} ${units[idx]}`
}

export interface CachePanelProps {
  readonly stats: ToolchainCacheStats
  readonly hasActiveRun: boolean
  readonly onRefresh: () => Promise<string | null>
  readonly onClear: () => Promise<string | null>
}

export function CachePanel({ stats, hasActiveRun, onRefresh, onClear }: CachePanelProps) {
  const [busy, setBusy] = useState<'refresh' | 'clear' | null>(null)
  const [problem, setProblem] = useState<string | null>(null)

  const run = async (kind: 'refresh' | 'clear', fn: () => Promise<string | null>) => {
    setBusy(kind)
    setProblem(null)
    try {
      const err = await fn()
      if (err !== null) setProblem(err)
    } finally {
      setBusy(null)
    }
  }

  return (
    <section aria-label="Toolchain cache" className="flex flex-col gap-3 rounded-lg border p-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-foreground">Board toolchain cache</h3>
          <p className="text-muted-foreground">
            Private per-board Cargo and pnpm caches cloned from your host caches.
          </p>
        </div>
        <Badge variant="secondary">{formatBytes(stats.totalBytes)}</Badge>
      </div>

      <ul className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {stats.entries.map((entry) => (
          <li key={entry.folder} className="flex flex-col rounded border bg-muted/20 p-2">
            <span className="font-mono text-muted-foreground">{entry.folder}</span>
            <span className="font-medium text-foreground">{formatBytes(entry.bytes)}</span>
          </li>
        ))}
      </ul>

      {hasActiveRun ? (
        <p className="text-muted-foreground">
          Refresh and Clear are paused while a run on this board is active.
        </p>
      ) : null}

      {problem === null ? null : (
        <p role="alert" className="text-destructive">
          {problem}
        </p>
      )}

      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={hasActiveRun || busy !== null}
          onClick={() => void run('refresh', onRefresh)}
        >
          {busy === 'refresh' ? 'Refreshing…' : 'Refresh from host caches'}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={hasActiveRun || busy !== null || stats.totalBytes === 0}
          onClick={() => void run('clear', onClear)}
        >
          {busy === 'clear' ? 'Clearing…' : 'Clear cache'}
        </Button>
      </div>
    </section>
  )
}
