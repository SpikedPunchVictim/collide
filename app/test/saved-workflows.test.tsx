// Unit and SSR tests for saved reusable workflows (ts-0505-rw).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { SavedWorkflows, missingTemplateParams } from '../src/desk/SavedWorkflows.tsx'
import { WorkflowProposalCard } from '../src/desk/WorkflowProposalCard.tsx'
import type { WorkflowProposal } from '../src/desk/workflow-proposal.ts'

const template = {
  name: 'ship-feature',
  steps: [{ name: 'build', model_alias: 'fast', instruction: 'Ship {{feature}} on {{branch}}', extra: {} }],
  params: ['feature', 'branch'],
  last_outcome: 'ended done ($0.40)',
}

const proposal: WorkflowProposal = {
  name: 'Ship feature',
  steps: [
    {
      id: 's1',
      name: 'Build',
      agent: 'builder',
      modelAlias: 'fast',
      instruction: 'Ship {{feature}}',
      state: 'pending',
    },
  ],
  blockedTasks: [],
  budgetUsd: 6,
  grants: ['push:github.com'],
  knownAliases: ['fast'],
  validationErrors: [],
}

describe('SavedWorkflows', () => {
  test('reports missing params until every declared param is filled', () => {
    expect(missingTemplateParams(template, {})).toEqual(['feature', 'branch'])
    expect(missingTemplateParams(template, { feature: 'auth' })).toEqual(['branch'])
    expect(missingTemplateParams(template, { feature: 'auth', branch: 'main' })).toEqual([])
  })

  test('offers no Use button where a saved workflow cannot be launched', () => {
    const html = renderToString(<SavedWorkflows templates={[template]} />)
    expect(html).toContain('not built yet')
    expect(html).not.toContain('<button')
  })

  test('renders saved workflow name, last outcome, and params', () => {
    const html = renderToString(<SavedWorkflows templates={[template]} onUse={() => {}} />)
    expect(html).toContain('ship-feature')
    expect(html).toContain('ended done ($0.40)')
    expect(html).toContain('Params: feature, branch')
    expect(html).toContain('Use')
  })

  test('offers Save this workflow button on WorkflowProposalCard when onSave is provided', () => {
    const html = renderToString(
      <WorkflowProposalCard proposal={proposal} onChange={() => {}} onStart={() => {}} onSave={() => {}} />,
    )
    expect(html).toContain('Save this workflow')
  })
})
