// One open plan (ts-0544-pc): its parts, the questions it asks, what was decided, what is not proven and what was left
// out, and on its Quality tab what the files say of its soundness. The person answers, edits and accepts here. What they type is held by the page, so an update keeps it.
import { useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { shortIdOf, tailOf } from '../tasks/model.ts'
import type { TasksData, Task } from '../tasks/types.ts'
import { useOfferRuling } from '../runs/ruling-offer.tsx'
import {
  type FeatureRow,
  askForTasks,
  includedQuestionsOf,
  leftOutOf,
  leftToDo,
  openIncludedQuestionsOf,
  readinessOf,
} from './model.ts'
import { Part, linkClass } from './Part.tsx'
import { PlanQuality } from './PlanQuality.tsx'

/** What the person is typing, by the field's name. A field with no entry is not being edited. */
export interface Drafts {
  readonly values: Readonly<Record<string, string>>
  /** Sets the fields; `null` forgets one. */
  readonly set: (fields: Readonly<Record<string, string | null>>) => void
}

/** An op on an item, as the person. Resolves to why it was refused, or null when it was written. */
export type Apply = (
  key: string,
  op: string,
  args?: Record<string, string>,
  expectedVersion?: string,
) => Promise<string | null>

export interface PlanDocProps {
  readonly plan: Task
  /** The plan's own features. */
  readonly features: readonly FeatureRow[]
  readonly data: TasksData
  readonly drafts: Drafts
  readonly apply?: Apply
  readonly onOpenTask: (key: string) => void
  /** Opens the conversation; absent while it is open. */
  readonly onTalk?: () => void
  readonly onAskTasks?: (words: string) => void
  /** The tab a plan opens on: Plan, unless a test says otherwise. */
  readonly tab?: 'plan' | 'quality'
}

function useSend(apply: Apply | undefined) {
  const [saving, setSaving] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const send = async (key: string, op: string, args?: Record<string, string>, expectedVersion?: string) => {
    if (apply === undefined) return false
    setSaving(true)
    setProblem(null)
    const refused = await apply(key, op, args, expectedVersion)
    setSaving(false)
    setProblem(refused)
    return refused === null
  }
  return { saving, problem, send, off: saving || apply === undefined }
}

const Problem = ({ text }: { readonly text: string | null }) =>
  text === null ? null : (
    <p role="alert" className="w-full text-sm text-destructive">
      {text}
    </p>
  )

export function PlanDoc(props: PlanDocProps) {
  const { plan, features, data, drafts, apply, onOpenTask, onTalk, onAskTasks } = props
  const accept = useSend(apply)
  const questions = includedQuestionsOf(plan, data)
  const open = openIncludedQuestionsOf(plan, data)
  const missing = features.filter((row) => row.tasks.length === 0).map((row) => row.featureId)
  const left = leftToDo(open.length, features.length)
  const status = plan.state.status
  const acceptable = status === 'draft' || status === 'proposed'
  const decisions = plan.decisions ?? []
  const unproven = (plan.assumptions ?? []).filter(
    (each) => each.state !== 'verified' && each.state !== 'accepted risk',
  )
  const leftOut = leftOutOf(plan, data)
  const sections = [...new Set(features.map((row) => row.section))]
  const readiness = readinessOf(plan, data)
  return (
    <section aria-label="The plan" className="flex min-h-0 min-w-0 flex-col rounded-lg border bg-card">
      <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-auto p-4">
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h2 className="text-lg font-semibold">
            <button type="button" className={linkClass} onClick={() => onOpenTask(plan.key)}>
              {plan.title}
            </button>
          </h2>
          <span className="text-sm text-muted-foreground">{status}</span>
          {onTalk === undefined ? null : (
            <Button type="button" size="sm" variant="outline" onClick={onTalk}>
              Open the conversation
            </Button>
          )}
        </div>
        <Tabs defaultValue={props.tab ?? 'plan'} className="gap-5">
          <TabsList>
            <TabsTrigger value="plan">Plan</TabsTrigger>
            <TabsTrigger value="quality">Quality</TabsTrigger>
          </TabsList>
          <TabsContent value="plan" className="flex flex-col gap-5">
            <Part title="Parts">
              {features.length === 0 ? <p className="text-sm text-muted-foreground">No parts yet.</p> : null}
              {sections.map((section) => (
                <div key={section}>
                  <h4 className="text-sm text-muted-foreground">{section}</h4>
                  <ul>
                    {features
                      .filter((row) => row.section === section)
                      .map((row) => (
                        <FeatureItem key={row.id} row={row} {...props} />
                      ))}
                  </ul>
                </div>
              ))}
              <AddPart plan={plan} sections={sections} drafts={drafts} apply={apply} />
            </Part>
            {questions.length === 0 ? null : (
              <Part title="Questions">
                <ul className="flex flex-col gap-3">
                  {questions.map((question) => (
                    <Question
                      key={question.key}
                      question={question}
                      open={open.some((each) => each.key === question.key)}
                      drafts={drafts}
                      apply={apply}
                      data={data}
                      onOpenTask={onOpenTask}
                    />
                  ))}
                </ul>
              </Part>
            )}
            {decisions.length === 0 ? null : (
              <Part title="Decisions">
                <ul>
                  {decisions.map((each) => (
                    <li key={each.id} className="border-t py-1.5 first:border-t-0">
                      {each.title}
                      {each.passedOn.length === 0 ? null : (
                        <span className="block text-sm text-muted-foreground">{`Passed on: ${each.passedOn.join('; ')}`}</span>
                      )}
                    </li>
                  ))}
                </ul>
              </Part>
            )}
            {unproven.length === 0 ? null : (
              <Part title="Not proven">
                <ul>
                  {unproven.map((each) => (
                    <li key={each.id} className="border-t py-1.5 first:border-t-0">
                      {each.text}
                      <span className="ml-2 text-sm text-muted-foreground">{each.state}</span>
                    </li>
                  ))}
                </ul>
              </Part>
            )}
            {leftOut.length === 0 ? null : (
              <Part title="Left out">
                <ul>
                  {leftOut.map((task) => (
                    <li key={task.key} className="border-t py-1.5 first:border-t-0">
                      <button type="button" className={linkClass} onClick={() => onOpenTask(task.key)}>
                        {task.title}
                      </button>
                    </li>
                  ))}
                </ul>
              </Part>
            )}
            <details>
              <summary className="cursor-pointer text-sm text-muted-foreground">
                {`Readiness: ${readiness.filter((line) => line.ok).length} of ${readiness.length}`}
              </summary>
              <ul className="mt-1.5 text-sm">
                {readiness.map((line) => (
                  <li key={line.id} data-readiness={line.id}>
                    {`${line.ok ? '✓' : '✗'} ${line.text} (${line.gate === undefined ? 'advice' : `needed for ${line.gate}`})`}
                    {line.why === '' ? null : <span className="text-muted-foreground">{`: ${line.why}`}</span>}
                  </li>
                ))}
              </ul>
            </details>
          </TabsContent>
          <TabsContent value="quality" className="flex flex-col gap-5">
            <PlanQuality plan={plan} features={features} data={data} onOpenTask={onOpenTask} />
          </TabsContent>
        </Tabs>
      </div>
      <div className="flex flex-wrap items-center gap-2 border-t p-3">
        <span className="min-w-0 flex-1 text-sm text-muted-foreground">
          {acceptable ? left : `This plan is ${status}.`}
        </span>
        {onAskTasks === undefined || missing.length === 0 ? null : (
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => onAskTasks(askForTasks(tailOf(plan.key), missing))}
          >
            Ask for the missing tasks
          </Button>
        )}
        {acceptable ? (
          <Button
            type="button"
            size="sm"
            disabled={left !== '' || accept.off}
            onClick={() => void accept.send(plan.key, 'accept')}
          >
            Accept the plan
          </Button>
        ) : null}
        <Problem text={accept.problem} />
      </div>
    </section>
  )
}

function FeatureItem({ row, plan, drafts, apply, onOpenTask }: PlanDocProps & { readonly row: FeatureRow }) {
  const edit = useSend(apply)
  const summary = plan.features?.find((each) => each.id === row.featureId)?.summary ?? ''
  const titleField = `${plan.key}/${row.featureId}/title`
  const summaryField = `${plan.key}/${row.featureId}/summary`
  const versionField = `${plan.key}/${row.featureId}/version`
  const title = drafts.values[titleField]
  const forget = () => drafts.set({ [titleField]: null, [summaryField]: null, [versionField]: null })
  return (
    <li data-feature={row.id} className="flex flex-wrap items-baseline gap-x-3 gap-y-1 border-t py-1.5 first:border-t-0">
      {title === undefined ? (
        <>
          <span className="min-w-0 flex-1 basis-44">
            {row.title}
            <span className="block text-sm text-muted-foreground">{summary}</span>
          </span>
          {row.tasks.length === 0 ? (
            <span className="text-sm text-waiting">no task</span>
          ) : (
            row.tasks.map((task) => (
              <button
                key={task.key}
                type="button"
                className={`${linkClass} font-mono text-xs`}
                onClick={() => onOpenTask(task.key)}
              >
                {task.shortId}
              </button>
            ))
          )}
          <Button
            type="button"
            size="sm"
            variant="ghost"
            aria-label={`Edit ${row.title}`}
            onClick={() =>
              drafts.set({ [titleField]: row.title, [summaryField]: summary, [versionField]: plan.version ?? null })
            }
          >
            Edit
          </Button>
        </>
      ) : (
        <form
          aria-label={`Edit ${row.title}`}
          className="flex w-full flex-col gap-1.5"
          onSubmit={(event) => {
            event.preventDefault()
            void edit
              .send(
                plan.key,
                'editFeature',
                {
                  feature: row.featureId,
                  title,
                  summary: drafts.values[summaryField] ?? summary,
                },
                drafts.values[versionField],
              )
              .then((written) => written && forget())
          }}
        >
          <Input
            aria-label="Title"
            autoFocus
            value={title}
            onChange={(event) => drafts.set({ [titleField]: event.target.value })}
          />
          <Textarea
            aria-label="Summary"
            value={drafts.values[summaryField] ?? ''}
            onChange={(event) => drafts.set({ [summaryField]: event.target.value })}
          />
          <div className="flex gap-2">
            <Button type="submit" size="sm" disabled={edit.off}>
              Save
            </Button>
            <Button type="button" size="sm" variant="ghost" onClick={forget}>
              Cancel
            </Button>
          </div>
          <Problem text={edit.problem} />
        </form>
      )}
    </li>
  )
}

function AddPart(props: {
  readonly plan: Task
  readonly sections: readonly string[]
  readonly drafts: Drafts
  readonly apply?: Apply
}) {
  const { plan, sections, drafts, apply } = props
  const add = useSend(apply)
  const fields = ['section', 'title', 'summary'].map((name) => `${plan.key}/add/${name}`) as [string, string, string]
  const [section, title, summary] = fields.map((field) => drafts.values[field]) as (string | undefined)[]
  const forget = () => drafts.set(Object.fromEntries(fields.map((field) => [field, null])))
  const list = `sections-${tailOf(plan.key)}`
  if (title === undefined) {
    return (
      <Button
        type="button"
        size="sm"
        variant="outline"
        className="self-start"
        onClick={() => drafts.set({ [fields[1]]: '' })}
      >
        Add a part
      </Button>
    )
  }
  return (
    <form
      aria-label="Add a part"
      className="flex flex-col gap-1.5"
      onSubmit={(event) => {
        event.preventDefault()
        void add
          .send(plan.key, 'addFeature', { section: section ?? '', title, summary: summary ?? '' })
          .then((written) => written && forget())
      }}
    >
      <Input aria-label="Title" placeholder="Title" autoFocus value={title} onChange={(e) => drafts.set({ [fields[1]]: e.target.value })} />
      <Textarea
        aria-label="Summary"
        placeholder="What it does"
        value={summary ?? ''}
        onChange={(e) => drafts.set({ [fields[2]]: e.target.value })}
      />
      <Input
        aria-label="Section"
        placeholder="Section"
        list={list}
        value={section ?? ''}
        onChange={(e) => drafts.set({ [fields[0]]: e.target.value })}
      />
      <datalist id={list}>
        {sections.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={add.off || title.trim() === '' || (summary ?? '').trim() === ''}>
          Add
        </Button>
        <Button type="button" size="sm" variant="ghost" onClick={forget}>
          Cancel
        </Button>
      </div>
      <Problem text={add.problem} />
    </form>
  )
}

function Question(props: {
  readonly question: Task
  readonly open: boolean
  readonly drafts: Drafts
  readonly apply?: Apply
  readonly data: TasksData
  readonly onOpenTask: (key: string) => void
}) {
  const { question, open, drafts, apply, data, onOpenTask } = props
  const answer = useSend(apply)
  const offerRuling = useOfferRuling()
  const field = `${question.key}/answer`
  const words = drafts.values[field] ?? ''
  const { options, recommended } = question.fields
  const choices = Array.isArray(options) ? options.filter((each): each is string => typeof each === 'string') : []
  const give = (args: Record<string, string>) =>
    void answer.send(question.key, 'resolve', args).then((written) => {
      if (!written) return
      drafts.set({ [field]: null })
      offerRuling({ source: question.key, rule: `${question.title}: ${args.choice ?? args.text ?? ''}` })
    })
  return (
    <li data-question={question.key} className="flex flex-col items-start gap-1.5">
      <button type="button" className={linkClass} onClick={() => onOpenTask(question.key)}>
        {question.title}
      </button>
      <span className="text-xs text-muted-foreground">{`${shortIdOf(question, data.sources)} · ${open ? 'open' : 'answered'}`}</span>
      {open ? (
        <>
          {choices.map((choice) => (
            <Button
              key={choice}
              type="button"
              size="sm"
              variant="outline"
              className="h-auto py-1.5 text-left whitespace-normal"
              disabled={answer.off}
              onClick={() => give({ choice })}
            >
              {choice}
              {choice === recommended ? <Badge variant="outline">recommended</Badge> : null}
            </Button>
          ))}
          <form
            className="flex w-full flex-wrap gap-2"
            onSubmit={(event) => {
              event.preventDefault()
              if (words.trim() !== '') give({ text: words.trim() })
            }}
          >
            <Input
              aria-label={`Your own answer: ${question.title}`}
              placeholder="Your own answer"
              className="min-w-0 flex-1 basis-44"
              value={words}
              onChange={(event) => drafts.set({ [field]: event.target.value })}
            />
            <Button type="submit" size="sm" disabled={answer.off || words.trim() === ''}>
              Answer
            </Button>
          </form>
        </>
      ) : null}
      <Problem text={answer.problem} />
    </li>
  )
}
