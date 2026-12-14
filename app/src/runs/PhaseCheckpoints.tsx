// Phase checkpoints and one-click rewind controls for Tracks (ts-0328-ev): exposes each phase's `start_head..end_head`
// commit range, lets the user inspect a checkpoint's range, and offers two-step rewind confirmation when the run is
// paused or finished.
import { useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { RunSummary } from '../loop/types.ts'

export interface PhaseCheckpointsProps {
  readonly run: RunSummary
  readonly onRewind?: (commit: string, phaseName: string) => Promise<void>
}

export function shortSha(sha: string | null | undefined): string {
  if (sha == null || sha.trim() === '') return '—'
  return sha.slice(0, 7)
}

export function PhaseCheckpoints({ run, onRewind }: PhaseCheckpointsProps) {
  const [confirmCommit, setConfirmCommit] = useState<{ commit: string; phase: string } | null>(null)
  const [busy, setBusy] = useState(false)
  const isRunning = run.state.state === 'running'
  const checkpoints = run.phases.filter((p) => p.start_head != null || p.end_head != null)

  if (checkpoints.length === 0) return null

  const performRewind = async () => {
    if (confirmCommit === null || onRewind === undefined) return
    setBusy(true)
    try {
      await onRewind(confirmCommit.commit, confirmCommit.phase)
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
            const label = phase.round > 1 ? `${phase.name} · r${phase.round}` : phase.name
            const range = `${shortSha(phase.start_head)}..${shortSha(phase.end_head)}`
            const canRewind = !isRunning && phase.end_head != null && onRewind !== undefined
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
                {phase.end_head == null ? (
                  <span className="text-muted-foreground">In progress</span>
                ) : (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={!canRewind || busy}
                    title={isRunning ? 'Stop or wait for the active phase to finish before rewinding' : undefined}
                    onClick={() => setConfirmCommit({ commit: phase.end_head!, phase: label })}
                  >
                    Rewind here
                  </Button>
                )}
              </li>
            )
          })}
        </ul>
        {confirmCommit !== null ? (
          <div
            role="group"
            aria-label="Confirm checkpoint rewind"
            className="flex flex-col gap-2 rounded-md border bg-muted/40 p-2.5"
          >
            <p>
              Rewind worktree branch to <strong>{confirmCommit.phase}</strong> (
              <code className="font-mono">{shortSha(confirmCommit.commit)}</code>)? The current head is preserved in a
              safety ref so nothing is lost.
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
      </CardContent>
    </Card>
  )
}
