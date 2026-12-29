// The Planning tab, drawn from what was read (ts-0544-pc; 0.11, the Planning surface; the Planning page of the board
// mock): the plans at the side, and beside them a new plan's box, one plan with its conversation, or every plan's parts.
// It reads nothing and writes nothing: `PlanningPage` carries out what it asks. Every word from a task is React text.
import { type ReactNode, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { cn } from '@/lib/utils'
import { distinct, boardOf } from '../epics/model.ts'
import type { TasksData } from '../tasks/types.ts'
import { type Apply, type Drafts, PlanDoc } from './PlanDoc.tsx'
import { linkClass } from './Part.tsx'
import {
  type FeatureRow,
  PROPOSAL,
  type Sections,
  asksWords,
  featureRowsOf,
  gapWords,
  planRowsOf,
  tilesOf,
} from './model.ts'

/** What the page shows beside the plans: a new plan, every plan's parts, or one plan by its key. */
export type Shown = 'new' | 'all' | (string & {})

export interface Start {
  readonly epic: string
  readonly title: string
  readonly words: string
  readonly agent: string
}

export interface PlanningViewProps {
  readonly data: TasksData
  /** What `task.sections` said, or null before it was read or when it failed. */
  readonly sections: Sections | null
  readonly shown: Shown
  readonly onShow: (shown: Shown) => void
  readonly drafts: Drafts
  /** A task named in a row opens in the drawer, by its key. */
  readonly onOpenTask: (key: string) => void
  /** Starts a plan from the person's words. With none, nothing offers one. */
  readonly onStart?: (start: Start) => void
  /** A plan is being started. */
  readonly starting?: boolean
  /** Why the last plan did not start, in the daemon's words. */
  readonly problem?: string | null
  readonly apply?: Apply
  /** The shown plan's conversation, when it is open. */
  readonly conversation?: ReactNode
  readonly onTalk?: () => void
  readonly onAskTasks?: (words: string) => void
}

export function PlanningView(props: PlanningViewProps) {
  const { data, sections, shown, onShow, onOpenTask, conversation = null } = props
  const features = featureRowsOf(data, sections)
  const plans = planRowsOf(data, features)
  const plan = distinct(boardOf(data)).find((task) => task.key === shown && task.kind === PROPOSAL)
  const row = (current: boolean) =>
    cn(
      'flex shrink-0 cursor-pointer flex-col rounded-md border border-transparent px-2 py-1.5 text-left text-sm',
      'hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring',
      current && 'border-border bg-card',
    )
  return (
    <section
      aria-label="Planning"
      className="grid min-w-0 flex-1 grid-cols-[minmax(0,1fr)] gap-4 min-[1100px]:grid-cols-[14rem_minmax(0,1fr)]"
    >
      <nav aria-label="Plans" className="flex min-w-0 items-center gap-2 overflow-x-auto p-0.5 min-[1100px]:flex-col min-[1100px]:items-stretch">
        <h1 className="shrink-0 px-2 text-xl font-semibold">Planning</h1>
        <button type="button" className={row(shown === 'new')} aria-current={shown === 'new'} onClick={() => onShow('new')}>
          New plan
        </button>
        {plans.map((each) => (
          <button
            key={each.key}
            type="button"
            data-plan={each.key}
            className={cn(row(shown === each.key), 'w-52 min-[1100px]:w-auto')}
            aria-current={shown === each.key}
            onClick={() => onShow(each.key)}
          >
            <span className="truncate font-medium">{each.title}</span>
            <span className={each.asks > 0 ? 'text-waiting' : 'text-muted-foreground'}>{asksWords(each.asks)}</span>
            <span className="text-muted-foreground">{gapWords(each.gaps)}</span>
            {each.only === null ? null : (
              <Badge variant="outline" className="font-normal text-waiting">
                {each.only}
              </Badge>
            )}
          </button>
        ))}
        <button type="button" className={row(shown === 'all')} aria-current={shown === 'all'} onClick={() => onShow('all')}>
          What we’re building
        </button>
      </nav>
      {shown === 'all' ? (
        <Building rows={features} onOpenTask={onOpenTask} />
      ) : shown === 'new' ? (
        <NewPlan {...props} />
      ) : plan === undefined ? (
        <p className="text-muted-foreground">Reading the plan…</p>
      ) : (
        <div
          className={cn(
            'grid h-[calc(100dvh-14rem)] min-h-80 min-w-0 gap-3 min-[1100px]:h-[calc(100dvh-8rem)]',
            conversation === null ? 'grid-cols-[minmax(0,1fr)]' : 'grid-cols-2',
          )}
        >
          {conversation}
          <PlanDoc
            key={plan.key}
            plan={plan}
            features={features.filter((each) => each.proposalKey === plan.key)}
            data={data}
            drafts={props.drafts}
            apply={props.apply}
            onOpenTask={onOpenTask}
            onTalk={props.onTalk}
            onAskTasks={props.onAskTasks}
          />
        </div>
      )}
    </section>
  )
}

function NewPlan({ data, drafts, onStart, starting = false, problem = null }: PlanningViewProps) {
  const [epic, setEpic] = useState('')
  const [agent, setAgent] = useState('claude')
  const epics = tilesOf(data)
  const chosen = epics.find((each) => each.card.id === epic)?.card ?? epics[0]?.card
  const words = drafts.values.new ?? ''
  const ready = onStart !== undefined && !starting && words.trim() !== '' && chosen !== undefined
  const submit = () => {
    if (ready) onStart({ epic: chosen.id, title: chosen.title, words: words.trim(), agent })
  }
  return (
    <form
      aria-label="Plan something new"
      className="flex w-full max-w-2xl flex-col gap-3 justify-self-center py-4"
      onSubmit={(event) => {
        event.preventDefault()
        submit()
      }}
    >
      <h2 className="text-xl font-semibold text-balance">
        <label htmlFor="planning-prompt">What do you want to build?</label>
      </h2>
      <p className="text-muted-foreground">
        Say it in your own words. An agent talks it through with you, and the plan fills in beside the chat.
      </p>
      <Textarea
        id="planning-prompt"
        rows={4}
        value={words}
        onChange={(event) => drafts.set({ new: event.target.value })}
        onKeyDown={(event) => {
          if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
            event.preventDefault()
            submit()
          }
        }}
      />
      <div className="flex flex-wrap items-center gap-3 text-sm">
        <label className="flex items-center gap-1.5">
          Agent
          <select className="rounded-md border bg-card px-2 py-1" value={agent} onChange={(e) => setAgent(e.target.value)}>
            <option value="claude">Claude Code</option>
          </select>
        </label>
        <label className="flex items-center gap-1.5">
          Epic
          <select
            className="max-w-64 rounded-md border bg-card px-2 py-1"
            value={chosen?.id ?? ''}
            onChange={(e) => setEpic(e.target.value)}
          >
            {epics.map(({ card }) => (
              <option key={card.id} value={card.id}>
                {card.title}
              </option>
            ))}
          </select>
        </label>
        <Button type="submit" size="sm" disabled={!ready}>
          Start planning
        </Button>
      </div>
      {chosen === undefined ? (
        <p className="text-sm text-muted-foreground">A plan is filed under an epic, and this board has none yet.</p>
      ) : null}
      {problem === null ? null : (
        <p role="alert" className="text-sm text-destructive">
          The plan did not start: {problem}
        </p>
      )}
    </form>
  )
}

function Building({ rows, onOpenTask }: { readonly rows: readonly FeatureRow[]; readonly onOpenTask: (key: string) => void }) {
  const [onlyGaps, setOnlyGaps] = useState(false)
  const shown = onlyGaps ? rows.filter((row) => row.tasks.length === 0) : rows
  return (
    <section aria-label="What we’re building" className="flex min-w-0 flex-col gap-2">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-lg font-semibold">What we’re building</h2>
        <label className="flex items-center gap-1.5 text-sm">
          <input type="checkbox" checked={onlyGaps} onChange={(event) => setOnlyGaps(event.target.checked)} />
          Show only parts with no task
        </label>
      </div>
      {shown.length === 0 ? (
        <p className="text-muted-foreground">{onlyGaps ? 'Every part has a task.' : 'No plan has a part yet.'}</p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="text-left text-muted-foreground">
              <tr>
                {['Section', 'Part', 'Plan', 'State', 'Task'].map((name) => (
                  <th key={name} scope="col" className="py-1 pr-2 font-normal">
                    {name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {shown.map((row) => (
                <tr key={row.id} data-section={row.section} data-feature={row.id} className="border-t align-top">
                  <td className={cn('py-1.5 pr-2', row.unsorted && 'text-muted-foreground italic')}>
                    {row.section}
                    {row.looksLike.map((name) => (
                      <Badge key={name} variant="outline" className="ml-1.5 font-normal text-waiting">
                        {`looks like ${name}`}
                      </Badge>
                    ))}
                  </td>
                  <td className="py-1.5 pr-2">{row.title}</td>
                  <td className="py-1.5 pr-2">
                    <button type="button" className={linkClass} onClick={() => onOpenTask(row.proposalKey)}>
                      {row.proposal}
                    </button>
                  </td>
                  <td className="py-1.5 pr-2">{row.state}</td>
                  <td className="py-1.5">
                    {row.tasks.length === 0 ? (
                      <span className="text-muted-foreground">no task yet</span>
                    ) : (
                      row.tasks.map((task) => (
                        <button
                          key={task.key}
                          type="button"
                          className={cn(linkClass, 'mr-2 font-mono text-xs')}
                          onClick={() => onOpenTask(task.key)}
                        >
                          {task.shortId}
                        </button>
                      ))
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  )
}
