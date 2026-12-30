// The Daemon log tab of Settings (ts-0431-nc): shows the last lines of the daemon's own log, follows new lines,
// reports every line/byte/cut/partial/redaction that was left out or altered, and renders untrusted text safely.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Callout } from '@/components/callout'
import { Button } from '@/components/ui/button'
import { formatBytes } from './CachePanel.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type { DaemonLogResultOutput } from '../owner/generated.ts'
import { shownText } from '../runs/output.ts'

/** How many lines the initial tail read asks for. */
export const DEFAULT_LOG_LINES = 200
/** Maximum lines kept in the browser window before older lines are dropped (and counted). */
export const MAX_SHOWN_LOG_LINES = 1000
/** How often the log view polls for new lines while following. */
export const DEFAULT_FOLLOW_MS = 1000

export interface DaemonLogState {
  readonly lines: readonly string[]
  readonly cursor: number
  readonly generation: number
  readonly omittedLines: number
  readonly omittedBytes: number
  readonly cutLines: number
  readonly partialBytes: number
  readonly redacted: number
  readonly reset: boolean
  readonly missing: boolean
  readonly loaded: boolean
}

export const EMPTY_DAEMON_LOG: DaemonLogState = {
  lines: [],
  cursor: 0,
  generation: 0,
  omittedLines: 0,
  omittedBytes: 0,
  cutLines: 0,
  partialBytes: 0,
  redacted: 0,
  reset: false,
  missing: false,
  loaded: false,
}

/**
 * Folds one `daemon.log` response into the view state. Every line dropped to respect `maxShown` is added to
 * `omittedLines` and `omittedBytes`, so nothing left out is ever hidden.
 */
export function applyDaemonLogPage(
  state: DaemonLogState,
  page: DaemonLogResultOutput,
  isFollow: boolean,
  maxShown = MAX_SHOWN_LOG_LINES,
): DaemonLogState {
  if (page.missing) {
    return { ...EMPTY_DAEMON_LOG, missing: true, loaded: true }
  }
  const replacing = !isFollow || page.reset
  const combined = replacing ? [...page.lines] : [...state.lines, ...page.lines]
  let droppedLines = 0
  let droppedBytes = 0
  let kept = combined
  if (combined.length > maxShown) {
    droppedLines = combined.length - maxShown
    for (const line of combined.slice(0, droppedLines)) droppedBytes += line.length + 1
    kept = combined.slice(-maxShown)
  }
  const baseOmittedLines = replacing ? 0 : state.omittedLines
  const baseOmittedBytes = replacing ? 0 : state.omittedBytes
  const baseCutLines = replacing ? 0 : state.cutLines
  const baseRedacted = replacing ? 0 : state.redacted
  return {
    lines: kept,
    cursor: page.cursor,
    generation: page.generation,
    omittedLines: baseOmittedLines + (page.omitted_lines ?? 0) + droppedLines,
    omittedBytes: baseOmittedBytes + (page.omitted_bytes ?? 0) + droppedBytes,
    cutLines: baseCutLines + (page.cut_lines ?? 0),
    partialBytes: page.partial_bytes ?? 0,
    redacted: baseRedacted + (page.redacted ?? 0),
    reset: replacing ? Boolean(page.reset) : state.reset,
    missing: false,
    loaded: true,
  }
}

/** Human-readable notices for everything the log view left out, cut, held back, or redacted. */
export function logNotices(state: DaemonLogState): string[] {
  const notices: string[] = []
  if (state.reset) {
    notices.push('The log rotated or restarted; earlier lines between may have been skipped.')
  }
  if (state.omittedLines > 0 || state.omittedBytes > 0) {
    const parts: string[] = []
    if (state.omittedLines > 0) {
      parts.push(`${state.omittedLines} ${state.omittedLines === 1 ? 'line' : 'lines'}`)
    }
    if (state.omittedBytes > 0) {
      parts.push(formatBytes(state.omittedBytes))
    }
    notices.push(`Older log content not shown: ${parts.join(', ')}.`)
  }
  if (state.cutLines > 0) {
    notices.push(`${state.cutLines} long ${state.cutLines === 1 ? 'line was' : 'lines were'} cut (marked inline).`)
  }
  if (state.partialBytes > 0) {
    notices.push(
      `${formatBytes(state.partialBytes)} of an unfinished line ${state.partialBytes === 1 ? 'is' : 'are'} held back until complete.`,
    )
  }
  if (state.redacted > 0) {
    notices.push(
      `${state.redacted} secret-shaped ${state.redacted === 1 ? 'value was' : 'values were'} redacted.`,
    )
  }
  return notices
}

export interface DaemonLogTabProps {
  readonly owner: OwnerClient
  readonly maxLines?: number
  readonly followMs?: number
  readonly maxShown?: number
}

export function DaemonLogTab({
  owner,
  maxLines = DEFAULT_LOG_LINES,
  followMs = DEFAULT_FOLLOW_MS,
  maxShown = MAX_SHOWN_LOG_LINES,
}: DaemonLogTabProps) {
  const [state, setState] = useState<DaemonLogState>(EMPTY_DAEMON_LOG)
  const [following, setFollowing] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const listRef = useRef<HTMLOListElement>(null)
  const loadingRef = useRef(false)
  const cursorRef = useRef<{ cursor: number; generation: number; loaded: boolean }>({
    cursor: 0,
    generation: 0,
    loaded: false,
  })
  cursorRef.current = { cursor: state.cursor, generation: state.generation, loaded: state.loaded }

  const fetchPage = useCallback(
    async (mode: 'tail' | 'follow') => {
      if (loadingRef.current) return
      loadingRef.current = true
      setBusy(true)
      try {
        const isFollow = mode === 'follow' && cursorRef.current.loaded
        const params = isFollow
          ? {
              max_lines: maxLines,
              after: cursorRef.current.cursor,
              generation: cursorRef.current.generation,
            }
          : { max_lines: maxLines }
        const result = await owner.rpc('daemon.log', params)
        setState((prev) => applyDaemonLogPage(prev, result, isFollow, maxShown))
        setError(null)
      } catch (failure) {
        setError(toOwnerError(failure).message)
      } finally {
        loadingRef.current = false
        setBusy(false)
      }
    },
    [owner, maxLines, maxShown],
  )

  useEffect(() => {
    void fetchPage('tail')
  }, [fetchPage])

  useEffect(() => {
    if (!following) return
    const timer = setInterval(() => {
      if (cursorRef.current.loaded) void fetchPage('follow')
    }, followMs)
    return () => clearInterval(timer)
  }, [following, followMs, fetchPage])

  useLayoutEffect(() => {
    if (following && listRef.current !== null) {
      listRef.current.scrollTop = listRef.current.scrollHeight
    }
  }, [following, state.lines.length, state.cursor])

  const notices = logNotices(state)

  return (
    <section aria-label="Daemon log" className="flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="text-sm font-semibold">Daemon log</h3>
        <div className="ml-auto flex items-center gap-2">
          <Button
            type="button"
            size="sm"
            variant={following ? 'secondary' : 'outline'}
            aria-pressed={following}
            onClick={() => setFollowing((now) => !now)}
          >
            {following ? 'Following' : 'Follow new lines'}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={busy}
            onClick={() => void fetchPage('tail')}
          >
            Reload tail
          </Button>
        </div>
      </div>

      {error === null ? null : (
        <Callout tone="error" role="alert" className="p-3 text-sm">
          {`Could not read the daemon log: ${error}`}
        </Callout>
      )}

      {notices.length === 0 ? null : (
        <ul aria-label="Log notices" className="flex flex-col gap-1 rounded-md border bg-muted/40 px-3 py-2 text-xs text-muted-foreground">
          {notices.map((notice) => (
            <li key={notice}>{notice}</li>
          ))}
        </ul>
      )}

      {state.loaded && state.missing ? (
        <p className="text-sm text-muted-foreground">No daemon log file yet.</p>
      ) : state.loaded && state.lines.length === 0 ? (
        <p className="text-sm text-muted-foreground">The daemon log is empty.</p>
      ) : (
        <ol
          ref={listRef}
          aria-label="Daemon log lines"
          tabIndex={0}
          className="flex max-h-96 flex-col gap-0.5 overflow-y-auto rounded-md border bg-card p-3 font-mono text-xs"
          onScroll={(event) => {
            const el = event.currentTarget
            const nearBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 8
            if (!nearBottom && following) setFollowing(false)
          }}
        >
          {state.lines.map((line, idx) => (
            <li key={`${state.generation}:${idx}`} className="whitespace-pre-wrap wrap-anywhere">
              {shownText(line)}
            </li>
          ))}
        </ol>
      )}

      {following || !state.loaded || state.lines.length === 0 ? null : (
        <div>
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => {
              setFollowing(true)
              if (listRef.current !== null) listRef.current.scrollTop = listRef.current.scrollHeight
              void fetchPage('follow')
            }}
          >
            Jump to the newest lines
          </Button>
        </div>
      )}
    </section>
  )
}
