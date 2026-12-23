// Phase checkpoints and one-click rewind controls for Tracks (ts-0328-ev): exposes each phase's `start_head..end_head`
// commit range and offers two-step rewind confirmation while the run is paused (ts-0399-wn).
import { useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { RunSummary } from '../loop/types.ts'

export interface PhaseCheckpointsProps {
  readonly run: RunSummary
  readonly onRewind?: (commit: string) => Promise<void>
  /** The run's last rewind, from its record. */
  readonly rewound?: { readonly commit: string; readonly restore: string } | null
}

export function shortSha(sha: string | null | undefined): string {
  if (sha == null || sha.trim() === '') return '—'
  return sha.slice(0, 7)
}

export function PhaseCheckpoints({ run, onRewind, rewound }: PhaseCheckpointsProps) {
  const [confirmCommit, setConfirmCommit] = useState<{ commit: string; at: string; undone: readonly string[] } | null>(null)
  const [busy, setBusy] = useState(false)
  const paused = run.state.state === 'paused'
  const checkpoints = run.phases.filter((p) => p.start_head != null || p.end_head != null)

  const labelOf = (phase: RunSummary['phases'][number]) =>
    phase.round > 1 ? `${phase.name} · r${phase.round}` : phase.name

  if (checkpoints.length === 0 && rewound == null) return null

  const performRewind = async () => {
    if (confirmCommit === null || onRewind === undefined) return
    setBusy(true)
    try {
      await onRewind(confirmCommit.commit)
      setConfirmCommit(null)
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card aria-label="Phase checkpoints">
      <CardHeader>
        <CardTitle>
          <h3 className="text-sm font-semibold">Phase checkpoints</h3>
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-2 text-xs">
        <ul className="flex flex-col gap-2">
          {checkpoints.map((phase, idx) => {
            const label = labelOf(phase)
            // A phase that has not ended has one checkpoint: where it started.
            const toStart = phase.end_head == null
            const target = phase.end_head ?? phase.start_head
            const range = `${shortSha(phase.start_head)}..${shortSha(phase.end_head)}`
            const canRewind = paused && target != null && onRewind !== undefined
            return (
              <li
                key={`${phase.name}-${phase.round}-${idx}`}
                className="flex flex-wrap items-center justify-between gap-2 rounded-md border p-2.5"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant="outline" className="text-2xs">
                    {label}
                  </Badge>
                  <code className="font-mono text-muted-foreground">{range}</code>
                </div>
                <div className="flex items-center gap-2">
                  {toStart ? <span className="text-muted-foreground">Not finished</span> : null}
                  {canRewind ? (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={busy}
                      onClick={() =>
                        setConfirmCommit({
                          commit: target,
                          at: toStart ? `the start of ${label}` : `the end of ${label}`,
                          undone: checkpoints.slice(toStart ? idx : idx + 1).map(labelOf),
                        })
                      }
                    >
                      {toStart ? 'Rewind to start' : 'Rewind here'}
                    </Button>
                  ) : null}
                </div>
              </li>
            )
          })}
        </ul>
        {paused && confirmCommit !== null ? (
          <div
            role="group"
            aria-label="Confirm checkpoint rewind"
            className="flex flex-col gap-2 rounded-md border bg-muted/40 p-2.5"
          >
            <p>
              Rewind the run’s branch to <strong>{confirmCommit.at}</strong> (
              <code className="font-mono">{shortSha(confirmCommit.commit)}</code>)?
            </p>
            <p>
              This undoes every commit after it
              {confirmCommit.undone.length === 0 ? '' : ` (the work of ${confirmCommit.undone.join(', ')})`}, and all
              uncommitted changes and new files. A safety ref keeps them. The agent’s session is not rewound.
            </p>
            <div className="flex gap-2">
              <Button type="button" variant="destructive" size="sm" disabled={busy} onClick={() => void performRewind()}>
                Confirm rewind
              </Button>
              <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => setConfirmCommit(null)}>
                Cancel
              </Button>
            </div>
          </div>
        ) : null}
        {rewound == null ? null : (
          <div role="status" className="flex flex-col gap-1">
            <p>
              Rewound to <code className="font-mono">{shortSha(rewound.commit)}</code>. To get back what was there
              before, run:
            </p>
            <code className="break-all font-mono select-all">{rewound.restore}</code>
          </div>
        )}
      </CardContent>
    </Card>
  )
}
