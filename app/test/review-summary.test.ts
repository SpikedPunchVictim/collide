// Unit tests for review summary helpers (ts-0570-rs, ts-0561-lk).
import { describe, expect, test } from 'vitest'
import { hasProblemCheck, parseLookHereFirst, sortReviewChecks } from '../src/loop/review.ts'

describe('parseLookHereFirst', () => {
  test('extracts changed files with optional line numbers and reasons', () => {
    const report = [
      'Updated the guard mode options.',
      '',
      '## Look here first',
      '- `app/src/runs/LaunchDialog.tsx:242` — removed invalid modes',
      '- app/src/loop/guard.ts — reused GUARD_MODES',
      '- not/in/diff.ts:10 — should be ignored',
      '',
      '## Notes',
      '- tests passed (agent words)',
    ].join('\n')
    const changed = new Set(['app/src/runs/LaunchDialog.tsx', 'app/src/loop/guard.ts'])
    expect(parseLookHereFirst(report, changed)).toEqual([
      { path: 'app/src/runs/LaunchDialog.tsx', line: 242, reason: 'removed invalid modes' },
      { path: 'app/src/loop/guard.ts', line: null, reason: 'reused GUARD_MODES' },
    ])
  })

  test('returns empty when report is absent or has no section', () => {
    const changed = new Set(['a.ts'])
    expect(parseLookHereFirst(null, changed)).toEqual([])
    expect(parseLookHereFirst('Just did the work.', changed)).toEqual([])
  })

  test('ignores files the run did not change', () => {
    const report = '## Look here first\n- other.ts:3 — untouched\n'
    expect(parseLookHereFirst(report, new Set(['real.ts']))).toEqual([])
  })
})

describe('sortReviewChecks', () => {
  test('orders failed and not_run before passed and flags Accept it anyway', () => {
    const ordered = sortReviewChecks([
      { name: 'unit', status: 'passed' },
      { name: 'lint', status: 'not_run' },
      { name: 'typecheck', status: 'failed' },
    ])
    expect(ordered.map((c) => c.name)).toEqual(['typecheck', 'lint', 'unit'])
    expect(hasProblemCheck(ordered)).toBe(true)
    expect(hasProblemCheck([{ name: 'unit', status: 'passed' }])).toBe(false)
    expect(hasProblemCheck([])).toBe(false)
  })
})
