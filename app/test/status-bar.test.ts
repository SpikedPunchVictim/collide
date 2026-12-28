// Unit tests for status bar shares, drop order, missing readings, and memory warning (ts-0564-sb).
import { NO_SAMPLE, openPorts, readSample } from '../src/frame/host-sample.ts'
import {
  HISTORY_MS,
  cpuPercent,
  historyLines,
  pushHistory,
  runCpuPercent,
} from '../src/frame/status-bar.ts'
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

describe('the sampled figures', () => {
  const answer = (step: number, nanos: number) => ({
    cpu_busy_ticks: step * 25,
    cpu_total_ticks: step * 100,
    cpus: 2,
    ram_used_bytes: 8,
    ram_total_bytes: 16,
    free_disk_bytes: 5,
    runs: [{ run: 'r-1', cpu_nanos: nanos, resident_bytes: 4, disk_read_bytes: 0, disk_write_bytes: 0, ports: [3000] }],
  })

  test('a fake sampler feeds the bar: shares come from the change between two readings', () => {
    const first = readSample(NO_SAMPLE, answer(1, 0), 0, true)
    expect(first.cpuPercent).toBeNull()
    expect(first.runsCpuPercent).toBeNull()
    const second = readSample(first, answer(2, 1_000_000_000), 5_000, false)
    expect(second.cpuPercent).toBe(25)
    expect(second.runsCpuPercent).toBe(10)
    expect(second.freeDiskBytes).toBe(5)
    expect(openPorts(second.runs)).toEqual([{ run: 'r-1', port: 3000 }])
    expect(second.history.at(-1)).toMatchObject({ cpu: 25, runsCpu: 10, ram: 50, runsRam: 25 })
  })

  test('what cannot be told is missing, never zero', () => {
    expect(cpuPercent({ busy: 5, total: 10 }, { busy: 5, total: 10 })).toBeNull()
    expect(runCpuPercent(10, 5, 1000, 4)).toBeNull()
    expect(openPorts([{ run: 'r', cpuPercent: null, residentBytes: 1, workCopy: null, ports: null }])).toBeNull()
  })

  test('the history keeps five minutes and a missing figure breaks its line', () => {
    const at = (atMs: number, cpu: number | null) => ({ atMs, cpu, runsCpu: null, ram: null, runsRam: null })
    expect(pushHistory([at(0, 1)], at(HISTORY_MS + 1, 2))).toHaveLength(1)
    const lines = historyLines([at(0, 0), at(1, 0), at(2, null), at(3, 100), at(4, 100)], (p) => p.cpu, 300, 60)
    expect(lines).toHaveLength(2)
  })

  test('a newly started run does not blank ports or other runs CPU share before slow sample', () => {
    const first = readSample(NO_SAMPLE, answer(1, 0), 0, true)
    const second = readSample(
      first,
      {
        ...answer(2, 1_000_000_000),
        runs: [
          { run: 'r-1', cpu_nanos: 1_000_000_000, resident_bytes: 4, disk_read_bytes: 0, disk_write_bytes: 0, ports: null },
          { run: 'r-2', cpu_nanos: 500_000_000, resident_bytes: 2, disk_read_bytes: 0, disk_write_bytes: 0, ports: null },
        ],
      },
      5_000,
      false,
    )
    expect(openPorts(second.runs)).toEqual([{ run: 'r-1', port: 3000 }])
    expect(second.runsCpuPercent).toBe(10)
    // An exited child dropping r-1's cpu_nanos below before does not blank r-2's known CPU share.
    const third = readSample(
      second,
      {
        ...answer(3, 0),
        runs: [
          { run: 'r-1', cpu_nanos: 200_000_000, resident_bytes: 4, disk_read_bytes: 0, disk_write_bytes: 0, ports: null },
          { run: 'r-2', cpu_nanos: 1_000_000_000, resident_bytes: 2, disk_read_bytes: 0, disk_write_bytes: 0, ports: null },
        ],
      },
      10_000,
      false,
    )
    expect(third.runs.find((r) => r.run === 'r-1')?.cpuPercent).toBeNull()
    expect(third.runsCpuPercent).toBe(5)
  })
})
