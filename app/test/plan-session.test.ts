import { describe, expect, test } from 'vitest'
import { planTargetOf, planTitle } from '../src/planning/session.ts'
import { loadTasks } from '../src/tasks/load.ts'
import { planningWorld } from './support/planning-world.ts'

describe('Plan…', () => {
  test('names the proposal by the first line of the words, or by what it is about', () => {
    expect(planTitle('  Search ranking\nand more', 'Board UI')).toBe('Search ranking')
    expect(planTitle('', 'Board UI')).toBe('Plan: Board UI')
    expect(planTitle('x'.repeat(200), 'Board UI')).toHaveLength(80)
  })

  test('opens a proposal as it is, and plans a task in its epic', async () => {
    const data = await loadTasks(planningWorld().owner, 'b-alpha', null)
    const proposal = data.corpus.find((task) => task.kind === 'proposal')!
    expect(planTargetOf(proposal)).toEqual({ kind: 'proposal', key: proposal.key })
    const task = data.corpus.find((each) => each.kind !== 'proposal' && each.collections.length > 0)!
    expect(planTargetOf(task)).toMatchObject({ kind: 'epic', epic: task.collections[0] })
    expect(planTargetOf({ ...task, collections: [] })).toBeNull()
  })
})
