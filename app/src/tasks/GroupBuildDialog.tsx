// Group build dialog (ts-0558-ms): shows selected tasks in dependency order, left-out non-ready tasks, unselected
// blockers with an Add button, workflow, concurrency cap, and one spending cap for all. Starts via `group.start`.
import { type FormEvent, useEffect, useId, useMemo, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Callout } from '@/components/callout'
import { WINDOW } from '../frame/LocateWindow.tsx'
import { parseBudget } from '../loop/budget.ts'
import type { OwnerClient } from '../owner/client.ts'
import { toOwnerError } from '../owner/index.ts'
import { WORKFLOW_OPTIONS } from '../runs/LaunchDialog.tsx'
import { type SelectableTask, buildGroupPreview } from './selection.ts'

export interface GroupBuildDialogProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly selectedKeys: ReadonlySet<string>
  readonly allTasks: readonly SelectableTask[]
  readonly onAddBlocker: (key: string) => void
  readonly onStarted: () => void
  readonly onClosed: () => void
}

export function GroupBuildDialog({
  owner,
  boardId,
  selectedKeys,
  allTasks,
  onAddBlocker,
  onStarted,
  onClosed,
}: GroupBuildDialogProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const workflowId = useId()
  const capId = useId()
  const budgetId = useId()
  const [workflow, setWorkflow] = useState<string>(WORKFLOW_OPTIONS[0].id)
  const [capText, setCapText] = useState('2')
  const [budgetText, setBudgetText] = useState('10')
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    const element = dialog.current
    if (element !== null && !element.open) {
      if (typeof element.showModal === 'function') element.showModal()
      else element.setAttribute('open', '')
    }
  }, [])

  const preview = useMemo(() => buildGroupPreview(selectedKeys, allTasks), [selectedKeys, allTasks])
  const capTrimmed = capText.trim()
  const cap = /^\d+$/.test(capTrimmed) ? Number(capTrimmed) : Number.NaN
  const capValid = Number.isInteger(cap) && cap >= 1
  const budget = parseBudget(budgetText)
  const canSubmit = !submitting && preview.ordered.length > 0 && capValid && !('problem' in budget)

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (!canSubmit) return
    setSubmitting(true)
    setError(null)
    try {
      await owner.rpc('group.start', {
        board: boardId,
        tasks: preview.ordered.map((task) => ({
          key: task.key,
          status: task.category,
          blocked_by: [...task.blockedBy],
        })),
        cap,
        workflow,
        ...(!('problem' in budget) && budget.usd !== null ? { budget_usd: budget.usd } : {}),
        presence: 'present',
      })
      onStarted()
    } catch (failure: unknown) {
      setError(toOwnerError(failure).message)
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <dialog ref={dialog} aria-labelledby={titleId} onClose={onClosed} className={WINDOW}>
      <form onSubmit={submit} className="flex flex-col gap-3 text-sm">
        <div>
          <h2 id={titleId} className="text-base font-semibold">
            {`Build ${preview.ordered.length} tasks`}
          </h2>
          <p className="text-xs text-muted-foreground">
            Tasks run in dependency order under the concurrency cap.
          </p>
        </div>

        {preview.ordered.length === 0 ? (
          <p className="text-xs text-muted-foreground">No ready tasks are selected.</p>
        ) : (
          <ol aria-label="Run order" className="flex max-h-40 flex-col gap-1 overflow-y-auto rounded-md border p-2 text-xs">
            {preview.ordered.map((task, idx) => (
              <li key={task.key} className="flex items-baseline justify-between gap-2">
                <span className="truncate font-medium">{`${idx + 1}. ${task.title}`}</span>
                <span className="shrink-0 font-mono text-muted-foreground">
                  {task.blockedBy.length > 0 ? `waits on ${task.blockedBy.join(', ')}` : 'ready now'}
                </span>
              </li>
            ))}
          </ol>
        )}

        {preview.leftOut.length === 0 ? null : (
          <p className="text-xs text-muted-foreground">
            {`Left out (not ready): ${preview.leftOut.map((t) => `${t.title} (${t.category})`).join(', ')}.`}
          </p>
        )}

        {preview.missingBlockers.length === 0 ? null : (
          <Callout tone="warning" className="flex flex-col gap-1.5 p-2.5 text-xs">
            <span>Some selected tasks wait on tasks not selected:</span>
            <div className="flex flex-wrap gap-1.5">
              {preview.missingBlockers.map((key) => (
                <Button key={key} type="button" variant="outline" size="sm" onClick={() => onAddBlocker(key)}>
                  {`Add ${key}`}
                </Button>
              ))}
            </div>
          </Callout>
        )}

        <div className="grid grid-cols-3 gap-2">
          <div className="flex flex-col gap-1">
            <label htmlFor={workflowId} className="text-xs text-muted-foreground">
              Workflow
            </label>
            <NativeSelect id={workflowId} value={workflow} onChange={(e) => setWorkflow(e.target.value)}>
              {WORKFLOW_OPTIONS.map((opt) => (
                <option key={opt.id} value={opt.id}>
                  {opt.id}
                </option>
              ))}
            </NativeSelect>
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={capId} className="text-xs text-muted-foreground">
              At once
            </label>
            <Input id={capId} inputMode="numeric" value={capText} onChange={(e) => setCapText(e.target.value)} />
            {capValid ? null : <span className="text-xs text-destructive">Enter a whole number ≥ 1</span>}
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={budgetId} className="text-xs text-muted-foreground">
              Total cap $
            </label>
            <Input id={budgetId} inputMode="decimal" value={budgetText} onChange={(e) => setBudgetText(e.target.value)} />
            {'problem' in budget ? <span className="text-xs text-destructive">{budget.problem}</span> : null}
          </div>
        </div>

        {error === null ? null : (
          <Callout tone="error" role="alert" className="p-2 text-xs">
            {error}
          </Callout>
        )}

        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={onClosed} disabled={submitting}>
            Cancel
          </Button>
          <Button type="submit" disabled={!canSubmit}>
            {submitting ? 'Starting…' : `Start ${preview.ordered.length} tasks`}
          </Button>
        </div>
      </form>
    </dialog>
  )
}
