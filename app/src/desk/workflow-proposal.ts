// Pure model for a Desk workflow proposal card before Start and step failure recovery (ts-0499-dk).
// Nothing starts until the person presses Start, and every edit stays on this proposal only (no settings file changes).

export type StepRecoveryAction = 'again' | 'skip' | 'change_rest' | 'stop'

export interface ProposalStep {
  readonly id: string
  readonly name: string
  readonly agent: string
  readonly modelAlias: string
  readonly instruction: string
  readonly state: 'pending' | 'running' | 'done' | 'failed' | 'skipped'
  readonly error?: string | null
}

export interface BlockedTask {
  readonly key: string
  readonly reason: string
}

export interface WorkflowProposal {
  readonly name: string
  readonly steps: readonly ProposalStep[]
  readonly blockedTasks: readonly BlockedTask[]
  readonly budgetUsd: number
  readonly grants: readonly string[]
  readonly knownAliases: readonly string[]
  readonly validationErrors: readonly string[]
}

export interface ProposalStartCheck {
  readonly canStart: boolean
  readonly reasons: readonly string[]
}

/** Updates a single step's model alias without touching any saved settings file. */
export function withStepModel(proposal: WorkflowProposal, stepId: string, modelAlias: string): WorkflowProposal {
  return {
    ...proposal,
    steps: proposal.steps.map((step) => (step.id === stepId ? { ...step, modelAlias } : step)),
  }
}

/** Updates this launch's budget only (must stay a finite positive number). */
export function withBudget(proposal: WorkflowProposal, budgetUsd: number): WorkflowProposal {
  return { ...proposal, budgetUsd }
}

/** Checks whether the proposal may be started before calling the daemon. */
export function checkProposalStart(proposal: WorkflowProposal): ProposalStartCheck {
  const reasons: string[] = [...proposal.validationErrors]
  if (proposal.steps.length === 0) reasons.push('Add at least one step before starting.')
  if (!Number.isFinite(proposal.budgetUsd) || proposal.budgetUsd <= 0) {
    reasons.push('Budget must be a positive dollar amount.')
  }
  const known = new Set(proposal.knownAliases)
  for (const step of proposal.steps) {
    if (step.modelAlias.trim() === '') {
      reasons.push(`Step "${step.name}" needs a model alias.`)
    } else if (known.size > 0 && !known.has(step.modelAlias)) {
      reasons.push(`Step "${step.name}" uses unknown model alias "${step.modelAlias}".`)
    }
  }
  return { canStart: reasons.length === 0, reasons }
}

/** Applies a person's chosen recovery action to a failed step. */
export function applyRecoveryAction(
  steps: readonly ProposalStep[],
  failedStepId: string,
  action: StepRecoveryAction,
): readonly ProposalStep[] {
  if (action === 'again') {
    return steps.map((step) =>
      step.id === failedStepId ? { ...step, state: 'pending', error: null } : step,
    )
  }
  if (action === 'skip') {
    return steps.map((step) =>
      step.id === failedStepId ? { ...step, state: 'skipped', error: null } : step,
    )
  }
  if (action === 'stop') {
    const failedIndex = steps.findIndex((step) => step.id === failedStepId)
    return steps.map((step, index) =>
      failedIndex >= 0 && index > failedIndex && step.state === 'pending'
        ? { ...step, state: 'skipped', error: null }
        : step,
    )
  }
  // 'change_rest' leaves steps intact so the caller can open editing on remaining steps.
  return steps
}
