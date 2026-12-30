import { describe, expect, test } from 'vitest'
import { EMPTY_DAEMON_LOG, applyDaemonLogPage, logNotices } from '../src/settings/DaemonLogTab.tsx'

describe('daemon log state and omission notices', () => {
  test('applies initial tail and reports omitted lines, bytes, cuts, partials, and redactions', () => {
    const state = applyDaemonLogPage(
      EMPTY_DAEMON_LOG,
      {
        lines: ['10 alpha', '11 token=[redacted]'],
        cursor: 40,
        generation: 7,
        truncated: true,
        omitted_lines: 3,
        omitted_bytes: 120,
        cut_lines: 1,
        partial_bytes: 9,
        redacted: 2,
        reset: false,
        missing: false,
      },
      false,
    )
    expect(state.lines).toEqual(['10 alpha', '11 token=[redacted]'])
    const notices = logNotices(state)
    expect(notices).toEqual([
      'Older log content not shown: 3 lines, 120 B.',
      '1 long line was cut (marked inline).',
      '9 B of an unfinished line are held back until complete.',
      '2 secret-shaped values were redacted.',
    ])
  })

  test('counts lines dropped to enforce maxShown when following', () => {
    const first = applyDaemonLogPage(
      EMPTY_DAEMON_LOG,
      {
        lines: ['a', 'bb'],
        cursor: 5,
        generation: 1,
        truncated: false,
        omitted_lines: 0,
        omitted_bytes: 0,
        cut_lines: 0,
        partial_bytes: 0,
        redacted: 0,
        reset: false,
        missing: false,
      },
      false,
      2,
    )
    const second = applyDaemonLogPage(
      first,
      {
        lines: ['ccc'],
        cursor: 9,
        generation: 1,
        truncated: false,
        omitted_lines: 0,
        omitted_bytes: 0,
        cut_lines: 0,
        partial_bytes: 0,
        redacted: 0,
        reset: false,
        missing: false,
      },
      true,
      2,
    )
    expect(second.lines).toEqual(['bb', 'ccc'])
    expect(second.omittedLines).toBe(1)
    expect(second.omittedBytes).toBe(2) // 'a\n'
    expect(logNotices(second)).toContain('Older log content not shown: 1 line, 2 B.')
  })

  test('replaces buffer and announces reset on rotation', () => {
    const before = applyDaemonLogPage(
      EMPTY_DAEMON_LOG,
      {
        lines: ['old-1', 'old-2'],
        cursor: 12,
        generation: 1,
        truncated: false,
        omitted_lines: 0,
        omitted_bytes: 0,
        cut_lines: 0,
        partial_bytes: 0,
        redacted: 0,
        reset: false,
        missing: false,
      },
      false,
    )
    const after = applyDaemonLogPage(
      before,
      {
        lines: ['new-1'],
        cursor: 6,
        generation: 2,
        truncated: true,
        omitted_lines: 0,
        omitted_bytes: 12,
        cut_lines: 0,
        partial_bytes: 0,
        redacted: 0,
        reset: true,
        missing: false,
      },
      true,
    )
    expect(after.lines).toEqual(['new-1'])
    expect(after.generation).toBe(2)
    expect(logNotices(after)[0]).toContain('rotated or restarted')
  })

  test('handles missing log file cleanly', () => {
    const state = applyDaemonLogPage(
      EMPTY_DAEMON_LOG,
      {
        lines: [],
        cursor: 0,
        generation: 0,
        truncated: false,
        omitted_lines: 0,
        omitted_bytes: 0,
        cut_lines: 0,
        partial_bytes: 0,
        redacted: 0,
        reset: false,
        missing: true,
      },
      false,
    )
    expect(state.missing).toBe(true)
    expect(state.loaded).toBe(true)
    expect(logNotices(state)).toEqual([])
  })
})
