// Prompt-cache expiry countdown badge and cold-resume handoff selector for Queue cards (ts-0324-rn).
// Surfaces remaining warm TTL (`<10m` warning highlight) so the owner can answer before expiry, and defaults expired
// resumes to a fresh session with a deterministic handoff note rather than a costly cold transcript rewrite.
import { Badge } from '@/components/ui/badge'
import { dollarsWords } from './budget.ts'
import type { QueueItem } from './types.ts'

/** Below 10 minutes remaining, highlight the countdown so the owner can answer before cache expiry. */
export const CACHE_WARN_SECS = 600

export type CacheFreshness = 'warm' | 'expiring' | 'cold'

export interface CacheDisplay {
  readonly freshness: CacheFreshness
  readonly label: string
}

export function describeCacheWindow(cache: QueueItem['cache']): CacheDisplay | null {
  if (cache == null) return null
  const secs = Math.max(0, Math.floor(cache.warm_secs_left))
  const cost =
    cache.resume_cost != null && cache.resume_cost.currency === 'USD'
      ? ` · ${dollarsWords(cache.resume_cost.amount)} to resume`
      : ''
  if (secs === 0) {
    return { freshness: 'cold', label: `Cache cold${cost} · fresh handoff recommended` }
  }
  const mins = Math.max(1, Math.ceil(secs / 60))
  if (secs < CACHE_WARN_SECS) {
    return { freshness: 'expiring', label: `Cache expiring · ${mins}m left${cost}` }
  }
  return { freshness: 'warm', label: `Cache warm · ${mins}m left${cost}` }
}

/** Plain-word summary of a usage-limit reset timestamp. */
export function formatResetTime(resetMs: number, nowMs = Date.now()): string {
  const leftMs = resetMs - nowMs
  if (leftMs <= 0) return 'Reset time reached — the run resumes automatically.'
  const mins = Math.max(1, Math.ceil(leftMs / 60_000))
  const clock = new Date(resetMs).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
  return `Resets at ${clock} (in ${mins}m). The run resumes automatically.`
}

export function CacheBadge({ cache }: { readonly cache: QueueItem['cache'] }) {
  const info = describeCacheWindow(cache)
  if (info === null) return null
  const variant =
    info.freshness === 'expiring' ? 'destructive' : info.freshness === 'cold' ? 'outline' : 'secondary'
  return (
    <Badge variant={variant} data-cache-freshness={info.freshness} className="text-2xs">
      {info.label}
    </Badge>
  )
}

export type ColdResumeMode = 'fresh_handoff' | 'resume_transcript'

export interface ColdResumeToggleProps {
  readonly mode: ColdResumeMode
  readonly onChange: (mode: ColdResumeMode) => void
}

/** Shown on an expired Queue review item so the owner defaults to a fresh handoff session or opts into full resume. */
export function ColdResumeToggle({ mode, onChange }: ColdResumeToggleProps) {
  return (
    <fieldset
      aria-label="Cold resume strategy"
      className="flex flex-col gap-1.5 rounded-md border bg-muted/30 p-2.5 text-xs"
    >
      <legend className="font-medium text-foreground">Prompt cache expired — how to send back</legend>
      <label className="flex items-center gap-2">
        <input
          type="radio"
          name="cold-resume-mode"
          value="fresh_handoff"
          checked={mode === 'fresh_handoff'}
          onChange={() => onChange('fresh_handoff')}
        />
        <span>Fresh session with deterministic handoff (recommended — avoids cold transcript rewrite)</span>
      </label>
      <label className="flex items-center gap-2">
        <input
          type="radio"
          name="cold-resume-mode"
          value="resume_transcript"
          checked={mode === 'resume_transcript'}
          onChange={() => onChange('resume_transcript')}
        />
        <span>Resume full prior transcript</span>
      </label>
    </fieldset>
  )
}

/** Prefixes a re-prompt with a clear handoff marker when the owner sends back a cold session in fresh-handoff mode. */
export function formatColdReprompt(words: string, mode: ColdResumeMode, cold: boolean): string {
  const trimmed = words.trim()
  if (!cold || mode !== 'fresh_handoff') return trimmed
  return `[fresh-session handoff]\n${trimmed}`
}
