// Desk workflow proposal card shown before Start, plus failure recovery controls (ts-0499-dk).
// Shows steps in order, editable agent/model aliases, blocked tasks and why, editable budget, and external grants.
// Nothing starts before Start is clicked.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  type StepRecoveryAction,
  type WorkflowProposal,
  checkProposalStart,
  withBudget,
  withStepModel,
} from './workflow-proposal.ts'

export interface WorkflowProposalCardProps {
  readonly proposal: WorkflowProposal
  readonly starting?: boolean
  readonly onChange: (next: WorkflowProposal) => void
  readonly onStart: (proposal: WorkflowProposal) => void
  readonly onRecover?: (stepId: string, action: StepRecoveryAction) => void
  /** Saves this workflow as a reusable template without grants (ts-0505-rw). */
  readonly onSave?: (name: string, scope: 'personal' | 'repo') => void
}

export function WorkflowProposalCard({
  proposal,
  starting = false,
  onChange,
  onStart,
  onRecover,
  onSave,
}: WorkflowProposalCardProps) {
  const [savingOpen, setSavingOpen] = useState(false)
  const [saveName, setSaveName] = useState(proposal.name)
  const [saveScope, setSaveScope] = useState<'personal' | 'repo'>('personal')
  const detectedParams = Array.from(
    new Set(
      proposal.steps.flatMap((step) => [...step.instruction.matchAll(/\{\{([A-Za-z0-9_-]+)\}\}/g)].map((m) => m[1]!)),
    ),
  )
  const check = checkProposalStart(proposal)
  const failed = proposal.steps.find((step) => step.state === 'failed') ?? null
  return (
    <section
      aria-label="Workflow proposal"
      className="flex flex-col gap-3 rounded-lg border bg-card p-3 text-sm"
    >
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="font-semibold">{proposal.name}</h3>
        <span className="text-xs text-muted-foreground">For this launch only · no settings file changes</span>
        <label className="ml-auto flex items-center gap-1.5 text-xs">
          <span>Budget ($)</span>
          <input
            type="number"
            min={0.01}
            step={0.5}
            aria-label="Launch budget in dollars"
            value={Number.isFinite(proposal.budgetUsd) ? proposal.budgetUsd : ''}
            onChange={(event) => onChange(withBudget(proposal, Number(event.target.value)))}
            className="w-20 rounded border bg-background px-1.5 py-0.5 font-mono text-xs"
          />
        </label>
      </div>
      <ol className="flex flex-col gap-1.5">
        {proposal.steps.map((step, index) => (
          <li key={step.id} data-step={step.id} className="flex flex-wrap items-center gap-2 rounded border px-2 py-1.5">
            <span className="font-mono text-xs text-muted-foreground">{index + 1}.</span>
            <span className="font-medium">{step.name}</span>
            <span className="text-xs text-muted-foreground">{step.agent}</span>
            <select
              aria-label={`Model for ${step.name}`}
              value={step.modelAlias}
              onChange={(event) => onChange(withStepModel(proposal, step.id, event.target.value))}
              className="rounded border bg-background px-1.5 py-0.5 font-mono text-xs"
            >
              {proposal.knownAliases.includes(step.modelAlias) ? null : (
                <option value={step.modelAlias}>{`${step.modelAlias} (unknown)`}</option>
              )}
              {proposal.knownAliases.map((alias) => (
                <option key={alias} value={alias}>
                  {alias}
                </option>
              ))}
            </select>
            <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground" title={step.instruction}>
              {step.instruction}
            </span>
            {step.state === 'pending' ? null : (
              <span className="text-xs font-medium text-muted-foreground">{step.state}</span>
            )}
          </li>
        ))}
      </ol>
      {proposal.blockedTasks.length === 0 ? null : (
        <div className="rounded border bg-muted/40 p-2 text-xs">
          <div className="font-semibold">Cannot start</div>
          <ul className="mt-1 flex flex-col gap-0.5">
            {proposal.blockedTasks.map((task) => (
              <li key={task.key}>
                <span className="font-mono">{task.key}</span>
                {` — ${task.reason}`}
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="text-xs">
        <span className="font-semibold">Reaches outside this machine: </span>
        {proposal.grants.length === 0 ? (
          <span className="text-muted-foreground">none</span>
        ) : (
          <span className="font-mono">{proposal.grants.join(', ')}</span>
        )}
      </div>
      {check.reasons.length === 0 ? null : (
        <ul role="alert" className="flex flex-col gap-0.5 text-xs text-destructive">
          {check.reasons.map((reason) => (
            <li key={reason}>{reason}</li>
          ))}
        </ul>
      )}
      {failed === null ? null : (
        <div role="alert" className="flex flex-col gap-2 rounded border border-destructive/40 bg-destructive/5 p-2 text-xs">
          <p>
            <b>{`Step "${failed.name}" failed.`}</b>
            {failed.error ? ` ${failed.error}` : ''}
          </p>
          <div className="flex flex-wrap gap-1.5">
            <Button type="button" size="sm" variant="outline" onClick={() => onRecover?.(failed.id, 'again')}>
              Run again
            </Button>
            <Button type="button" size="sm" variant="outline" onClick={() => onRecover?.(failed.id, 'skip')}>
              Skip step
            </Button>
            <Button type="button" size="sm" variant="outline" onClick={() => onRecover?.(failed.id, 'change_rest')}>
              Change the rest
            </Button>
            <Button type="button" size="sm" variant="outline" onClick={() => onRecover?.(failed.id, 'stop')}>
              Stop run
            </Button>
          </div>
        </div>
      )}
      <div className="flex flex-wrap items-center justify-end gap-2">
        {onSave === undefined ? null : (
          <Button type="button" size="sm" variant="outline" onClick={() => setSavingOpen((open) => !open)}>
            Save this workflow
          </Button>
        )}
        <Button
          type="button"
          size="sm"
          disabled={starting || !check.canStart}
          onClick={() => onStart(proposal)}
        >
          {starting ? 'Starting…' : 'Start workflow'}
        </Button>
      </div>
      {onSave === undefined || !savingOpen ? null : (
        <div className="flex flex-col gap-2 rounded border bg-muted/40 p-2.5 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <label className="flex flex-1 items-center gap-1.5">
              <span>Name</span>
              <input
                type="text"
                aria-label="Saved workflow name"
                value={saveName}
                onChange={(event) => setSaveName(event.target.value)}
                className="min-w-0 flex-1 rounded border bg-background px-1.5 py-0.5 font-mono"
              />
            </label>
            <label className="flex items-center gap-1.5">
              <span>Keep in</span>
              <select
                aria-label="Where to save workflow"
                value={saveScope}
                onChange={(event) => setSaveScope(event.target.value === 'repo' ? 'repo' : 'personal')}
                className="rounded border bg-background px-1.5 py-0.5"
              >
                <option value="personal">Personal</option>
                <option value="repo">Repository</option>
              </select>
            </label>
            <Button
              type="button"
              size="sm"
              disabled={saveName.trim() === ''}
              onClick={() => {
                onSave(saveName.trim(), saveScope)
                setSavingOpen(false)
              }}
            >
              Save template
            </Button>
          </div>
          <p className="text-muted-foreground">
            {detectedParams.length === 0
              ? 'No {{param}} placeholders detected. Grants are not saved.'
              : `Values to fill in: ${detectedParams.join(', ')}. Grants are not saved.`}
          </p>
        </div>
      )}
    </section>
  )
}
