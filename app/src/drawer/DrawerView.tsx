// The task drawer, drawn from what was read (ts-0184-hv; 0.11, Task drawer; notes 6, 7, 8 and 18 of the board mock):
// the header with the status, the category in words, the id and Close, then the title and the read-only line, then the
// parts in order, each of which folds. It reads nothing and keeps nothing, so a test draws it from a scripted read.
// Everything it shows from a task is text: the description goes through `Markdown`, and the rest is React text.
import { openIncludedQuestionsOf } from '../planning/model.ts'
import { type PlanTarget, planTargetOf } from '../planning/session.ts'
import { DiscussButton } from '../desk/DiscussButton.tsx'
import { ListState } from '../components/list-state.tsx'
import { type FormEvent, type ReactNode, useState } from 'react'
import { Callout } from '@/components/callout'
import { Badge, badgeVariants } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { UntrustedMark } from '@/components/untrusted-mark'
import { cn } from '@/lib/utils'
import type { QueueItem } from '../loop/types.ts'
import type { DrawerQuestionAnswer } from '../runs/questions.ts'
import { DOT, TEXT } from '../tasks/colours.ts'
import { tailOf } from '../tasks/model.ts'
import { untrustWhy } from '../tasks/trust.ts'
import type { TasksData, Task } from '../tasks/types.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import { ChangesPart } from './Changes.tsx'
import { countOf, whenWords } from '../lib/format.ts'
import type { DiffTarget } from './changes.ts'
import { type Bodies, type DecisionRow, decisionsOf, type Ref } from './decisions.ts'
import type { ChangesRead } from './changes-feed.ts'
import {
  type CopyRow,
  type DrawerInput,
  type FlowCallout,
  type LinkRow,
  type PartId,
  blockingLinks,
  categoryWords,
  copyRows,
  detailsOf,
  flowLinks,
  flowOf,
  fieldRows,
  checklistRows,
  claimRows,
  coverageLines,
  linkRows,
  linkWords,
  partOf,
  partsOf,
  readOnlyLine,
} from './model.ts'
import type { BoardNote, Got, GotLink } from './types.ts'

export interface DrawerViewProps {
  /** The task as the board lists it. */
  readonly shown: Task
  /** What `task.get` gave for it, or null before the first read. */
  readonly got: Got | null
  /** The words of a read that failed. */
  readonly problem: string | null
  readonly data: TasksData
  readonly board: BoardNote | null
  /** The clock, in milliseconds, that the dates of the card are said against. */
  readonly now: number
  /** The parts that are folded. */
  readonly shut: readonly string[]
  /** What the Changes part shows: the feed's state, or null before it has been asked (or when it is folded). */
  readonly changes: ChangesRead | null
  /** What the Decisions part shows the answers from: the bodies read for it, or null before they were. */
  readonly bodies?: Bodies | null
  /** "Answer on the Overview" shows the Queue tab. With none given the part has no such button. */
  readonly onShowQueue?: () => void
  /** "Launch the task…" opens the Run Preview dialog for a ready task (Stage 9a). */
  readonly onLaunch?: (task: { readonly key: string; readonly title: string; readonly status: string }) => void
  readonly onFlip: (part: PartId) => void
  /** A task named in a link opens in the drawer, by its key. */
  readonly onOpenTask: (key: string) => void
  /** A file of the Changes part was picked: its diff opens. */
  readonly onOpenFile: (target: DiffTarget) => void
  readonly onClose: () => void
  /** The path back through the drawer (`Crumbs`), drawn at the top of the header. With none, no bar. */
  readonly crumbs?: ReactNode
  readonly onPlan?: (target: PlanTarget) => void
  /** Puts a Discuss reference line for this task in the Desk without sending (ts-0462-ap). */
  readonly onDiscuss?: (line: string) => void
  /** The source's operations and Record (`Operations`), drawn above the parts. */
  readonly operations?: ReactNode
  /** Inline answer handler for open questions beside a planning chat (ts-0433-fz). */
  readonly onAnswerDecision?: (
    key: string,
    answer: { readonly choice?: string; readonly text?: string },
  ) => Promise<string | null>
  /** Accept handler for a proposal shown in the drawer (ts-0433-fz). Refused while a question in it is open. */
  readonly onAcceptProposal?: () => Promise<string | null>
  /** Live run questions waiting on a person's answer, shown first in the drawer (ts-0391-ep). */
  readonly waitingQuestions?: readonly QueueItem[]
  /** Whether a question answer is currently being sent. */
  readonly questionSending?: boolean
  /** The id of the waiting question whose answer is on its way. */
  readonly answeringQuestion?: string | null
  /** Sends an answer to a waiting run question right from the drawer (ts-0391-ep). */
  readonly onAnswerQuestion?: (item: QueueItem, answer: DrawerQuestionAnswer) => Promise<string | null>
}

/** The heading takes the focus when a crumb or the arrow shows another target, so that the focus is not lost. */
export const HEADING =
  'text-base leading-snug font-semibold break-words focus-visible:outline-2 focus-visible:outline-ring'

export function DrawerView(props: DrawerViewProps) {
  const { shown, got, problem, data, shut, onFlip, onClose } = props
  const input: DrawerInput | null = got === null ? null : { shown, got, data, board: props.board, now: props.now }
  const { category, status } = (got?.task ?? shown).state
  const untrusted = untrustWhy(got?.task ?? shown)
  const current = got?.task ?? shown
  const planTarget = planTargetOf(current)
  const openQuestions = current.kind === 'proposal' ? openIncludedQuestionsOf(current, data) : []
  const [accepting, setAccepting] = useState(false)
  const [acceptError, setAcceptError] = useState<string | null>(null)
  const acceptProposal = async () => {
    if (props.onAcceptProposal === undefined) return
    if (openQuestions.length > 0) {
      const names = openQuestions.map((q) => `${q.id} (${q.title})`).join(', ')
      setAcceptError(`Cannot accept while open questions remain: ${names}`)
      return
    }
    setAccepting(true)
    setAcceptError(null)
    const err = await props.onAcceptProposal()
    setAccepting(false)
    if (err !== null) setAcceptError(err)
  }
  return (
    <aside
      aria-label="Task drawer"
      className="flex h-full w-full min-w-0 flex-col border-l bg-card"
    >
      <header className="flex shrink-0 flex-col gap-1.5 border-b px-4 py-3">
        {props.crumbs}
        <div className="flex flex-wrap items-center gap-2">
          <Badge variant="outline" className={cn('font-normal', TEXT[category])}>
            <span className={cn('size-2 rounded-full', DOT[category])} />
            {status}
          </Badge>
          <span className="text-sm whitespace-nowrap text-muted-foreground">{categoryWords(category)}</span>
          {untrusted === null ? null : <UntrustedMark why={untrusted} />}
          <span className="flex-1" />
          <span className="font-mono text-xs text-muted-foreground">{tailOf(shown.key)}</span>
          {props.onDiscuss === undefined ? null : (
            <DiscussButton target={{ kind: 'task', taskId: shown.key }} onDiscuss={props.onDiscuss} />
          )}
          {props.onPlan !== undefined && planTarget !== null ? (
            <Button variant="outline" size="sm" onClick={() => props.onPlan!(planTarget)}>
              Plan…
            </Button>
          ) : null}
          {props.onAcceptProposal !== undefined && current.kind === 'proposal' && status !== 'accepted' ? (
            <Button
              size="sm"
              variant="outline"
              disabled={accepting || openQuestions.length > 0}
              title={
                openQuestions.length > 0
                  ? `Resolve or drop open questions first: ${openQuestions.map((q) => q.id).join(', ')}`
                  : 'Accept this proposal'
              }
              onClick={() => void acceptProposal()}
            >
              {accepting ? 'Accepting…' : 'Accept proposal'}
            </Button>
          ) : null}
          {props.onLaunch !== undefined && category === 'ready' ? (
            <Button
              size="sm"
              onClick={() => props.onLaunch!({ key: shown.key, title: shown.title, status })}
            >
              Launch the task…
            </Button>
          ) : null}
          <Button variant="ghost" size="sm" aria-label="Close the task drawer" onClick={onClose}>
            Close
          </Button>
        </div>
        <h2 data-drawer-heading tabIndex={-1} className={HEADING}>
          {shown.title}
        </h2>
        {untrusted === null ? null : (
          <Callout tone="info" role="note" className="px-3 py-2 text-sm leading-snug break-words">
            <b className="font-semibold">Untrusted.</b> {untrusted}
          </Callout>
        )}
        <p className="text-sm text-muted-foreground">{readOnlyLine(current, data)}</p>
        {props.onAcceptProposal !== undefined && current.kind === 'proposal' && openQuestions.length > 0 ? (
          <p role="note" className="text-xs text-muted-foreground">
            {`Cannot accept while open question${openQuestions.length === 1 ? ' is' : 's are'} unresolved: `}
            {openQuestions.map((q) => q.id).join(', ')}
          </p>
        ) : null}
        {acceptError === null ? null : (
          <p role="alert" className="text-xs text-destructive">
            {acceptError}
          </p>
        )}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <WaitingQuestions
          items={props.waitingQuestions ?? []}
          now={props.now}
          sending={props.questionSending === true}
          answering={props.answeringQuestion ?? null}
          onAnswer={props.onAnswerQuestion}
        />
        {problem === null ? null : (
          <div className="px-4 py-3">
            <ListState kind="error" title="The task could not be read." reason={problem} />
          </div>
        )}
        {input === null ? (
          problem === null ? (
            <div className="px-4 py-3">
              <ListState kind="loading" label="Loading the task" />
            </div>
          ) : null
        ) : (
          <>
            <FlowCallouts callouts={flowOf(input)} onOpenTask={props.onOpenTask} />
            {props.operations}
            {partsOf(input).map((part) => (
              <PartSection
                key={part.id}
                id={part.id}
                title={part.title}
                note={part.note}
                folded={shut.includes(part.id)}
                onFlip={() => onFlip(part.id)}
              >
                <PartBody
                  id={part.id}
                  input={input}
                  changes={props.changes}
                  bodies={props.bodies ?? null}
                  waitingQuestions={props.waitingQuestions ?? []}
                  onShowQueue={props.onShowQueue}
                  onAnswerDecision={props.onAnswerDecision}
                  onOpenTask={props.onOpenTask}
                  onOpenFile={props.onOpenFile}
                />
              </PartSection>
            ))}
          </>
        )}
      </div>
    </aside>
  )
}

/**
 * What the task's own flow fields say, in callouts of their own above the parts (notes 89 to 96). Everything in them is
 * text: an id of a task on the board in a reason opens that task, and the rest is React text.
 */
function FlowCallouts({
  callouts,
  onOpenTask,
}: {
  callouts: readonly FlowCallout[]
  onOpenTask: (key: string) => void
}) {
  if (callouts.length === 0) return null
  return (
    <div data-flow className="flex flex-col gap-2 border-b px-4 py-3">
      {callouts.map((callout) => (
        <Callout
          key={callout.id}
          tone={callout.tone}
          role={callout.id === 'wait' ? 'status' : 'note'}
          className="min-w-0 px-3 py-2 text-sm leading-snug break-words"
        >
          <p>
            <b className="font-semibold">{callout.head}</b>{' '}
            {callout.body.map((piece, index) =>
              piece.open === undefined ? (
                piece.em === true ? (
                  <i key={index}>{piece.text}</i>
                ) : (
                  <span key={index}>{piece.text}</span>
                )
              ) : (
                <button
                  key={index}
                  type="button"
                  data-open={piece.open}
                  onClick={() => onOpenTask(piece.open!)}
                  className={
                    'cursor-pointer font-mono text-xs underline focus-visible:outline-2 focus-visible:outline-ring'
                  }
                >
                  {piece.text}
                </button>
              ),
            )}
          </p>
          {callout.note === null ? null : <p className="pt-0.5 text-xs">{callout.note}</p>}
        </Callout>
      ))}
    </div>
  )
}

interface PartSectionProps {
  readonly id: string
  readonly title: string
  /** A few quiet words beside the title. */
  readonly note?: string | null
  readonly folded: boolean
  readonly onFlip: () => void
  readonly children: ReactNode
}

/** A part of a drawer: a header that folds it, and its body. The task's parts and the epic's are drawn alike. */
export function PartSection({ id, title, note, folded, onFlip, children }: PartSectionProps) {
  return (
    <section data-part={id} className="border-b px-4 py-2.5 last:border-b-0">
      <h3 className="text-sm font-semibold">
        <button
          type="button"
          aria-expanded={!folded}
          onClick={onFlip}
          className={cn(
            'flex w-full cursor-pointer items-center gap-1.5 py-1 text-left',
            'focus-visible:outline-2 focus-visible:outline-ring',
          )}
        >
          <Chevron folded={folded} />
          <span>{title}</span>
          {note === undefined || note === null ? null : (
            <span className="text-xs font-normal text-muted-foreground">{note}</span>
          )}
        </button>
      </h3>
      {folded ? null : <div className="fold-in pt-1 pb-1 break-words">{children}</div>}
    </section>
  )
}

/** The chevron of a folding header, which points down when open and right when folded. */
export function Chevron({ folded }: { folded: boolean }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      className={cn(
        'size-3.5 shrink-0 text-muted-foreground transition-transform duration-(--dur-fast) ease-(--ease-out)',
        folded && '-rotate-90',
      )}
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
    >
      <path d="M4 6l4 4 4-4" />
    </svg>
  )
}

interface PartBodyProps {
  readonly id: PartId
  readonly input: DrawerInput
  readonly changes: ChangesRead | null
  readonly bodies: Bodies | null
  readonly waitingQuestions: readonly QueueItem[]
  readonly onShowQueue: (() => void) | undefined
  readonly onAnswerDecision: DrawerViewProps['onAnswerDecision']
  readonly onOpenTask: (key: string) => void
  readonly onOpenFile: (target: DiffTarget) => void
}

function PartBody({
  id,
  input,
  changes,
  bodies,
  waitingQuestions,
  onShowQueue,
  onAnswerDecision,
  onOpenTask,
  onOpenFile,
}: PartBodyProps) {
  const { got, data } = input
  const task = got.task ?? input.shown
  const source = data.sources.find((each) => each.name === task.key.slice(0, task.key.indexOf(':')))
  switch (id) {
    case 'description':
      return <Markdown text={got.task?.body ?? ''} />
    case 'decisions':
      return (
        <DecisionsPart
          list={decisionsOf(got, data, bodies, input.now)}
          onShowQueue={onShowQueue}
          onAnswerDecision={onAnswerDecision}
          onOpenTask={onOpenTask}
        />
      )
    case 'questions':
      return (
        <QuestionsPart
          questions={got.questions ?? []}
          waitingIds={new Set(waitingQuestions.map((item) => item.id))}
          now={input.now}
        />
      )
    case 'waits':
      return (
        <LinkRows
          links={blockingLinks(got, source)?.waits ?? []}
          empty="Nothing. It can start."
          hint="A task shows here when this one is set to wait on it."
          onOpenTask={onOpenTask}
        />
      )
    case 'unblocks':
      return (
        <LinkRows
          links={blockingLinks(got, source)?.unblocks ?? []}
          empty="Nothing waits on it."
          hint="A task shows here when it is set to wait on this one."
          onOpenTask={onOpenTask}
        />
      )
    case 'carries':
    case 'carried-by':
    case 'folded-into':
    case 'absorbed':
    case 'supersedes':
    case 'superseded-by':
      return (
        <LinkRows links={flowLinks(got).find((each) => each.id === id)?.links ?? []} empty="" onOpenTask={onOpenTask} />
      )
    case 'links':
      return <TypedLinks rows={linkRows(got, source)} onOpenTask={onOpenTask} />
    case 'part-of':
      return <PartOfChips input={input} />
    case 'checklist':
      return <Checklist task={task} now={input.now} />
    case 'claims':
      return <Claims task={task} />
    case 'coverage':
      return <Coverage task={task} />
    case 'changes':
      return <ChangesPart changes={changes} onOpenFile={onOpenFile} />
    case 'fields':
      return source === undefined ? null : <Fields task={task} source={source} />
    case 'copies':
      return <Copies rows={copyRows(input)} />
    case 'details':
      return <Details input={input} />
  }
}

type RunQuestionRow = NonNullable<Got['questions']>[number]

const QUESTION_KIND_WORDS: Record<RunQuestionRow['kind'], string> = {
  ask_human: 'Question',
  human_phase: 'Human step',
  follow_up: 'Follow-up',
}

/**
 * Live run questions waiting on a person, drawn first in the drawer above every other section (0.8; notes 40, 44, 45;
 * ts-0391-ep). Shows what the agent offers and a box for the answer; sending it resumes the run and clears the Queue.
 */
function WaitingQuestions({
  items,
  now,
  sending,
  answering,
  onAnswer,
}: {
  items: readonly QueueItem[]
  now: number
  sending: boolean
  answering: string | null
  onAnswer: DrawerViewProps['onAnswerQuestion']
}) {
  if (items.length === 0) return null
  return (
    <section
      data-waiting-questions
      aria-label="Needs you"
      className="flex flex-col gap-2 border-b bg-ask-tint/60 px-4 py-3"
    >
      {items.map((item) => (
        <WaitingQuestionCard
          key={item.id}
          item={item}
          now={now}
          sending={sending}
          busy={answering === item.id}
          onAnswer={onAnswer}
        />
      ))}
    </section>
  )
}

function WaitingQuestionCard({
  item,
  now,
  sending,
  busy,
  onAnswer,
}: {
  item: QueueItem
  now: number
  sending: boolean
  busy: boolean
  onAnswer: DrawerViewProps['onAnswerQuestion']
}) {
  const [draft, setDraft] = useState('')
  const [raiseDraft, setRaiseDraft] = useState('5')
  const [error, setError] = useState<string | null>(null)
  const takes = (kind: QueueItem['answers'][number]) => item.answers.includes(kind)
  const tokens = item.tokens ?? []
  const hasBox = takes('text') || tokens.length > 0 || takes('proceed')
  const parsedRaise = Number(raiseDraft.trim())
  const validRaise = raiseDraft.trim() !== '' && Number.isFinite(parsedRaise) && parsedRaise > 0
  const send = async (answer: DrawerQuestionAnswer) => {
    if (onAnswer === undefined) return
    setError(null)
    const refused = await onAnswer(item, answer)
    if (refused !== null) {
      setError(refused)
      return
    }
    if (answer.type === 'text') setDraft('')
  }
  const onSubmit = (event: FormEvent) => {
    event.preventDefault()
    const trimmed = draft.trim()
    if (trimmed === '') return
    void send({ type: 'text', text: trimmed })
  }
  const onRaise = (event: FormEvent) => {
    event.preventDefault()
    if (!validRaise) return
    void send({ type: 'raise_cap', amountUsd: parsedRaise })
  }
  const meta = [
    item.kind === 'human_phase' ? 'Human step' : 'Question',
    item.run,
    item.phase,
    whenWords(item.since_ms, now),
  ]
    .filter((part) => part != null && part !== '')
    .join(' · ')
  return (
    <div
      data-waiting-question={item.id}
      className="flex flex-col gap-2 rounded-md border border-ask-edge bg-card p-3 text-sm"
    >
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant="warning" data-tone="warning">
          Needs you
        </Badge>
        <span className="text-xs text-muted-foreground">{meta}</span>
      </div>
      <p className="font-semibold break-words">{item.title}</p>
      {item.show.length === 0 ? null : (
        <p className="font-mono text-xs text-muted-foreground">{`See: ${item.show.join(', ')}`}</p>
      )}
      {takes('raise_cap') ? (
        <form className="flex flex-wrap items-center gap-1.5" onSubmit={onRaise}>
          <label className="flex items-center gap-1 text-xs text-muted-foreground">
            <span>+$</span>
            <input
              type="number"
              min="0.01"
              step="any"
              aria-label="Raise budget cap (USD)"
              value={raiseDraft}
              disabled={sending || onAnswer === undefined}
              onChange={(event) => setRaiseDraft(event.target.value)}
              className="w-20 rounded-md border bg-background px-2 py-1 text-xs text-foreground"
            />
          </label>
          <Button
            type="submit"
            size="sm"
            disabled={sending || onAnswer === undefined || !validRaise}
          >
            Raise the limit
          </Button>
        </form>
      ) : null}
      {tokens.length === 0 && !takes('proceed') && !takes('dismiss') && !takes('stop') ? null : (
        <div className="flex flex-wrap gap-1.5">
          {tokens.map((token) => (
            <Button
              key={token}
              type="button"
              size="sm"
              variant="outline"
              disabled={sending || onAnswer === undefined}
              onClick={() => void send({ type: 'text', text: token })}
            >
              {token}
            </Button>
          ))}
          {takes('proceed') ? (
            <Button
              type="button"
              size="sm"
              disabled={sending || onAnswer === undefined}
              onClick={() => void send({ type: 'proceed' })}
            >
              Proceed
            </Button>
          ) : null}
          {takes('dismiss') ? (
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={sending || onAnswer === undefined}
              onClick={() => void send({ type: 'dismiss' })}
            >
              Dismiss
            </Button>
          ) : null}
          {takes('stop') ? (
            <Button
              type="button"
              size="sm"
              variant="destructive"
              disabled={sending || onAnswer === undefined}
              onClick={() => void send({ type: 'stop' })}
            >
              Stop run
            </Button>
          ) : null}
        </div>
      )}
      {hasBox ? (
        <form className="flex flex-col gap-2" onSubmit={onSubmit}>
          <Textarea
            aria-label="Answer the question"
            placeholder="Write your answer…"
            value={draft}
            disabled={sending || onAnswer === undefined}
            onChange={(event) => setDraft(event.target.value)}
          />
          <div className="flex items-center justify-between gap-2">
            {busy ? (
              <span role="status" className="text-xs text-muted-foreground">
                Sending your answer…
              </span>
            ) : (
              <span />
            )}
            <Button
              type="submit"
              size="sm"
              disabled={sending || onAnswer === undefined || draft.trim() === ''}
            >
              Send answer
            </Button>
          </div>
        </form>
      ) : null}
      {error === null ? null : (
        <Callout tone="error" role="alert" className="p-2 text-xs">
          {error}
        </Callout>
      )}
    </div>
  )
}

/** Every question a run asked about this task, newest first. A permission prompt is never listed (0.8). */
function QuestionsPart({
  questions,
  waitingIds,
  now,
}: {
  questions: readonly RunQuestionRow[]
  waitingIds: ReadonlySet<string>
  now: number
}) {
  const rows = questions.filter(
    (q) => q.kind === 'ask_human' || q.kind === 'human_phase' || q.kind === 'follow_up',
  )
  return (
    <ul className="flex flex-col gap-2">
      {rows.map((q, index) => {
        const phaseLabel =
          q.phase == null
            ? null
            : q.round != null && q.round > 1
              ? `${q.phase} (round ${q.round})`
              : q.phase
        const meta = [QUESTION_KIND_WORDS[q.kind], q.run, phaseLabel, whenWords(q.asked_ms, now)]
          .filter((part) => part != null && part !== '')
          .join(' · ')
        const waiting = q.answer == null && waitingIds.has(q.id)
        return (
          <li
            key={`${q.id}:${q.asked_ms}:${index}`}
            data-question={q.id}
            className="flex flex-col gap-1 rounded-md border px-2.5 py-2 text-sm"
          >
            <div className="flex flex-wrap items-baseline gap-x-1 text-xs text-muted-foreground">
              <span>{meta}</span>
            </div>
            <p className="font-semibold break-words">{q.text}</p>
            {q.answer != null ? (
              <p className="border-l-2 border-done pl-2 break-words whitespace-pre-wrap">
                {q.answer}
                {q.answered_by == null && q.answered_ms == null ? null : (
                  <span className="text-xs text-muted-foreground">
                    {[
                      '',
                      q.answered_by != null ? `by ${q.answered_by}` : null,
                      q.answered_ms != null ? whenWords(q.answered_ms, now) : null,
                    ]
                      .filter((part) => part !== null)
                      .join(' · ')}
                  </span>
                )}
              </p>
            ) : (
              <p className="text-xs text-muted-foreground">
                {waiting ? 'Waiting for your answer' : 'Unanswered'}
              </p>
            )}
          </li>
        )
      })}
    </ul>
  )
}

/** The id of a question: a button that opens its task when the board holds it, else plain text. */
function QuestionId({
  id,
  openKey,
  onOpenTask,
}: {
  id: string
  openKey: string | null
  onOpenTask: (key: string) => void
}) {
  if (openKey === null) return <span className="font-mono text-xs">{id}</span>
  return (
    <button
      type="button"
      data-open={openKey}
      onClick={() => onOpenTask(openKey)}
      className={cn(
        'cursor-pointer font-mono text-xs underline-offset-2 hover:underline',
        'focus-visible:outline-2 focus-visible:outline-ring',
      )}
    >
      {id}
    </button>
  )
}

const refKey = (ref: Ref) => (ref.openable ? ref.key : null)

/** The questions linked to the task, newest first. Read only: the answer is given in the Queue. Everything is text. */
function DecisionsPart({
  list,
  onShowQueue,
  onAnswerDecision,
  onOpenTask,
}: {
  list: ReturnType<typeof decisionsOf>
  onShowQueue: (() => void) | undefined
  onAnswerDecision: DrawerViewProps['onAnswerDecision']
  onOpenTask: (key: string) => void
}) {
  return (
    <div className="flex flex-col gap-2">
      <ul className="flex flex-col gap-2">
        {list.rows.map((row) => (
          <li
            key={row.key}
            data-decision={row.id}
            className="flex flex-col gap-1 rounded-md border px-2.5 py-2"
          >
            <DecisionRowView
              row={row}
              onShowQueue={onShowQueue}
              onAnswerDecision={onAnswerDecision}
              onOpenTask={onOpenTask}
            />
          </li>
        ))}
      </ul>
      {list.hidden === 0 ? null : (
        <p className="text-xs text-muted-foreground">
          {`${countOf(list.hidden, 'more answered decision')} ${list.hidden === 1 ? 'is' : 'are'} not shown`}
        </p>
      )}
    </div>
  )
}

function DecisionRowView({
  row,
  onShowQueue,
  onAnswerDecision,
  onOpenTask,
}: {
  row: DecisionRow
  onShowQueue: (() => void) | undefined
  onAnswerDecision: DrawerViewProps['onAnswerDecision']
  onOpenTask: (key: string) => void
}) {
  const struck = row.supersededBy !== null
  const [reply, setReply] = useState('')
  const [saving, setSaving] = useState(false)
  const [answerError, setAnswerError] = useState<string | null>(null)
  const submit = async (answer: { readonly choice?: string; readonly text?: string }) => {
    if (onAnswerDecision === undefined) return
    setSaving(true)
    setAnswerError(null)
    const err = await onAnswerDecision(row.key, answer)
    setSaving(false)
    if (err === null) setReply('')
    else setAnswerError(err)
  }
  return (
    <>
      <div className="flex flex-wrap items-baseline gap-x-1 text-xs text-muted-foreground">
        <QuestionId id={row.id} openKey={row.openable ? row.key : null} onOpenTask={onOpenTask} />
        <span>{` · ${row.how}`}</span>
        {row.state === 'open' ? (
          <>
            <span> · </span>
            <b className="font-semibold text-foreground">open</b>
          </>
        ) : row.settled === null ? null : (
          <span>{` · ${row.settled}`}</span>
        )}
      </div>
      <div className={cn('font-semibold break-words', struck && 'text-muted-foreground line-through')}>
        {row.title}
      </div>
      {row.state === 'open' ? (
        <div className="flex flex-col gap-1.5">
          <div className="flex flex-wrap items-center gap-1.5">
            {row.options.map((option) =>
              onAnswerDecision === undefined ? (
                <span
                  key={option}
                  data-option
                  className={cn(badgeVariants({ variant: 'outline' }), 'h-auto font-normal whitespace-normal')}
                >
                  {option === row.recommended ? `${option} (Recommended)` : option}
                </span>
              ) : (
                <Button
                  key={option}
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={saving}
                  onClick={() => void submit({ choice: option })}
                >
                  {option === row.recommended ? `${option} (Recommended)` : option}
                </Button>
              ),
            )}
            {onAnswerDecision === undefined && onShowQueue !== undefined ? (
              <Button variant="outline" size="sm" onClick={onShowQueue}>
                Answer on the Overview
              </Button>
            ) : null}
          </div>
          {onAnswerDecision === undefined ? null : (
            <div className="flex items-center gap-1.5">
              <input
                type="text"
                aria-label={`Decision for ${row.id}`}
                placeholder="Or answer in your own words…"
                value={reply}
                onChange={(e) => setReply(e.target.value)}
                className="min-w-0 flex-1 rounded-md border bg-background px-2 py-1 text-xs"
              />
              <Button
                type="button"
                variant="secondary"
                size="sm"
                disabled={saving || reply.trim() === ''}
                onClick={() => void submit({ text: reply.trim() })}
              >
                Record decision
              </Button>
            </div>
          )}
          {answerError === null ? null : (
            <p role="alert" className="text-xs text-destructive">
              {answerError}
            </p>
          )}
        </div>
      ) : null}
      {row.state === 'dropped' ? <p className="text-muted-foreground">Dropped</p> : null}
      {row.answer === null ? null : <AnswerLine answer={row.answer} />}
      {row.supersededBy === null ? null : (
        <p className="text-xs text-muted-foreground">
          {'Superseded by '}
          <QuestionId id={row.supersededBy.id} openKey={refKey(row.supersededBy)} onOpenTask={onOpenTask} />
        </p>
      )}
      {row.replaces === null ? null : (
        <p className="text-xs text-muted-foreground">
          {'Replaces '}
          <QuestionId id={row.replaces.id} openKey={refKey(row.replaces)} onOpenTask={onOpenTask} />
        </p>
      )}
    </>
  )
}

function AnswerLine({ answer }: { answer: NonNullable<DecisionRow['answer']> }) {
  const line = 'border-l-2 border-done pl-2 whitespace-pre-wrap break-words'
  switch (answer.kind) {
    case 'chose':
      return (
        <p className={line}>
          {'Chose '}
          <b className="font-semibold">{answer.text}</b>
          {answer.recommended ? ' (Recommended)' : ''}
        </p>
      )
    case 'words':
      return <p className={line}>{`In your words: ${answer.text}`}</p>
    case 'reading':
      return <ListState kind="loading" label="Loading the answer" />
    case 'none':
      return (
        <ListState
          kind="empty"
          title="No decision text is written."
          hint="The answer shows here once the decision is written down."
        />
      )
  }
}

function LinkRows({
  links,
  empty,
  hint,
  onOpenTask,
}: {
  links: readonly GotLink[]
  empty: string
  /** When a row fills the list, for its empty state (ts-0311-nv). Left out, the empty words show alone. */
  hint?: string
  onOpenTask: (key: string) => void
}) {
  if (links.length === 0) {
    return hint === undefined ? (
      <span className="text-muted-foreground">{empty}</span>
    ) : (
      <ListState kind="empty" title={empty} hint={hint} />
    )
  }
  return (
    <div className="flex flex-col gap-1.5">
      {links.map((link) =>
        link.missing ? (
          <div
            key={`${link.type}|${link.dir}|${link.key}`}
            className="flex items-center gap-2 rounded-md border px-2.5 py-1.5"
          >
            <span className="size-2 shrink-0 rounded-full bg-muted-foreground/40" />
            <span className="min-w-0 flex-1">{link.key}</span>
            <span className="text-xs text-muted-foreground">not a task</span>
          </div>
        ) : (
          <button
            key={`${link.type}|${link.dir}|${link.key}`}
            type="button"
            data-open={link.key}
            onClick={() => onOpenTask(link.key)}
            className={cn(
              'flex w-full cursor-pointer items-center gap-2 rounded-md border px-2.5 py-1.5 text-left',
              'hover:border-input hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring',
            )}
          >
            <span className={cn('size-2 shrink-0 rounded-full', DOT[link.category])} />
            <span className="min-w-0 flex-1">{linkWords(link)}</span>
            <span className="text-xs text-muted-foreground">{`${tailOf(link.key)} · ${link.status}`}</span>
          </button>
        ),
      )}
    </div>
  )
}

/** The links of every other type, each under what it is to this task, and the feature it reaches if it names one. */
function TypedLinks({ rows, onOpenTask }: { rows: readonly LinkRow[]; onOpenTask: (key: string) => void }) {
  return (
    <div className="flex flex-col gap-1.5">
      {rows.map(({ link, label }) => (
        <div key={`${link.type}|${link.dir}|${link.key}|${link.feature ?? ''}`} className="flex items-baseline gap-2">
          <span className="w-28 shrink-0 text-xs text-muted-foreground">{label}</span>
          <div className="min-w-0 flex-1">
            <LinkRows links={[link]} empty="" onOpenTask={onOpenTask} />
          </div>
          {link.feature === undefined || link.feature === null ? null : (
            <Badge variant="outline" className="font-mono font-normal">
              {link.feature}
            </Badge>
          )}
        </div>
      ))}
    </div>
  )
}

/** A checklist, read only: the boxes are shown and cannot be changed here. */
function Checklist({ task, now }: { task: Task; now: number }) {
  return (
    <ul className="flex flex-col gap-1.5">
      {checklistRows(task, now).map((row) => (
        <li key={row.id} className="flex items-baseline gap-2">
          <input type="checkbox" checked={row.checked} disabled readOnly aria-label={row.id} />
          <span className="font-mono text-xs">{row.id}</span>
          <span className="text-xs text-muted-foreground">{row.state}</span>
          {row.note === '' ? null : <span className="min-w-0 flex-1 text-xs break-words">{row.note}</span>}
        </li>
      ))}
    </ul>
  )
}

function Claims({ task }: { task: Task }) {
  return (
    <ul className="flex flex-col gap-1.5">
      {claimRows(task).map((row) => (
        <li key={row.id} className="flex items-baseline gap-2">
          <span className="font-mono text-xs">{row.id}</span>
          <span>{row.words}</span>
        </li>
      ))}
    </ul>
  )
}

function Coverage({ task }: { task: Task }) {
  return (
    <ul className="flex flex-col gap-1">
      {coverageLines(task).map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  )
}

function PartOfChips({ input }: { input: DrawerInput }) {
  const { epic, collections, views } = partOf(input)
  return (
    <div className="flex flex-wrap gap-1.5">
      {epic === null ? null : <Badge variant="outline">{epic}</Badge>}
      {collections.map((name) => (
        <Badge key={`collection-${name}`} variant="outline" className="font-normal text-muted-foreground">
          {name}
        </Badge>
      ))}
      {views.map((name) => (
        <Badge key={`view-${name}`} variant="outline" className="font-normal text-muted-foreground">
          {`view: ${name}`}
        </Badge>
      ))}
    </div>
  )
}

function Fields({ task, source }: { task: Task; source: TasksData['sources'][number] }) {
  return (
    <>
      <dl className="grid grid-cols-[minmax(0,9rem)_minmax(0,1fr)] gap-x-3 gap-y-1.5">
        {fieldRows(task, source).map((row) => (
          <div key={row.id} className="contents">
            <dt className="text-muted-foreground">{row.label}</dt>
            <dd>{row.value ?? <span className="text-muted-foreground">not set</span>}</dd>
          </div>
        ))}
      </dl>
      {source.pack === undefined || source.pack === null ? null : (
        <p className="pt-2 text-xs text-muted-foreground">{`Declared by ${source.pack}.`}</p>
      )}
    </>
  )
}

const NOTE_WORDS = { shown: 'shown on the board', differs: 'differs from main', same: 'same as main' } as const

function Copies({ rows }: { rows: readonly CopyRow[] }) {
  if (rows.length === 0) {
    return (
      <ListState kind="empty" title="No copy of it is listed." hint="A copy shows here when a worktree holds one." />
    )
  }
  return (
    <table className="w-full text-sm">
      <thead>
        <tr className="text-left text-xs text-muted-foreground">
          <th className="py-1 font-normal">Copy</th>
          <th className="py-1 font-normal">Status</th>
          <th className="py-1 font-normal">
            <span className="sr-only">Compared with the board</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.id} className={cn('border-t align-top', row.note === 'differs' && 'bg-ask-tint')}>
            <td className="py-1.5 pr-2">
              <b className="font-semibold">{row.label}</b>
              <br />
              <span className="text-xs break-all text-muted-foreground">{row.where}</span>
            </td>
            {row.other === null ? (
              <>
                <td className="py-1.5 pr-2">
                  <span className={cn('inline-flex items-center gap-1.5', TEXT[row.category])}>
                    <span className={cn('size-2 rounded-full', DOT[row.category])} />
                    {row.status}
                  </span>
                </td>
                <td className="py-1.5 text-muted-foreground">{row.note === null ? '' : NOTE_WORDS[row.note]}</td>
              </>
            ) : (
              <td colSpan={2} className="py-1.5">
                <Badge variant="outline" className="border-destructive/40 font-normal text-destructive">
                  Same id, another task
                </Badge>
                <div>{row.other.title}</div>
                <div className="font-mono text-xs break-all text-muted-foreground">{row.other.path}</div>
              </td>
            )}
          </tr>
        ))}
      </tbody>
    </table>
  )
}

function Details({ input }: { input: DrawerInput }): ReactNode {
  const { rows, raw } = detailsOf(input)
  return (
    <>
      <dl className="grid grid-cols-[minmax(0,5rem)_minmax(0,1fr)] gap-x-3 gap-y-1.5">
        {rows.map((row) => (
          <div key={row.name} className="contents">
            <dt className="text-muted-foreground">{row.name}</dt>
            <dd className={cn(row.mono === true && 'font-mono text-xs break-all')}>{row.value}</dd>
          </div>
        ))}
      </dl>
      <pre className="mt-2 overflow-x-auto rounded-md bg-muted p-2.5 text-xs">{raw}</pre>
    </>
  )
}
