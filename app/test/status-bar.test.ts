// Unit tests for status bar shares, drop order, missing readings, and memory warning (ts-0564-sb).
import { describe, expect, test } from 'vitest'
import { formatMetric, memoryWarning, splitShare, visibleStatusItems } from '../src/frame/status-bar.ts'

describe('status bar rules', () => {
  test('never displays missing metrics as zero', () => {
    expect(formatMetric(null, '%')).toBe('missing')
    expect(formatMetric(undefined, ' GB')).toBe('missing')
    expect(formatMetric(Number.NaN, '%')).toBe('missing')
    expect(formatMetric(42.4, '%')).toBe('42%')
  })

  test('splits total into runs share and other share', () => {
    expect(splitShare(60, 25)).toEqual({ runs: 25, other: 35 })
    expect(splitShare(60, 90)).toEqual({ runs: 60, other: 0 })
    expect(splitShare(null, 25)).toEqual({ runs: null, other: null })
  })

  test('drops optional items in fixed order while keeping pinned items', () => {
    const all = ['agents', 'branch', 'cpu', 'ram', 'disk', 'ports', 'cost', 'limit'] as const
    expect(visibleStatusItems(all, 1280)).toHaveLength(8)
    const narrow = visibleStatusItems(all, 640)
    expect(narrow).toEqual(['agents', 'cpu', 'ram', 'limit'])
    const medium = visibleStatusItems(all, 800)
    expect(medium).not.toContain('ports')
    expect(medium).not.toContain('disk')
    expect(medium).toContain('agents')
    expect(medium).toContain('cpu')
    expect(medium).toContain('ram')
    expect(medium).toContain('limit')
  })

  test('flags nearly full memory and names the heaviest run', () => {
    const calm = memoryWarning(8, 16, [{ run: 'r1', cpuPercent: 10, residentBytes: 4 }])
    expect(calm.warned).toBe(false)
    const hot = memoryWarning(14.5, 16, [
      { run: 'r1', cpuPercent: 10, residentBytes: 2 },
      { run: 'r2', cpuPercent: 50, residentBytes: 6 },
    ])
    expect(hot.warned).toBe(true)
    expect(hot.heaviestRun).toBe('r2')
    expect(memoryWarning(null, 16, [])).toEqual({ warned: false, fraction: null, heaviestRun: null })
  })
})
