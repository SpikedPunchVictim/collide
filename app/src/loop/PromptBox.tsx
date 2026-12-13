// The prompt box: a prompt makes a scratch task and starts a run on it (Stage 3c, from Stage 9a). The run stops at the
// amount in its "Stop at $" field (ts-0235-bk), so a bad amount is said beside the field and Start stays off. Its guard
// mode is a two-way choice beside that field (ts-0246-ft), with what the mode does and where it came from under it.
// What the person's own Claude settings can change in how the run asks (ts-0262-jp) is listed under them.
// "Don't wait for me" (ts-0251-fc) is a checkbox under that, off by default, with what it does in one line.
import { type FormEvent, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Textarea } from '@/components/ui/textarea'
import { largeBudgetWarning, parseBudget } from './budget.ts'
import { FLAGS_HEADING, GUARD_MODES, type GuardShown, flagParts, guardModeWords } from './guard.ts'
import type { GuardMode, Presence, UserFlag } from './types.ts'

export interface PromptBoxProps {
  /** Whether there is a repository to send it to. */
  readonly ready: boolean
  readonly sending: boolean
  /** The "Stop at $" field as typed. */
  readonly budget: string
  readonly onBudget: (text: string) => void
  /** The guard mode in force for the next launch, and where it came from. */
  readonly guard: GuardShown
  readonly onGuard: (mode: GuardMode) => void
  /** What in the person's own Claude settings can change how the run asks, for the mode shown. Often empty. */
  readonly flags: readonly UserFlag[]
  /** "Don't wait for me" (ts-0251-fc): `absent` when it is on. */
  readonly presence: Presence
  readonly onPresence: (presence: Presence) => void
  /** Starts the run. True when it started, so the box can empty. */
  readonly onStart: (prompt: string) => Promise<boolean>
}

export function PromptBox({
  ready,
  sending,
  budget,
  onBudget,
  guard,
  onGuard,
  flags,
  presence,
  onPresence,
  onStart,
}: PromptBoxProps) {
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
            Start the run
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
          <label className="flex items-center gap-2 text-sm">
            Guard
            <NativeSelect
              className="w-40"
              value={guard.mode}
              aria-describedby="guard-words"
              onChange={(e) => onGuard(e.target.value as GuardMode)}
            >
              {GUARD_MODES.map((each) => (
                <option key={each.mode} value={each.mode}>
                  {each.label}
                </option>
              ))}
            </NativeSelect>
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
        <p id="guard-words" className="text-sm text-muted-foreground">
          {guardModeWords(guard.mode)}
          {guard.source === null ? null : <span className="block">{guard.source}</span>}
        </p>
        {flags.length === 0 ? null : (
          <div className="flex flex-col gap-1">
            <p id="guard-flags-heading" className="text-sm font-medium">
              {FLAGS_HEADING}
            </p>
            <ul
              aria-labelledby="guard-flags-heading"
              className="flex list-disc flex-col gap-1 pl-5 text-sm text-muted-foreground"
            >
              {flags.map((flag, n) => (
                <li key={`${n}:${flag.kind}:${flag.name}`} className="[overflow-wrap:anywhere]">
                  {flagParts(flag).map((part, i) =>
                    part.code ? (
                      <code key={i} className="font-mono">
                        {part.text}
                      </code>
                    ) : (
                      part.text
                    ),
                  )}
                </li>
              ))}
            </ul>
          </div>
        )}
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={presence === 'absent'}
            aria-describedby="presence-words"
            onChange={(e) => onPresence(e.target.checked ? 'absent' : 'present')}
          />
          Don't wait for me
        </label>
        <p id="presence-words" className="text-sm text-muted-foreground">
          Asks are refused and the run goes on.
        </p>
      </form>
    </section>
  )
}
