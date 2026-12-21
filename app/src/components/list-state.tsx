// The four states every list has (ts-0309-ga; note 106 of the board mock, round 16): loading, empty, error and denied.
// They never merge: the props are a union, so a list is in exactly one of them.
//
// - Loading: three grey bars shaped like rows, with hidden words for a screen reader. Drawn only once the read has
//   taken about a second (`LIST_STATE_DELAY_MS`), so a quick read draws nothing and nothing flashes.
// - Empty: one bold line saying what is missing, and a small line saying when it fills.
// - Error: a red line with Collide's own words and the reason, and Retry. Rows already read stay below it, marked as of
//   the last read.
// - Denied: a neutral note that names who must act, with the one button that does it. Not red, since nothing broke.
import { type ReactNode, useEffect, useState } from 'react'
import { Callout } from '@/components/callout'
import { Button } from '@/components/ui/button'
import { type Clock, realClock } from '../field/live.ts'
import { clockWords } from '../lib/format.ts'

/** Note 106's "about a second": how long a read runs before its loading bars are drawn. */
export const LIST_STATE_DELAY_MS = 1000

/** The widths of the loading bars, in percent, as the mock draws them. */
const BAR_WIDTHS = [82, 64, 72] as const

export type ListStateProps =
  | {
      readonly kind: 'loading'
      /** The hidden words: "Loading the queue". */
      readonly label: string
      /** The clock the delay runs on; a test passes a fake one. */
      readonly clock?: Clock
      /** How long to wait before the bars are drawn. 0 draws them at once. */
      readonly delayMs?: number
    }
  | {
      readonly kind: 'empty'
      /** What is missing, in bold. */
      readonly title: string
      /** When it fills, small. */
      readonly hint: string
    }
  | {
      readonly kind: 'error'
      /** Collide's own words, in bold: "The Queue could not be read." */
      readonly title: string
      readonly reason: string
      /** Reads the list again. Left out where a read cannot be repeated from here: no Retry is drawn. */
      readonly onRetry?: () => void
      /** When the rows below were read (ms since the epoch), or null when there are none. */
      readonly asOf?: number | null
      /** The rows already read, which stay. */
      readonly children?: ReactNode
    }
  | {
      readonly kind: 'denied'
      /** Who must act, in bold. */
      readonly title: string
      /** One line of why. */
      readonly why: string
      /** The one button that does it: "Review and trust…". */
      readonly action: string
      readonly onAction: () => void
    }

export function ListState(props: ListStateProps) {
  switch (props.kind) {
    case 'loading':
      return <LoadingState label={props.label} clock={props.clock} delayMs={props.delayMs} />
    case 'empty':
      return (
        <div data-list-state="empty" className="flex flex-col gap-0.5 px-1 py-1.5 text-sm">
          <b className="font-semibold">{props.title}</b>
          <small className="text-xs text-muted-foreground">{props.hint}</small>
        </div>
      )
    case 'error':
      return (
        <div data-list-state="error" className="flex flex-col gap-2">
          <Callout tone="error" role="alert" className="flex items-start gap-2 p-3 text-sm">
            <span className="min-w-0 flex-1">
              <b className="font-semibold">{props.title}</b>
              <br />
              {props.reason}
            </span>
            {props.onRetry === undefined ? null : (
              <Button variant="outline" size="sm" onClick={props.onRetry}>
                Retry
              </Button>
            )}
          </Callout>
          {props.children === undefined || props.children === null ? null : (
            <div className="flex flex-col gap-2">
              {props.asOf === undefined || props.asOf === null ? null : (
                <p className="text-xs text-muted-foreground">{`As of ${clockWords(props.asOf)}`}</p>
              )}
              {props.children}
            </div>
          )}
        </div>
      )
    case 'denied':
      return (
        <Callout
          data-list-state="denied"
          tone="info"
          role="note"
          className="flex items-start gap-2 p-3 text-sm"
        >
          <span className="min-w-0 flex-1">
            <b className="font-semibold">{`${props.title}.`}</b>
            <br />
            {props.why}
          </span>
          <Button variant="outline" size="sm" onClick={props.onAction}>
            {props.action}
          </Button>
        </Callout>
      )
  }
}

function LoadingState({ label, clock, delayMs }: { label: string; clock?: Clock; delayMs?: number }) {
  const shown = useAfterDelay(true, clock, delayMs)
  if (!shown) return null
  return <LoadingBars label={label} />
}

/** The bars themselves, drawn at once: what the loading state draws once its delay is over. */
export function LoadingBars({ label }: { readonly label: string }) {
  return (
    <div data-list-state="loading" role="status" aria-busy="true" className="flex flex-col gap-2 px-1 py-1.5">
      <span className="sr-only">{label}</span>
      {BAR_WIDTHS.map((width) => (
        <div key={width} className="h-3 rounded bg-foreground/10" style={{ width: `${width}%` }} />
      ))}
    </div>
  )
}

/**
 * Calls `show` once `delayMs` has passed on `clock`, unless the returned cancel runs first. 0 or less calls it at once.
 * The hook below is this, so a test drives it with a fake clock and no browser.
 */
export function startDelay(clock: Clock, delayMs: number, show: () => void): () => void {
  if (delayMs <= 0) {
    show()
    return () => {}
  }
  const handle = clock.setTimeout(show, delayMs)
  return () => clock.clearTimeout(handle)
}

/** True once `active` has held for `delayMs` (about a second by default); false again as soon as it stops. */
export function useAfterDelay(active: boolean, clock: Clock = realClock, delayMs = LIST_STATE_DELAY_MS): boolean {
  const [shown, setShown] = useState(active && delayMs <= 0)
  useEffect(() => {
    if (!active) {
      setShown(false)
      return
    }
    return startDelay(clock, delayMs, () => setShown(true))
  }, [active, clock, delayMs])
  return active && (shown || delayMs <= 0)
}
