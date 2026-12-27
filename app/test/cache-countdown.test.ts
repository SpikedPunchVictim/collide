// View tests for usage limits, cache time/cost, and blocked prompts (ts-0394-we).
import { describe, expect, test } from 'vitest'
import { describeCacheWindow, formatResetTime } from '../src/loop/CacheCountdown.tsx'

describe('describeCacheWindow', () => {
  test('shows warm, expiring soon, and cold states with optional resume cost', () => {
    expect(describeCacheWindow(null)).toBeNull()
    expect(
      describeCacheWindow({ warm_secs_left: 900, resume_cost: { amount: 1.3, currency: 'USD' } }),
    ).toEqual({
      freshness: 'warm',
      label: 'Cache warm · 15m left · $1.30 to resume',
    })
    expect(
      describeCacheWindow({ warm_secs_left: 120, resume_cost: { amount: 0.45, currency: 'USD' } }),
    ).toEqual({
      freshness: 'expiring',
      label: 'Cache expiring · 2m left · $0.45 to resume',
    })
    expect(
      describeCacheWindow({ warm_secs_left: 0, resume_cost: { amount: 2.1, currency: 'USD' } }),
    ).toEqual({
      freshness: 'cold',
      label: 'Cache cold · $2.10 to resume · fresh handoff recommended',
    })
  })
})

describe('formatResetTime', () => {
  test('reports time remaining before reset and automatic resume once passed', () => {
    const now = Date.UTC(2026, 11, 27, 12, 0, 0)
    expect(formatResetTime(now + 12 * 60_000, now)).toContain('in 12m')
    expect(formatResetTime(now + 12 * 60_000, now)).toContain('resumes automatically')
    expect(formatResetTime(now - 1000, now)).toBe('Reset time reached — the run resumes automatically.')
  })
})
