// Launch preview dialog (Stage 9a; ts-0319-wy): lets the owner pick a workflow (`collide/quick` or `collide/review`),
// budget and guard mode for a board task, inspects `run.preview` live (branch, phases, implementations, task
// readiness), and starts the run via `run.start`.
import { type FormEvent, useEffect, useId, useRef, useState } from 'react'
import { Callout } from '@/components/callout'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { WINDOW } from '../frame/LocateWindow.tsx'
import { parseBudget } from '../loop/budget.ts'
import { DEFAULT_GUARD_MODE, GUARD_MODES, guardModeWords, guardSourceWords } from '../loop/guard.ts'
import type { LaunchTaskOutcome, LaunchTaskRequest } from '../loop/loop.ts'
import type { GuardMode, Presence } from '../loop/types.ts'
import { type OwnerClient, toOwnerError } from '../owner/client.ts'
import type * as G from '../owner/generated.ts'
import { Textarea } from '@/components/ui/textarea'
import {
  type PreflightLink,
  type PreflightWarning,
  draftSuccessCriteria,
  runTaskPreflight,
} from './preflight.ts'
import { SavedWorkflows } from '../desk/SavedWorkflows.tsx'
import { ExternalGrantList } from './ExternalGrantList.tsx'
import { attemptLaunch } from './launch-attempt.ts'

export const WORKFLOW_OPTIONS = [
  { id: 'collide/quick', label: 'collide/quick — Build, then review' },
  { id: 'collide/review', label: 'collide/review — Build, review, fix loop' },
] as const

export interface LaunchTaskTarget {
  readonly key: string
  readonly title: string
  readonly status: string
}

export interface LaunchDialogProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly task: LaunchTaskTarget
  readonly defaultBudget: string
  readonly defaultGuardMode: GuardMode
  readonly defaultPresence: Presence
  readonly onLaunch: (request: LaunchTaskRequest) => Promise<LaunchTaskOutcome>
  readonly onClosed: () => void
}

export function LaunchDialog({
  owner,
  boardId,
  task,
  defaultBudget,
  defaultGuardMode,
  defaultPresence,
  onLaunch,
  onClosed,
}: LaunchDialogProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const workflowId = useId()
  const budgetId = useId()
  const guardId = useId()
  const [workflow, setWorkflow] = useState<string>(WORKFLOW_OPTIONS[0].id)
  const [budgetText, setBudgetText] = useState(defaultBudget)
  const [guardMode, setGuardMode] = useState<GuardMode>(defaultGuardMode)
  const [guardLockedReason, setGuardLockedReason] = useState<string | null>(null)
  const [presence, setPresence] = useState<Presence>(defaultPresence)
  const [preview, setPreview] = useState<G.RunPreviewResultOutput | null>(null)
  const [loadingPreview, setLoadingPreview] = useState(true)
  const [previewProblem, setPreviewProblem] = useState<string | null>(null)
  const [previewRevision, setPreviewRevision] = useState(0)
  const [launchProblems, setLaunchProblems] = useState<readonly string[]>([])
  const [submitting, setSubmitting] = useState(false)
  const [taskBody, setTaskBody] = useState<string | null | undefined>(undefined)
  const [taskLinks, setTaskLinks] = useState<readonly PreflightLink[]>([])
  const [overrideAdvisories, setOverrideAdvisories] = useState(false)
  const [draftedCriteria, setDraftedCriteria] = useState<string | null>(null)
  const [phaseModels, setPhaseModels] = useState<Readonly<Record<string, string>>>({})
  const [savedTemplates, setSavedTemplates] = useState<readonly G.WorkflowTemplateWireOutput[]>([])

  useEffect(() => {
    let active = true
    owner.rpc('workflow.get_phase_models', {}).then(
      (res) => {
        if (active) setPhaseModels(res.models)
      },
      () => {},
    )
    owner.rpc('workflow.list_templates', {}).then(
      (res) => {
        if (active) setSavedTemplates(res.templates)
      },
      () => {},
    )
    return () => {
      active = false
    }
  }, [owner])

  useEffect(() => {
    const element = dialog.current
    if (element !== null && !element.open) {
      if (typeof element.showModal === 'function') element.showModal()
      else element.setAttribute('open', '')
    }
  }, [])

  const budget = parseBudget(budgetText)
  const budgetUsd = 'problem' in budget ? null : budget.usd

  useEffect(() => {
    let active = true
    owner
      .rpc('run.guard', {
        board: boardId,
        guard_mode: guardMode,
        presence,
      })
      .then(
        (facts) => {
          if (!active) return
          if (facts.source === 'untrusted_author') {
            setGuardMode(facts.guard_mode)
            setGuardLockedReason(guardSourceWords(facts.source, facts.reason ?? null))
          } else {
            setGuardLockedReason(null)
          }
        },
        () => {
          if (active) setGuardLockedReason(null)
        },
      )
    return () => {
      active = false
    }
  }, [owner, boardId, guardMode, presence])

  useEffect(() => {
    let active = true
    setLoadingPreview(true)
    setPreviewProblem(null)
    owner
      .rpc('run.preview', {
        board: boardId,
        tasks: [task.key],
        workflow,
        ...(budgetUsd != null ? { budget_usd: budgetUsd } : {}),
        guard_mode: guardMode,
        presence,
      })
      .then(
        (result) => {
          if (!active) return
          setPreview(result)
          setLoadingPreview(false)
        },
        (failure: unknown) => {
          if (!active) return
          setPreview(null)
          setPreviewProblem(toOwnerError(failure).message)
          setLoadingPreview(false)
        },
      )
    return () => {
      active = false
    }
  }, [owner, boardId, task.key, workflow, budgetUsd, guardMode, presence, previewRevision])

  useEffect(() => {
    let active = true
    owner
      .rpc('task.get', { board: boardId, id: task.key })
      .then(
        (got) => {
          if (!active) return
          setTaskBody(got.task?.body ?? null)
          setTaskLinks(
            (got.links ?? []).map((entry) => ({
              type: entry.type,
              dir: entry.dir,
              to: entry.key,
              targetCategory: entry.missing ? null : entry.category,
            })),
          )
        },
        () => {
          if (!active) return
          setTaskBody(undefined)
        },
      )
    return () => {
      active = false
    }
  }, [owner, boardId, task.key])

  const preflightWarnings: readonly PreflightWarning[] =
    taskBody === undefined
      ? []
      : runTaskPreflight({
          workflow,
          title: task.title,
          body: draftedCriteria === null ? taskBody : `${taskBody ?? ''}\n\n${draftedCriteria}`,
          links: taskLinks,
          branch: preview?.line ?? null,
        })
  const hasBlockingPreflight = preflightWarnings.some((w) => w.severity === 'blocking')
  const needsAdvisoryAck = preflightWarnings.length > 0 && !hasBlockingPreflight && !overrideAdvisories

  const shut = () => {
    const element = dialog.current
    if (element !== null && typeof element.close === 'function' && element.open) element.close()
    else onClosed()
  }

  const refusedTasks = preview?.tasks.filter((t) => !t.accepted) ?? []
  const canStart =
    !submitting &&
    !loadingPreview &&
    preview !== null &&
    previewProblem === null &&
    refusedTasks.length === 0 &&
    !('problem' in budget) &&
    !hasBlockingPreflight &&
    !needsAdvisoryAck

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (!canStart) return
    setSubmitting(true)
    setLaunchProblems([])
    try {
      const request: LaunchTaskRequest = {
        board: boardId,
        task: task.key,
        workflow,
        budgetUsd,
        guardMode,
        presence,
        approvedExternal: preview?.external ?? [],
      }
      const outcome = await attemptLaunch(onLaunch, request, () => {
        // Loading is set here too, so Start cannot send the old list before the effect runs.
        setLoadingPreview(true)
        setPreviewRevision((n) => n + 1)
      })
      if (outcome.started !== null) {
        shut()
      } else {
        setLaunchProblems(outcome.problems)
      }
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <dialog ref={dialog} aria-labelledby={titleId} onClose={onClosed} className={WINDOW}>
      <form onSubmit={submit} className="flex flex-col gap-3">
        <div className="flex items-start justify-between gap-2">
          <div>
            <h2 id={titleId} className="text-base font-semibold">
              Launch run
            </h2>
            <p className="text-xs text-muted-foreground">
              <span className="font-mono">{task.key}</span> — {task.title}
            </p>
          </div>
          <Badge variant="outline">{task.status}</Badge>
        </div>

        <div className="flex flex-col gap-1">
          <label htmlFor={workflowId} className="text-xs font-medium text-muted-foreground">
            Workflow
          </label>
          <NativeSelect id={workflowId} value={workflow} onChange={(e) => setWorkflow(e.target.value)}>
            {WORKFLOW_OPTIONS.map((opt) => (
              <option key={opt.id} value={opt.id}>
                {opt.label}
              </option>
            ))}
          </NativeSelect>
          {Object.keys(phaseModels).length === 0 ? null : (
            <span className="text-xs text-muted-foreground">
              {`Preferred models: ${Object.entries(phaseModels)
                .map(([phase, model]) => `${phase} → ${model}`)
                .join(', ')}`}
            </span>
          )}
          <SavedWorkflows
            templates={savedTemplates}
            onUse={() => {
              setWorkflow('collide/review')
            }}
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="flex flex-col gap-1">
            <label htmlFor={budgetId} className="text-xs font-medium text-muted-foreground">
              Stop at $
            </label>
            <Input
              id={budgetId}
              value={budgetText}
              onChange={(e) => setBudgetText(e.target.value)}
              placeholder="5"
            />
            {'problem' in budget ? <span className="text-xs text-destructive">{budget.problem}</span> : null}
          </div>

          <div className="flex flex-col gap-1">
            <label htmlFor={guardId} className="text-xs font-medium text-muted-foreground">
              Guard mode
            </label>
            <NativeSelect
              id={guardId}
              value={guardMode}
              disabled={guardLockedReason !== null}
              aria-describedby={`${guardId}-words`}
              onChange={(e) => {
                const picked = GUARD_MODES.find((each) => each.mode === e.target.value)
                if (picked !== undefined) setGuardMode(picked.mode)
              }}
            >
              {GUARD_MODES.map((each) => (
                <option key={each.mode} value={each.mode}>
                  {each.mode === DEFAULT_GUARD_MODE ? `${each.label} (usual)` : each.label}
                </option>
              ))}
            </NativeSelect>
            <p id={`${guardId}-words`} className="text-xs text-muted-foreground">
              {guardLockedReason ?? guardModeWords(guardMode)}
            </p>
          </div>
        </div>

        <label className="flex items-center gap-2 text-xs text-muted-foreground">
          <input
            type="checkbox"
            checked={presence === 'absent'}
            onChange={(e) => setPresence(e.target.checked ? 'absent' : 'present')}
          />
          Don&apos;t wait for me (run unattended; pause only on hard blocks)
        </label>

        <section aria-label="Run preview" className="rounded-md border bg-muted/30 p-3 text-xs">
          {loadingPreview ? (
            <p role="status" className="text-muted-foreground">
              Checking workflow preview…
            </p>
          ) : previewProblem !== null ? (
            <p role="alert" className="text-destructive">
              {previewProblem}
            </p>
          ) : preview === null ? null : (
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1.5">
              <dt className="text-muted-foreground">Branch</dt>
              <dd className="font-mono">{preview.line}</dd>
              <dt className="text-muted-foreground">Phases</dt>
              <dd className="flex flex-wrap gap-1">
                {preview.phases.map((p) => (
                  <Badge key={p.name} variant="secondary" className="text-2xs">
                    {p.name}
                  </Badge>
                ))}
              </dd>
              <dt className="text-muted-foreground">Workspace</dt>
              <dd className="font-mono">{preview.implementations.workspace ?? 'builtin'}</dd>
              <dt className="text-muted-foreground">Integrate</dt>
              <dd className="font-mono">{preview.implementations.integrate ?? 'none'}</dd>
              <dt className="text-muted-foreground">Task check</dt>
              <dd className="flex flex-col gap-1">
                {preview.tasks.map((t) => (
                  <span key={t.key} className={t.accepted ? 'text-foreground' : 'text-destructive'}>
                    {t.accepted ? `Ready (${t.status})` : `Cannot start: ${t.lacks ?? t.status}`}
                  </span>
                ))}
              </dd>
            </dl>
          )}
        </section>

        {preflightWarnings.length > 0 ? (
          <Callout tone="warning" role="note" aria-label="Task preflight warnings" className="flex flex-col gap-2 p-3 text-xs">
            <p className="font-semibold">Preflight advisories</p>
            <ul className="flex flex-col gap-1">
              {preflightWarnings.map((w) => (
                <li key={w.code}>
                  <strong>{w.title}:</strong> {w.detail}
                </li>
              ))}
            </ul>
            {preflightWarnings.some((w) => w.code === 'missing_criteria') && draftedCriteria === null ? (
              <div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => setDraftedCriteria(draftSuccessCriteria(task.title, taskBody))}
                >
                  Draft success criteria
                </Button>
              </div>
            ) : null}
            {!hasBlockingPreflight ? (
              <label className="flex items-center gap-2 pt-1">
                <input
                  type="checkbox"
                  checked={overrideAdvisories}
                  onChange={(e) => setOverrideAdvisories(e.target.checked)}
                />
                <span>Launch anyway (acknowledge advisories)</span>
              </label>
            ) : null}
          </Callout>
        ) : null}

        {draftedCriteria !== null ? (
          <div aria-label="Drafted success criteria" className="flex flex-col gap-1.5 rounded-md border p-2.5 text-xs">
            <div className="flex items-center justify-between">
              <span className="font-medium">Drafted success criteria (editable)</span>
              <Button type="button" variant="ghost" size="sm" onClick={() => setDraftedCriteria(null)}>
                Discard draft
              </Button>
            </div>
            <Textarea
              aria-label="Success criteria draft"
              value={draftedCriteria}
              onChange={(e) => setDraftedCriteria(e.target.value)}
            />
          </div>
        ) : null}

        {preview?.external && preview.external.length > 0 ? <ExternalGrantList grants={preview.external} /> : null}

        {launchProblems.length > 0 ? (
          <Callout tone="error" role="alert" className="p-2.5 text-xs">
            {launchProblems.map((msg, idx) => (
              <p key={idx}>{msg}</p>
            ))}
          </Callout>
        ) : null}

        <div className="flex justify-end gap-2 pt-1">
          <Button type="button" variant="outline" onClick={shut} disabled={submitting}>
            Cancel
          </Button>
          <Button type="submit" disabled={!canStart}>
            {submitting ? 'Starting…' : 'Start run'}
          </Button>
        </div>
      </form>
    </dialog>
  )
}
