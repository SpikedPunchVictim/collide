// Opt-in import of a repo's past Claude sessions as a figures-only baseline (0.13, ts-0447-mw).
// Off until the person asks; displays the exact folder it reads; removes all imported data whole; renders each
// imported session through the exact same PhaseDigest and BreakdownView used for runs, clearly marked as imported.
import { useEffect, useMemo, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { TooltipProvider } from '@/components/ui/tooltip'
import { ListState } from '../components/list-state.tsx'
import { whenWords } from '../lib/format.ts'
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

export interface SessionDetail {
  readonly run: string
  readonly record: RunRecordResultOutput
  readonly allCalls: RunCallsResultOutput
  readonly shownCalls: RunCallsResultOutput
}

export interface ImportedSessionsSnapshot {
  readonly state: BoardImportsResultOutput | null
  readonly failed: string | null
  readonly busy: boolean
  readonly openRun: string | null
  readonly filters: CallFilters
  readonly detail: SessionDetail | null
  readonly detailError: string | null
}

export interface ImportedSessionsController {
  get(): ImportedSessionsSnapshot
  subscribe(listener: (snapshot: ImportedSessionsSnapshot) => void): () => void
  load(): Promise<void>
  runImport(): Promise<void>
  removeAll(): Promise<string | null>
  pick(run: string): Promise<void>
  setFilters(filters: CallFilters): Promise<void>
}

export function createImportedSessions(owner: OwnerClient, boardId: string): ImportedSessionsController {
  let snapshot: ImportedSessionsSnapshot = {
    state: null,
    failed: null,
    busy: false,
    openRun: null,
    filters: NO_FILTERS,
    detail: null,
    detailError: null,
  }
  let detailSeq = 0
  const listeners = new Set<(next: ImportedSessionsSnapshot) => void>()

  const update = (patch: Partial<ImportedSessionsSnapshot>) => {
    snapshot = { ...snapshot, ...patch }
    for (const listener of listeners) listener(snapshot)
  }

  const refreshDetail = async (run: string, filters: CallFilters) => {
    const seq = ++detailSeq
    update({ detailError: null })
    try {
      const [record, allCalls, shownCalls] = await Promise.all([
        owner.rpc('run.record', { run }),
        owner.rpc('run.calls', callParams(run, null, NO_FILTERS)),
        owner.rpc('run.calls', callParams(run, null, filters)),
      ])
      if (seq === detailSeq && snapshot.openRun === run) {
        update({ detail: { run, record, allCalls, shownCalls } })
      }
    } catch (failure) {
      if (seq === detailSeq && snapshot.openRun === run) {
        update({ detailError: toOwnerError(failure).message })
      }
    }
  }

  const load = async () => {
    detailSeq++
    update({ failed: null, openRun: null, detail: null, detailError: null })
    try {
      const state = await owner.rpc('board.imports', { board: boardId })
      update({ state })
    } catch (failure) {
      update({ failed: toOwnerError(failure).message })
    }
  }

  const runImport = async () => {
    update({ busy: true, failed: null })
    try {
      const next = await owner.rpc('board.import_sessions', { board: boardId })
      const currentRun = snapshot.openRun
      if (currentRun !== null && next.sessions.some((s) => s.run === currentRun)) {
        update({ state: next, detail: null, detailError: null })
        await refreshDetail(currentRun, snapshot.filters)
      } else {
        detailSeq++
        update({ state: next, openRun: null, detail: null, detailError: null })
      }
    } catch (failure) {
      update({ failed: toOwnerError(failure).message })
    } finally {
      update({ busy: false })
    }
  }

  const removeAll = async (): Promise<string | null> => {
    try {
      const next = await owner.rpc('board.remove_imports', { board: boardId })
      detailSeq++
      update({ state: next, openRun: null, detail: null, detailError: null })
      return null
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }

  const pick = async (run: string) => {
    const nextRun = snapshot.openRun === run ? null : run
    update({ openRun: nextRun, filters: NO_FILTERS, detail: null, detailError: null })
    if (nextRun === null) {
      detailSeq++
      return
    }
    await refreshDetail(nextRun, NO_FILTERS)
  }

  const setFilters = async (filters: CallFilters) => {
    update({ filters })
    if (snapshot.openRun !== null) {
      await refreshDetail(snapshot.openRun, filters)
    }
  }

  return {
    get: () => snapshot,
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    load,
    runImport,
    removeAll,
    pick,
    setFilters,
  }
}

export function ImportedSessions({ owner, boardId }: ImportedSessionsProps) {
  const controller = useMemo(() => createImportedSessions(owner, boardId), [owner, boardId])
  const [snap, setSnap] = useState<ImportedSessionsSnapshot>(() => controller.get())
  const [confirmRemove, setConfirmRemove] = useState(false)

  useEffect(() => {
    setSnap(controller.get())
    const unsub = controller.subscribe(setSnap)
    void controller.load()
    return unsub
  }, [controller])

  const { state, failed, busy, openRun, filters, detail, detailError } = snap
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
        <ListState
          kind="error"
          title="Could not read past sessions."
          reason={failed}
          onRetry={() => void controller.load()}
        />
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
          onImport={() => void controller.runImport()}
          onAskRemove={() => setConfirmRemove(true)}
          onPick={(run) => void controller.pick(run)}
          onFilters={(next) => void controller.setFilters(next)}
        />
      )}
      {confirmRemove && state !== null ? (
        <ConfirmWindow
          title="Remove all imported past sessions?"
          confirm="Remove all imported"
          onConfirm={() => controller.removeAll()}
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
            const when = session.started_ms == null ? 'unknown start' : whenWords(session.started_ms, Date.now())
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
