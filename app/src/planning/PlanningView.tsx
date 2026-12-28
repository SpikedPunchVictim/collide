// The Planning tab, drawn from what was read (ts-0195-ju; 0.11, the Planning surface; note 2 of the board mock): a tile
// for each epic, the proposals, the features by section and the readiness of the proposal picked. Plan… is its one action, which
// `PlanningPage` carries out: it reads nothing and writes nothing, so a test draws it from a scripted read. Every word from a task is React text.
import type { PlanTarget } from './session.ts'
import { useState } from 'react'
import { ListState } from '../components/list-state.tsx'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { cn } from '@/lib/utils'
import { BAR_ORDER } from '../epics/model.ts'
import { DOT } from '../tasks/colours.ts'
import type { TasksData } from '../tasks/types.ts'
import {
  type FeatureRow,
  type ProposalRow,
  type Sections,
  defaultProposal,
  featureRowsOf,
  openIncludedQuestionsOf,
  proposalWords,
  proposalsOf,
  readinessOf,
  tileWords,
  tilesOf,
} from './model.ts'

export interface PlanningViewProps {
  readonly data: TasksData
  /** What `task.sections` said, or null before it was read or when it failed. */
  readonly sections: Sections | null
  /** The proposal Readiness shows, by key; null for the first one that is open. */
  readonly picked: string | null
  readonly onPick: (key: string) => void
  /** A task named in a row opens in the drawer, by its key. */
  readonly onOpenTask: (key: string) => void
  /** Plan…: starts a planning session. With none, nothing offers one. */
  readonly onPlan?: (target: PlanTarget) => void
  /** A plan is being started. */
  readonly starting?: boolean
  /** Why the last plan did not start, in the daemon's words. */
  readonly problem?: string | null
  /** Accepts the shown proposal when readiness checks and open questions allow (ts-0433-fz). */
  readonly onAcceptProposal?: (key: string) => void
  /** Why accepting the proposal was refused, in the daemon's words. */
  readonly acceptProblem?: string | null
}

const link = 'cursor-pointer text-left hover:underline focus-visible:outline-2 focus-visible:outline-ring'

export function PlanningView(props: PlanningViewProps) {
  const { data, sections, picked, onPick, onOpenTask, onPlan, starting = false, problem = null } = props
  const [prompt, setPrompt] = useState('')
  const [epic, setEpic] = useState('')
  const [agent, setAgent] = useState('claude')
  const [onlyGaps, setOnlyGaps] = useState(false)
  const tiles = tilesOf(data)
  const chosenEpic = tiles.find((tile) => tile.card.id === epic)?.card ?? tiles[0]?.card
  const planIn = (card: { readonly id: string; readonly title: string }) =>
    onPlan?.({ kind: 'epic', epic: card.id, title: card.title, words: prompt.trim(), agent })
  const proposals = proposalsOf(data)
  const features = featureRowsOf(data, sections)
  const visibleFeatures = onlyGaps ? features.filter((row) => row.tasks.length === 0) : features
  const shown = proposals.some((row) => row.key === picked) ? picked : defaultProposal(proposals)
  const proposal = data.corpus.find((task) => task.key === shown) ?? data.tasks.find((task) => task.key === shown)
  return (
    <section aria-label="Planning" className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="text-xl font-semibold">Planning</h1>
        <p className="min-w-0 flex-1 text-muted-foreground">
          What to build next, and the decisions to make first. A planning session writes the proposal beside its chat.
        </p>
      </div>
      <section aria-label="Start a plan" className="flex flex-col gap-2 rounded-lg border bg-card p-3">
        <label htmlFor="planning-prompt" className="font-semibold">
          What do you want to build?
        </label>
        <Textarea
          id="planning-prompt"
          placeholder="Describe what you want to plan in your own words…"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
        />
        <div className="flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-1.5 text-sm">
            Epic
            <select
              className="rounded-md border bg-card px-2 py-1"
              value={chosenEpic?.id ?? ''}
              onChange={(event) => setEpic(event.target.value)}
            >
              {tiles.map(({ card }) => (
                <option key={card.id} value={card.id}>
                  {card.title}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-1.5 text-sm">
            Agent
            <select
              className="rounded-md border bg-card px-2 py-1"
              value={agent}
              onChange={(event) => setAgent(event.target.value)}
            >
              <option value="claude">Claude Code</option>
            </select>
          </label>
          <Button
            type="button"
            size="sm"
            disabled={onPlan === undefined || starting || prompt.trim() === '' || chosenEpic === undefined}
            onClick={() => planIn(chosenEpic!)}
          >
            {starting ? 'Starting…' : 'Start planning'}
          </Button>
        </div>
        {problem === null ? null : (
          <p role="alert" className="text-sm text-destructive">
            The plan did not start: {problem}
          </p>
        )}
      </section>
      <h2 className="text-base font-semibold">Epics</h2>
      {tiles.length === 0 ? (
        <ListState kind="empty" title="No epic yet." hint="An epic shows here once the plan has one." />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-2">
          {tiles.map((tile) => (
            <div key={tile.card.id} data-epic={tile.card.id} className="flex flex-col gap-1.5 rounded-md border p-2.5">
              <b className="leading-snug font-semibold">{tile.card.title}</b>
              <span aria-hidden="true" className="flex h-1.5 overflow-hidden rounded-full bg-secondary">
                {BAR_ORDER.filter((category) => tile.card.counts[category] > 0).map((category) => (
                  <span
                    key={category}
                    className={cn('block h-full', DOT[category])}
                    style={{ flex: tile.card.counts[category] }}
                  />
                ))}
              </span>
              <span className="text-xs text-muted-foreground">{tileWords(tile)}</span>
              {onPlan === undefined ? null : (
                <Button
                  variant="outline"
                  size="sm"
                  className="self-start"
                  disabled={starting}
                  aria-label={`Plan… ${tile.card.title}`}
                  onClick={() => planIn(tile.card)}
                >
                  Plan…
                </Button>
              )}
            </div>
          ))}
        </div>
      )}
      <h2 className="text-base font-semibold">Proposals</h2>
      {proposals.length === 0 ? (
        <ListState kind="empty" title="No proposal yet." hint="A proposal shows here once one is written or shared." />
      ) : (
        <div className="flex flex-col gap-1.5">
          {proposals.map((row) => (
            <ProposalButton key={row.key} row={row} on={row.key === shown} onPick={onPick} />
          ))}
        </div>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold">Features by section</h2>
        <label className="flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground">
          <input type="checkbox" checked={onlyGaps} onChange={(e) => setOnlyGaps(e.target.checked)} />
          <span>Show only parts with no task</span>
        </label>
      </div>
      <FeatureTable rows={visibleFeatures} onOpenTask={onOpenTask} />
      <h2 className="text-base font-semibold">Readiness</h2>
      {proposal === undefined ? (
        <ListState kind="empty" title="No proposal yet." hint="A proposal shows here once one is written or shared." />
      ) : (
        <div className="flex flex-col gap-1.5">
          {(() => {
            const checks = readinessOf(proposal)
            const openCount = checks.filter((line) => !line.ok).length
            const openQuestions = openIncludedQuestionsOf(proposal, data)
            const blocked = openCount > 0 || openQuestions.length > 0 || props.onAcceptProposal === undefined
            const reason =
              openQuestions.length > 0
                ? `${openQuestions.length} open question(s) left before accepting: ${openQuestions.map((q) => q.id).join(', ')}`
                : openCount > 0
                  ? `${openCount} check(s) still open before accepting`
                  : proposal.state.status === 'accepted'
                    ? 'This proposal is already accepted'
                    : 'Accept this proposal'
            return (
              <>
                <p className="text-muted-foreground">{`For ${proposal.title}. Advice only: nothing here is enforced.`}</p>
                {checks.map((line) => (
                  <label key={line.id} data-readiness={line.id} className="flex items-baseline gap-2">
                    <input type="checkbox" checked={line.ok} disabled readOnly />
                    <span>{line.text}</span>
                    {line.why === '' ? null : <span className="text-xs text-muted-foreground">{line.why}</span>}
                  </label>
                ))}
                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={blocked || proposal.state.status === 'accepted'}
                    title={reason}
                    onClick={() => props.onAcceptProposal?.(proposal.key)}
                  >
                    {proposal.state.status === 'accepted' ? 'Accepted' : 'Accept the plan'}
                  </Button>
                  {openQuestions.length > 0 ? (
                    <span className="text-xs text-muted-foreground">
                      {`${openQuestions.length} open question${openQuestions.length === 1 ? '' : 's'} left before accepting.`}
                    </span>
                  ) : openCount > 0 ? (
                    <span className="text-xs text-muted-foreground">
                      {`${openCount} open item${openCount === 1 ? '' : 's'} left before accepting.`}
                    </span>
                  ) : null}
                </div>
                {props.acceptProblem == null ? null : (
                  <p role="alert" className="text-xs text-destructive">
                    {props.acceptProblem}
                  </p>
                )}
              </>
            )
          })()}
        </div>
      )}
    </section>
  )
}

function ProposalButton({ row, on, onPick }: { row: ProposalRow; on: boolean; onPick: (key: string) => void }) {
  return (
    <button
      type="button"
      aria-pressed={on}
      data-proposal={row.key}
      onClick={() => onPick(row.key)}
      className={cn(
        'flex w-full cursor-pointer items-center gap-2 rounded-md border px-2.5 py-1.5 text-left',
        'hover:border-input hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring',
        on && 'border-primary bg-muted',
      )}
    >
      <span className={cn('size-2 shrink-0 rounded-full', row.open ? DOT.active : DOT.done)} />
      <span className="min-w-0 flex-1">
        {row.title} <span className="text-xs text-muted-foreground">{proposalWords(row)}</span>
      </span>
      {row.only === null ? null : (
        <Badge variant="outline" className="font-normal text-waiting">
          {row.only}
        </Badge>
      )}
    </button>
  )
}

function FeatureTable({ rows, onOpenTask }: { rows: readonly FeatureRow[]; onOpenTask: (key: string) => void }) {
  if (rows.length === 0) {
    return <ListState kind="empty" title="No feature yet." hint="A feature shows here once the proposal lists one." />
  }
  return (
    <table className="w-full text-sm">
      <thead>
        <tr className="text-left text-xs text-muted-foreground">
          <th className="py-1 font-normal">Section</th>
          <th className="py-1 font-normal">Feature</th>
          <th className="py-1 font-normal">From</th>
          <th className="py-1 font-normal">State</th>
          <th className="py-1 font-normal">Task</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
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
              <button type="button" className={link} onClick={() => onOpenTask(row.proposalKey)}>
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
                    className={cn(link, 'mr-2 font-mono text-xs')}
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
  )
}
