// Unit tests for Launch Preview task quality preflight and success-criteria check (ts-0327-bd).
import { describe, expect, test } from 'vitest'
import {
  draftSuccessCriteria,
  hasSuccessCriteria,
  runTaskPreflight,
} from '../src/runs/preflight.ts'

describe('Launch Preview task quality preflight', () => {
  test('detects missing or empty ## Success criteria on review workflows', () => {
    expect(hasSuccessCriteria('## Goal\nShip it.')).toBe(false)
    expect(hasSuccessCriteria('## Success criteria\n\n## Tests\n- unit')).toBe(false)
    expect(hasSuccessCriteria('## Success criteria\n- Works end-to-end.\n')).toBe(true)

    const missing = runTaskPreflight({
      workflow: 'collide/review',
      title: 'Add feature',
      body: '## Goal\nDo work.',
      links: [],
      branch: 'main',
    })
    expect(missing.map((w) => w.code)).toEqual(['missing_criteria'])

    // Quick workflow does not warn on missing acceptance criteria.
    const quick = runTaskPreflight({
      workflow: 'collide/quick',
      title: 'Add feature',
      body: '## Goal\nDo work.',
      links: [],
      branch: 'main',
    })
    expect(quick).toEqual([])
  })

  test('flags open blocked-by items, broken links, and detached HEAD', () => {
    const warnings = runTaskPreflight({
      workflow: 'collide/review',
      title: 'Ship UI',
      body: '## Success criteria\n- Renders cleanly.',
      links: [
        { type: 'blocked-by', dir: 'out', to: 'plan:ts-1', targetCategory: 'ready' },
        { type: 'blocked-by', dir: 'out', to: 'plan:ts-2', targetCategory: 'done' },
        { type: 'informs', dir: 'out', to: 'plan:ts-missing', targetCategory: null },
      ],
      branch: 'HEAD',
    })
    expect(warnings.map((w) => w.code)).toEqual(['open_blockers', 'broken_links', 'detached_branch'])
    expect(warnings[0]!.detail).toContain('plan:ts-1')
    expect(warnings[0]!.detail).not.toContain('plan:ts-2')
    expect(warnings[1]!.detail).toContain('plan:ts-missing')
    expect(warnings[2]!.severity).toBe('blocking')
  })

  test('does not take the tasks that wait on this one for its blockers', () => {
    const warnings = runTaskPreflight({
      workflow: 'collide/quick',
      title: 'First of a chain',
      body: null,
      links: [{ type: 'blocked-by', dir: 'in', to: 'plan:ts-later', targetCategory: 'ready' }],
      branch: 'main',
    })
    expect(warnings).toEqual([])
  })

  test('passes clean tasks with zero warnings', () => {
    const clean = runTaskPreflight({
      workflow: 'collide/review',
      title: 'Clean task',
      body: '## Goal\nAll set.\n\n## Success criteria\n- Verified by tests.',
      links: [{ type: 'blocked-by', dir: 'out', to: 'plan:ts-0', targetCategory: 'done' }],
      branch: 'main',
    })
    expect(clean).toEqual([])
  })

  test('draftSuccessCriteria produces valid ## Success criteria bullets from title and goal', () => {
    const drafted = draftSuccessCriteria(
      'Cache countdown badge',
      '## Goal\nSurface TTL warnings before prompt cache expires. More details follow.',
    )
    expect(hasSuccessCriteria(drafted)).toBe(true)
    expect(drafted).toContain('Cache countdown badge')
    expect(drafted).toContain('Surface TTL warnings before prompt cache expires.')
  })
})
