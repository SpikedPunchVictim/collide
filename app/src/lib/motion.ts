// Shared motion helpers over the CSS tokens in `app/src/index.css` (ts-0496-pj).
import { useEffect, useRef, useState } from 'react'

/** Above this many simultaneous changes in one update, individual card/row animations are skipped. */
export const MAX_ANIMATED_CHANGES = 8

/** Whether the user prefers reduced motion. Safe in environments without `matchMedia`. */
export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

/** Reads a duration token in milliseconds from `:root`, falling back to `fallback`. */
export function readDurationMs(name: string, fallback: number): number {
  if (typeof window === 'undefined' || typeof document === 'undefined') return fallback
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  if (raw.endsWith('ms')) {
    const parsed = parseFloat(raw)
    return Number.isFinite(parsed) ? parsed : fallback
  }
  if (raw.endsWith('s')) {
    const parsed = parseFloat(raw)
    return Number.isFinite(parsed) ? parsed * 1000 : fallback
  }
  return fallback
}

/** Reads an easing token from `:root`, falling back to `fallback`. */
export function readEase(name: string, fallback: string): string {
  if (typeof window === 'undefined' || typeof document === 'undefined') return fallback
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return raw !== '' ? raw : fallback
}

/**
 * Returns `true` briefly after `key` changes following the initial mount, so a run's state badge can ease its change
 * without pulsing every row on first load.
 */
export function useStateChanged(key: string): boolean {
  const prev = useRef(key)
  const [changed, setChanged] = useState(false)
  useEffect(() => {
    if (prev.current === key) return
    prev.current = key
    if (prefersReducedMotion()) return
    setChanged(true)
    const ms = Math.min(300, readDurationMs('--dur-normal', 200))
    const timer = setTimeout(() => setChanged(false), ms + 40)
    return () => clearTimeout(timer)
  }, [key])
  return changed
}
