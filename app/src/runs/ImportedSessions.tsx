// Opt-in import of a repo's past Claude sessions as a figures-only baseline (0.13, ts-0447-mw).
// Off until the person asks; displays the exact folder it reads; removes all imported data whole; renders each
// imported session through the exact same PhaseDigest and BreakdownView used for runs, clearly marked as imported.
import { useCallback, useEffect, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { TooltipProvider } from '@/components/ui/tooltip'
import { ListState } from '../components/list-state.tsx'
import { ConfirmWindow } from '../settings/ConfirmWindow.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type {
  BoardImportsResultOutput,
  ImportedSessionSummaryOutput,
  RunCallsResultOutput,
  RunRecordResultOutput,
} from '../owner/generated.ts'
import { BreakdownView } from './Breakdown.tsx'
import { type CallFilters, NO_FILTERS, callParams } from './breakdown.ts'
import { PhaseDigest } from './PhasePanel.tsx'

export interface ImportedSessionsProps {
  readonly owner: OwnerClient
  readonly boardId: string
}

interface SessionDetail {
  readonly run: string
  readonly record: RunRecordResultOutput
  readonly allCalls: RunCallsResultOutput
  readonly shownCalls: RunCallsResultOutput
}

export function ImportedSessions({ owner, boardId }: ImportedSessionsProps) {
  const [state, setState] = useState<BoardImportsResultOutput | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [confirmRemove, setConfirmRemove] = useState(false)
  const [openRun, setOpenRun] = useState<string | null>(null)
  const [filters, setFilters] = useState<CallFilters>(NO_FILTERS)
  const [detail, setDetail] = useState<SessionDetail | null>(null)
  const [detailError, setDetailError] = useState<string | null>(null)

  const load = useCallback(async () => {
    setFailed(null)
    try {
      setState(await owner.rpc('board.imports', { board: boardId }))
    } catch (failure) {
      setFailed(toOwnerError(failure).message)
    }
  }, [owner, boardId])

  useEffect(() => {
    setOpenRun(null)
    setDetail(null)
    void load()
  }, [load])

  useEffect(() => {
    if (openRun === null) {
      setDetail(null)
      setDetailError(null)
      return
    }
    let gone = false
    setDetailError(null)
    void Promise.all([
      owner.rpc('run.record', { run: openRun }),
      owner.rpc('run.calls', callParams(openRun, null, NO_FILTERS)),
      owner.rpc('run.calls', callParams(openRun, null, filters)),
    ]).then(
      ([record, allCalls, shownCalls]) => {
        if (!gone) setDetail({ run: openRun, record, allCalls, shownCalls })
      },
      (failure) => {
        if (!gone) setDetailError(toOwnerError(failure).message)
      },
    )
    return () => {
      gone = true
    }
  }, [owner, openRun, filters])

  const runImport = async () => {
    setBusy(true)
    setFailed(null)
    try {
      setState(await owner.rpc('board.import_sessions', { board: boardId }))
    } catch (failure) {
      setFailed(toOwnerError(failure).message)
    } finally {
      setBusy(false)
    }
  }

  const removeAll = async (): Promise<string | null> => {
    try {
      const next = await owner.rpc('board.remove_imports', { board: boardId })
      setState(next)
      setOpenRun(null)
      setDetail(null)
      return null
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }

  const picked = state?.sessions.find((s) => s.run === openRun) ?? null

  return (
    <section aria-label="Imported past Claude sessions" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="text-sm font-semibold">Past Claude sessions</h3>
        <Badge variant="outline" className="text-xs">
          {state?.enabled ? 'Imported' : 'Off'}
        </Badge>
      </div>
      {failed === null ? null : (
        <ListState kind="error" title="Could not read past sessions." reason={failed} onRetry={() => void load()} />
      )}
      {state === null ? (
        failed === null ? <ListState kind="loading" label="Checking past sessions folder" /> : null
      ) : (
        <ImportedSessionsView
          state={state}
          busy={busy}
          picked={picked}
          detail={detail}
          detailError={detailError}
          filters={filters}
          onImport={() => void runImport()}
          onAskRemove={() => setConfirmRemove(true)}
          onPick={(run) => {
            setFilters(NO_FILTERS)
            setOpenRun((current) => (current === run ? null : run))
          }}
          onFilters={setFilters}
        />
      )}
      {confirmRemove && state !== null ? (
        <ConfirmWindow
          title="Remove all imported past sessions?"
          confirm="Remove all imported"
          onConfirm={removeAll}
          onClosed={() => setConfirmRemove(false)}
        >
          <p>
            All {state.sessions.length} imported session{state.sessions.length === 1 ? '' : 's'} and every figure read
            from them will be removed from Collide&apos;s store. Your Claude transcripts in{' '}
            <code className="font-mono text-xs">{state.folder}</code> are untouched.
          </p>
        </ConfirmWindow>
      ) : null}
    </section>
  )
}

export function ImportedSessionsView({
  state,
  busy,
  picked,
  detail,
  detailError,
  filters,
  onImport,
  onAskRemove,
  onPick,
  onFilters,
}: {
  readonly state: BoardImportsResultOutput
  readonly busy: boolean
  readonly picked: ImportedSessionSummaryOutput | null
  readonly detail: SessionDetail | null
  readonly detailError: string | null
  readonly filters: CallFilters
  readonly onImport: () => void
  readonly onAskRemove: () => void
  readonly onPick: (run: string) => void
  readonly onFilters: (filters: CallFilters) => void
}) {
  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-muted-foreground">
        {state.enabled
          ? 'Imported as a figures-only baseline. Prompts, replies and tool text are never stored.'
          : 'Off until you ask. Reads figures only (usage, timings, tool names, command shapes, compactions); never stores prompt, reply or tool text.'}
      </p>
      <p className="text-xs text-muted-foreground">
        Folder:{' '}
        <code className="font-mono text-xs">{state.folder === '' ? 'HOME is not set' : state.folder}</code>
        {state.folder === ''
          ? null
          : state.folder_exists
            ? ` (${state.available_files} transcript file${state.available_files === 1 ? '' : 's'})`
            : ' (not found)'}
      </p>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={busy || !state.folder_exists || state.available_files === 0}
          onClick={onImport}
        >
          {busy ? 'Importing…' : state.enabled ? 'Re-import past sessions' : 'Import past sessions'}
        </Button>
        {state.sessions.length === 0 ? null : (
          <Button type="button" variant="outline" size="sm" disabled={busy} onClick={onAskRemove}>
            Remove all imported…
          </Button>
        )}
      </div>
      {state.sessions.length === 0 ? null : (
        <ul aria-label="Imported sessions" className="flex flex-col gap-2">
          {state.sessions.map((session) => {
            const active = picked?.run === session.run
            const costText =
              session.cost_usd == null
                ? 'cost unreported'
                : `$${session.cost_usd.toFixed(4)} est. (card ${session.rate_card_date})`
            const when = session.started_ms == null ? 'unknown start' : new Date(session.started_ms).toLocaleString()
            const notes = [
              session.model ?? null,
              costText,
              session.skipped_lines > 0 ? `${session.skipped_lines} torn line${session.skipped_lines === 1 ? '' : 's'} skipped` : null,
              session.unknown_records > 0 ? `${session.unknown_records} unknown record${session.unknown_records === 1 ? '' : 's'}` : null,
            ].filter(Boolean)
            return (
              <li key={session.run} className="flex flex-col gap-2 rounded-md border px-3 py-2">
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant="outline" className="text-xs">
                    Imported
                  </Badge>
                  <span className="font-medium text-xs">{session.file_name}</span>
                  <span className="text-xs text-muted-foreground">{when}</span>
                  <span className="grow text-right text-xs text-muted-foreground">{notes.join(' · ')}</span>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    aria-expanded={active}
                    onClick={() => onPick(session.run)}
                  >
                    {active ? 'Hide figures' : 'Show figures'}
                  </Button>
                </div>
                {active ? (
                  detailError !== null ? (
                    <ListState kind="error" title="Could not read imported session." reason={detailError} />
                  ) : detail === null || detail.run !== session.run ? (
                    <ListState kind="loading" label="Loading session figures" />
                  ) : (
                    <ImportedSessionFigures session={session} detail={detail} filters={filters} onFilters={onFilters} />
                  )
                ) : null}
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}

function ImportedSessionFigures({
  session,
  detail,
  filters,
  onFilters,
}: {
  readonly session: ImportedSessionSummaryOutput
  readonly detail: SessionDetail
  readonly filters: CallFilters
  readonly onFilters: (filters: CallFilters) => void
}) {
  const phaseName = detail.record.phases?.[0]?.phase ?? 'session'
  return (
    <div className="flex flex-col gap-3 pt-1">
      <PhaseDigest
        phase={{
          name: phaseName,
          kind: 'agent',
          round: 1,
          instances: [],
          gate_results: {},
          started_ms: session.started_ms ?? undefined,
          ended_ms: session.ended_ms ?? undefined,
        }}
        commands={detail.allCalls.calls.filter((call) => call.command != null)}
        report={null}
        diff={{ base: '', head: '', files: [], collapsed: [], more: 0 }}
        problem={null}
        record={detail.record}
        onOpenFile={() => {}}
      />
      {detail.allCalls.calls.length === 0 ? null : (
        <TooltipProvider>
          <BreakdownView
            all={detail.allCalls}
            shown={detail.shownCalls}
            phase={phaseName}
            filters={filters}
            onFilters={onFilters}
            onOpenCall={() => {}}
          />
        </TooltipProvider>
      )}
    </div>
  )
}
