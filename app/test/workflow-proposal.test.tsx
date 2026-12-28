// Unit and SSR tests for Desk workflow proposal card and failure recovery (ts-0499-dk).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { WorkflowProposalCard } from '../src/desk/WorkflowProposalCard.tsx'
import {
  type WorkflowProposal,
  applyRecoveryAction,
  checkProposalStart,
  withBudget,
  withStepModel,
} from '../src/desk/workflow-proposal.ts'

const base: WorkflowProposal = {
  name: 'Build and open PR',
  steps: [
    {
      id: 's1',
      name: 'Build',
      agent: 'builder',
      modelAlias: 'helium',
      instruction: 'Build the queued tasks',
      state: 'pending',
    },
    {
      id: 's2',
      name: 'Open PR',
      agent: 'builder',
      modelAlias: 'neon',
      instruction: 'Open a pull request with summary',
      state: 'pending',
    },
  ],
  blockedTasks: [{ key: 'plan:ts-0009-zz', reason: 'waiting on ts-0001-aa' }],
  budgetUsd: 6,
  grants: ['push:github.com'],
  knownAliases: ['helium', 'neon'],
  validationErrors: [],
}

describe('workflow proposal rules', () => {
  test('edits step model and budget on the draft only', () => {
    const edited = withBudget(withStepModel(base, 's1', 'neon'), 10)
    expect(edited.steps[0]?.modelAlias).toBe('neon')
    expect(edited.budgetUsd).toBe(10)
    expect(base.steps[0]?.modelAlias).toBe('helium')
    expect(base.budgetUsd).toBe(6)
  })

  test('refuses unknown model aliases and non-positive budget before Start', () => {
    const unknown = withStepModel(base, 's1', 'mystery')
    expect(checkProposalStart(unknown).canStart).toBe(false)
    expect(checkProposalStart(unknown).reasons[0]).toContain('mystery')
    expect(checkProposalStart(withBudget(base, 0)).canStart).toBe(false)
    expect(checkProposalStart(base).canStart).toBe(true)
  })

  test('applies failure recovery actions again, skip, change_rest, and stop', () => {
    const failed = base.steps.map((s) => (s.id === 's1' ? { ...s, state: 'failed' as const, error: 'boom' } : s))
    expect(applyRecoveryAction(failed, 's1', 'again')[0]).toMatchObject({ state: 'pending', error: null })
    expect(applyRecoveryAction(failed, 's1', 'skip')[0]).toMatchObject({ state: 'skipped', error: null })
    expect(applyRecoveryAction(failed, 's1', 'stop')[1]).toMatchObject({ state: 'skipped' })
    expect(applyRecoveryAction(failed, 's1', 'change_rest')[0]).toMatchObject({ state: 'failed' })
  })
})

describe('WorkflowProposalCard', () => {
  test('shows steps, blocked tasks, grants, and Start button before launch', () => {
    const html = renderToString(<WorkflowProposalCard proposal={base} onChange={() => {}} onStart={() => {}} />)
    expect(html).toContain('Build and open PR')
    expect(html).toContain('plan:ts-0009-zz')
    expect(html).toContain('waiting on ts-0001-aa')
    expect(html).toContain('push:github.com')
    expect(html).toContain('Start workflow')
  })

  test('disables Start and names unknown model alias', () => {
    const html = renderToString(
      <WorkflowProposalCard proposal={withStepModel(base, 's1', 'mystery')} onChange={() => {}} onStart={() => {}} />,
    )
    expect(html).toContain('mystery')
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Start workflow<\/button>/)
  })

  test('shows failure recovery choices when a step fails', () => {
    const failedProposal: WorkflowProposal = {
      ...base,
      steps: base.steps.map((s) => (s.id === 's1' ? { ...s, state: 'failed', error: 'Tests failed' } : s)),
    }
    const html = renderToString(
      <WorkflowProposalCard proposal={failedProposal} onChange={() => {}} onStart={() => {}} onRecover={() => {}} />,
    )
    expect(html).toContain('Tests failed')
    expect(html).toContain('Run again')
    expect(html).toContain('Skip step')
    expect(html).toContain('Change the rest')
    expect(html).toContain('Stop run')
  })
})
