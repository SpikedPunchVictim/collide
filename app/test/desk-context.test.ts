// Unit tests for Desk screen context sharing (ts-0498-hb).
import { describe, expect, test } from 'vitest'
import { buildScreenContext, describeSharedContext } from '../src/desk/context.ts'

describe('buildScreenContext', () => {
  test('omits everything when includeContext is false', () => {
    const ctx = buildScreenContext({
      page: 'tasks',
      boardId: 'b1',
      visibleTaskKeys: ['a', 'b'],
      includeContext: false,
    })
    expect(ctx).toBeNull()
    expect(describeSharedContext(ctx)).toBe('Nothing from this screen is shared.')
  })

  test('drops private tasks unless explicitly included', () => {
    const ctx = buildScreenContext({
      page: 'tasks',
      boardId: 'b1',
      viewName: 'sprint',
      visibleTaskKeys: ['plan:ts-1', 'priv:1'],
      privateTaskKeys: new Set(['priv:1']),
      openTaskKey: 'priv:1',
      openRunId: 'run-9',
      includeContext: true,
    })
    expect(ctx).toEqual({
      page: 'tasks',
      boardId: 'b1',
      viewName: 'sprint',
      visibleTaskKeys: ['plan:ts-1'],
      openTaskKey: null,
      openRunId: 'run-9',
    })
    expect(describeSharedContext(ctx)).toBe('Sharing page: tasks, view: sprint, 1 tasks, open run: run-9.')
  })
})
