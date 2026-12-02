// The prompt box: a prompt makes a scratch task and starts a run on it (Stage 3c, from Stage 9a). The run stops at the
// amount in its "Stop at $" field (ts-0235-bk), so a bad amount is said beside the field and Start stays off.
import { type FormEvent, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { largeBudgetWarning, parseBudget } from './budget.ts'

export interface PromptBoxProps {
  /** Whether there is a repository to send it to. */
  readonly ready: boolean
  readonly sending: boolean
  /** The "Stop at $" field as typed. */
  readonly budget: string
  readonly onBudget: (text: string) => void
  /** Starts the run. True when it started, so the box can empty. */
  readonly onStart: (prompt: string) => Promise<boolean>
}

export function PromptBox({ ready, sending, budget, onBudget, onStart }: PromptBoxProps) {
  const [prompt, setPrompt] = useState('')
  const amount = parseBudget(budget)
  const problem = 'problem' in amount ? amount.problem : null
  const warning = largeBudgetWarning(amount)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    void onStart(prompt).then((started) => {
      if (started) setPrompt('')
    })
  }
  return (
    <section aria-labelledby="prompt-heading" className="flex flex-col gap-2">
      <h2 id="prompt-heading" className="text-lg font-semibold">
        What do you want done?
      </h2>
      <form onSubmit={submit} className="flex flex-col gap-2">
        <Textarea
          aria-label="What should the agent do?"
          placeholder="Describe the change in a sentence or two."
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
        />
        <div className="flex flex-wrap items-center gap-3">
          <Button type="submit" disabled={!ready || sending || prompt.trim() === '' || problem !== null}>
            Start
          </Button>
          <label className="flex items-center gap-2 text-sm">
            Stop at $
            <Input
              inputMode="decimal"
              className="w-24"
              value={budget}
              aria-invalid={problem !== null}
              aria-describedby={problem !== null ? 'budget-problem' : warning !== null ? 'budget-warning' : undefined}
              onChange={(e) => onBudget(e.target.value)}
            />
          </label>
          {problem === null ? null : (
            <p id="budget-problem" className="text-sm text-destructive">
              {problem}
            </p>
          )}
          {warning === null ? null : (
            <p id="budget-warning" className="text-sm text-muted-foreground">
              {warning}
            </p>
          )}
        </div>
      </form>
    </section>
  )
}
