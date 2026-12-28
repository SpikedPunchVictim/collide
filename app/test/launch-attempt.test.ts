import { describe, expect, test, vi } from 'vitest'
import type { LaunchTaskOutcome, LaunchTaskRequest } from '../src/loop/loop.ts'
import { attemptLaunch } from '../src/runs/launch-attempt.ts'

const request = { board: 'b', task: 'plan:ts-1' } as LaunchTaskRequest

describe('attemptLaunch', () => {
  test('a refused launch fetches the preview again and does not start again', async () => {
    const onLaunch = vi.fn(async (): Promise<LaunchTaskOutcome> => ({ started: null, problems: ['review the launch again'] }))
    const refresh = vi.fn()
    const outcome = await attemptLaunch(onLaunch, request, refresh)
    expect(outcome.problems).toEqual(['review the launch again'])
    expect(refresh).toHaveBeenCalledTimes(1)
    expect(onLaunch).toHaveBeenCalledTimes(1)
  })

  test('a started run leaves the preview alone', async () => {
    const refresh = vi.fn()
    await attemptLaunch(async () => ({ started: {}, problems: [] }) as unknown as LaunchTaskOutcome, request, refresh)
    expect(refresh).not.toHaveBeenCalled()
  })
})
