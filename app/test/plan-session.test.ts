import { describe, expect, test } from 'vitest'
import { openIncludedQuestionsOf } from '../src/planning/model.ts'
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

  test('finds open included questions that block accepting a proposal', async () => {
    const world = planningWorld()
    const base = await loadTasks(world.owner, 'b-alpha', null)
    const proposal = base.corpus.find((task) => task.kind === 'proposal')!
    const openQ = {
      ...proposal,
      key: 'plan:qu-0001-aa',
      kind: 'question',
      title: 'Which index?',
      state: { status: 'open', category: 'ready' as const },
      links: [],
    }
    const doneQ = {
      ...openQ,
      key: 'plan:qu-0002-bb',
      title: 'Settled already',
      state: { status: 'resolved', category: 'done' as const },
    }
    const withQs = {
      ...proposal,
      links: [
        { type: 'includes', to: 'qu-0001-aa' },
        { type: 'includes', to: 'qu-0002-bb' },
      ],
    }
    const data = { ...base, corpus: [...base.corpus, openQ, doneQ] }
    expect(openIncludedQuestionsOf(withQs, data)).toEqual([
      { key: 'plan:qu-0001-aa', id: 'qu-0001-aa', title: 'Which index?' },
    ])
  })
})
