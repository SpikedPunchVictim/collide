// The one-item Queue of the thin loop (Stage 3c; 0.11, Queue): a permission request, with what the agent asks to do,
// a host the run wants (`HostCard.tsx`), a run that is ready to review, and a confirmation the CLI asked for (a
// person-only write, 0.10). An item of another kind is listed and not answered here (Stage 9a).
import { Callout } from '@/components/callout'
import { type FormEvent, useMemo, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Textarea } from '@/components/ui/textarea'
import { MAX_ANIMATED_CHANGES } from '@/lib/motion'
import { cn } from '@/lib/utils'
import { ListState } from '../components/list-state.tsx'
import { QUEUE_KIND_WORDS } from '../components/words.ts'
import type { Clock } from '../tasks/live.ts'
import { DiffLines } from '../drawer/DiffLines.tsx'
import { countOf, countWords as digitsOf } from '../lib/format.ts'
import { type DiffLine, patchLines } from '../drawer/diff.ts'
import {
  CacheBadge,
  ColdResumeToggle,
  type ColdResumeMode,
  formatColdReprompt,
  formatResetTime,
} from './CacheCountdown.tsx'
import {
  type DiffComment,
  addDiffComment,
  clearDraftComments,
  deleteDiffComment,
  editDiffComment,
  formatStructuredReprompt,
  readDraftComments,
  writeDraftComments,
} from './diff-comments.ts'
import { HostCard, type HostActions, WhyItAsks } from './HostCard.tsx'
import { hasProblemCheck, parseLookHereFirst, sortReviewChecks } from './review.ts'
import { SourceCheckCard, type SourceCheckActions } from './SourceCheckCard.tsx'
import { StatusCheckCard, type StatusCheckActions } from './StatusCheckCard.tsx'
import type { SourceFacts } from './source-facts.ts'
import { type Budget, costWords, dollarsWords, largeBudgetWarning } from './budget.ts'
import type { DiffResult, FoldedLine, FollowUp, FollowUpAnswer, QueueItem, RefFinding, RunRecord } from './types.ts'
import { DiscussButton } from '../desk/DiscussButton.tsx'
import { batchSelection, isOpenFollowUp, isTaskFollowUp, parseSuggest, unkept } from './follow-ups.ts'
import { useOfferRuling } from '../runs/ruling-offer.tsx'
import { FLAG_STAYS_WORDS, refFindingPieces } from './ref-findings.ts'
import type { LoopState } from './state.ts'
import {
  INPUT_UNKNOWN_WORDS,
  REQUEST_WORDS,
  acceptQuestionWords,
  countWords,
  discardFollowUpWords,
  fileStatusWords,
  formatQuestionReprompt,
  unlistedPlanItemsWords,
} from './words.ts'

export interface QueueActions extends HostActions, SourceCheckActions, StatusCheckActions {
  readonly allowOnce: (item: string) => Promise<void>
  readonly deny: (item: string) => Promise<void>
  readonly accept: (item: string) => Promise<void>
  readonly acceptLeavingPrivate: (item: string) => Promise<void>
  readonly keepAndAccept: (item: string) => Promise<void>
  readonly cancelAccept: () => void
  readonly keepFollowUp: (key: string) => Promise<void>
  readonly foldFollowUp?: (key: string, into: string) => Promise<boolean>
  readonly carryFollowUp?: (key: string) => Promise<void>
  readonly dismissFollowUp?: (key: string, reason?: string) => Promise<boolean>
  readonly answerFollowUps?: (keys: readonly string[], answer: FollowUpAnswer) => Promise<boolean>
  readonly resolveFollowUpQuestion?: (key: string, choice: string) => Promise<string | null>
  readonly dismiss: (item: string) => Promise<void>
  readonly proceed?: (item: string) => Promise<void>
  readonly stopItem?: (item: string) => Promise<void>
  readonly answerText?: (item: string, text: string) => Promise<string | null>
  readonly reprompt: (item: string, words: string) => Promise<void>
  readonly discard: (item: string) => Promise<void>
  readonly keep: () => void
  readonly pickFile: (path: string | null) => Promise<void>
  readonly openItem: (item: string) => Promise<void>
  readonly dismissRefusal: () => void
}

export interface QueueProps {
  /** The item of the run the page follows, or null when nothing waits on that run. */
  readonly open: QueueItem | null
  readonly others: readonly QueueItem[]
  readonly diff: DiffResult | null
  /** Why the changes could not be read, when they could not. */
  readonly diffProblem: string | null
  /** What the run left for the person, and why it could not be read, when it could not (ts-0240-fu). */
  readonly followUps: readonly FollowUp[]
  readonly followUpsProblem: string | null
  /** Lines folded into the run's task's `## Success criteria` after the run started (0.10, Task flow). */
  readonly foldedAfterStart?: readonly FoldedLine[]
  /** Accept was pressed with a follow-up not kept: the card asks what to do with them. */
  readonly askingAccept: boolean
  readonly picked: string | null
  readonly patch: { readonly text: string; readonly truncated: boolean } | null
  readonly sending: boolean
  /** The item whose answer is on its way, and the one whose run is being opened. */
  readonly answering?: LoopState['answering']
  readonly opening?: LoopState['opening']
  /** Why an answer to a card, or opening its run, failed: the card says so. */
  readonly refusal?: { readonly item: string; readonly message: string } | null
  /** The daemon's refusal of a host answer, which the card it came from shows (ts-0254-dc). */
  readonly hostRefusal: LoopState['hostRefusal']
  /** Opens Settings on the Hosts tab for the item's run's board (`run.hosts`, ts-0486-hk). */
  readonly onOpenHosts?: (item: QueueItem) => void
  /** What the board says of each source card, by item id (ts-0289-fe). */
  readonly sourceFacts: LoopState['sourceFacts']
  readonly confirmingDiscard: boolean
  /** The "Stop at $" field read: a send-back is capped at it (ts-0235-bk). */
  readonly budget: Budget
  /** The record of the run on the card, whose cost the review shows. */
  readonly record: RunRecord | null
  /** Puts a Discuss reference line in the Desk without sending (ts-0462-ap). */
  readonly onDiscuss?: (line: string) => void
  readonly actions: QueueActions
  /**
   * Which of the four list states the Queue is in (ts-0309-ga; note 106). Left out, the Queue is read and shows its
   * cards, or its empty words when it has none.
   */
  readonly listState?: QueueListState
  /** The clock the loading delay runs on, and the delay; a test passes 0 to draw the bars at once. */
  readonly clock?: Clock
  readonly loadingDelayMs?: number
}

/**
 * The Queue's state as a list: being read for the first time; read; not read (the rows of the last read stay, marked
 * as of `asOf`); or denied, because the board's packs are not trusted yet.
 */
export type QueueListState =
  | { readonly kind: 'read' }
  | { readonly kind: 'loading' }
  | { readonly kind: 'error'; readonly reason: string; readonly asOf: number | null; readonly onRetry: () => void }
  | { readonly kind: 'denied'; readonly onTrust: () => void }

/** The Queue's words in each state, from the mock (`QUEUE_WORDS`, round 16). */
export const QUEUE_WORDS = {
  loading: 'Loading the queue',
  empty: 'Nothing waits on you.',
  hint: 'A question, a host or a source check shows here when a run or a source needs you.',
  error: 'What waits for you could not be read.',
  deniedTitle: "This board's packs are not trusted yet",
  deniedWhy: 'A pack runs code on this Mac, so Collide asks nothing of it until you trust it.',
  deniedAction: 'Review and trust…',
} as const

/** The reason under the error when contact with the daemon was lost (a lost connection keeps the cards). */
export const QUEUE_LOST_REASON = 'The daemon did not answer. Nothing was changed, and the last cards stay below.'

/** The red line for a branch or tag the run changed: one sentence a finding, the names as text and as code. */
/** A card that waits for the person's answer. A review is not one: it is long, and is read before it is answered. */
const ASKS = 'border-ask-edge bg-ask-tint'

function RefFindings({ findings }: { readonly findings: readonly RefFinding[] }) {
  return (
    <div role="note" aria-label="Branches the run changed" className="flex flex-col gap-1">
      {findings.map((finding, at) => (
        <Callout key={at} tone="error" className="p-3">
          {refFindingPieces(finding).map((piece, i) => {
            if (piece.code === true) {
              return (
                <code key={i} className="font-mono">
                  {piece.text}
                </code>
              )
            }
            return piece.strong === true ? <strong key={i}>{piece.text}</strong> : piece.text
          })}
        </Callout>
      ))}
    </div>
  )
}


/** Where a follow-up is, in words: private, kept in the checkout and not committed, folded, dismissed, or answered. */
function followUpWhere(followUp: FollowUp): string {
  if (followUp.foldedInto != null && followUp.foldedInto !== '') {
    return `Folded into ${followUp.foldedInto}.`
  }
  if (followUp.category === 'dropped') {
    const why = followUp.reason != null && followUp.reason !== '' ? ` Reason: ${followUp.reason}` : ''
    return `Dismissed.${why}`
  }
  if (followUp.kind === 'question' && followUp.decision != null && followUp.decision !== '') {
    return `Answered: ${followUp.decision}`
  }
  switch (followUp.where) {
    case 'private':
      return 'Private: it is not in your plan.'
    case 'kept':
      return `Kept. The file is at ${followUp.path ?? 'the checkout'}, in your checkout. It is not committed.`
    case 'branch':
      return 'Comes with Accept'
  }
}

/** A confirmation has no run to open: a person answers it where it is listed. */
function ConfirmationRow({
  item,
  sending,
  actions,
}: {
  readonly item: QueueItem
  readonly sending: boolean
  readonly actions: QueueActions
}) {
  const takes = (kind: QueueItem['answers'][number]) => item.answers.includes(kind)
  return (
    <>
      <span>
        <span className="block font-medium">{item.title}</span>
        <span className="block text-muted-foreground">{QUEUE_KIND_WORDS[item.kind]}</span>
      </span>
      <span className="flex gap-2">
        {takes('accept') ? (
          <Button size="sm" disabled={sending} onClick={() => void actions.accept(item.id)}>
            {item.run == null ? 'Accept the request' : 'Confirm the accept'}
          </Button>
        ) : null}
        {takes('dismiss') ? (
          <Button variant="outline" size="sm" disabled={sending} onClick={() => void actions.dismiss(item.id)}>
            Dismiss the card
          </Button>
        ) : null}
      </span>
    </>
  )
}

/**
 * The Queue's list state (note 106): loading until the first reload, an error while a reload fails or contact is lost
 * (the cards of the last reload stay, as of its time), denied while the board's packs wait for trust, else read.
 */
export function queueListState(
  state: Pick<LoopState, 'loading' | 'problem' | 'connection' | 'readAt'>,
  retry: () => void,
  onTrust: (() => void) | null,
): QueueListState {
  if (state.problem !== null) return { kind: 'error', reason: state.problem, asOf: state.readAt, onRetry: retry }
  if (state.connection === 'lost') {
    return { kind: 'error', reason: QUEUE_LOST_REASON, asOf: state.readAt, onRetry: retry }
  }
  if (state.loading) return { kind: 'loading' }
  if (onTrust !== null) return { kind: 'denied', onTrust }
  return { kind: 'read' }
}

export function Queue(props: QueueProps) {
  const { open } = props
  const isCard = (item: QueueItem) =>
    item.kind === 'source_check' || item.kind === 'status_check' || item.kind === 'questions_keep'
  const cards = props.others.filter(isCard)
  const others = props.others.filter((item) => !isCard(item))
  const nothing = open === null && others.length === 0 && cards.length === 0
  const state = props.listState ?? { kind: 'read' }
  const rows = nothing ? null : <QueueRows {...props} cards={cards} rest={others} />
  return (
    <section aria-labelledby="queue-heading" className="flex flex-col gap-3">
      <h2 id="queue-heading" className="text-lg font-semibold">
        Needs you
      </h2>
      {state.kind === 'error' ? (
        <ListState
          kind="error"
          title={QUEUE_WORDS.error}
          reason={state.reason}
          onRetry={state.onRetry}
          asOf={rows === null ? null : state.asOf}
        >
          {rows}
        </ListState>
      ) : !nothing ? (
        rows
      ) : state.kind === 'loading' ? (
        <ListState kind="loading" label={QUEUE_WORDS.loading} clock={props.clock} delayMs={props.loadingDelayMs} />
      ) : state.kind === 'denied' ? (
        <ListState
          kind="denied"
          title={QUEUE_WORDS.deniedTitle}
          why={QUEUE_WORDS.deniedWhy}
          action={QUEUE_WORDS.deniedAction}
          onAction={state.onTrust}
        />
      ) : (
        <ListState kind="empty" title={QUEUE_WORDS.empty} hint={QUEUE_WORDS.hint} />
      )}
    </section>
  )
}

/** The cards the Queue holds: the followed run's item, the source and status checks, then the rest. */
function QueueRows(
  props: QueueProps & { readonly cards: readonly QueueItem[]; readonly rest: readonly QueueItem[] },
) {
  const { open, cards, rest: others } = props
  const animate = (open === null ? 0 : 1) + cards.length + others.length <= MAX_ANIMATED_CHANGES
  const enter = animate ? 'card-in' : undefined
  return (
    <div className="flex flex-col gap-3">
      {open === null ? null : (
        <div key={open.id} className={enter}>
          <Item {...props} item={open} />
        </div>
      )}
      {cards.map((item) => {
        if (item.kind === 'questions_keep') {
          return (
            <div key={item.id} className={enter}>
              <Item {...props} item={item} />
            </div>
          )
        }
        const CheckCard = item.kind === 'status_check' ? StatusCheckCard : SourceCheckCard
        return (
          <div key={item.id} className={enter}>
            <CheckCard
              item={item}
              facts={props.sourceFacts[item.id]}
              sending={props.sending}
              actions={props.actions}
            />
          </div>
        )
      })}
      {others.length === 0 ? null : (
        <div className="flex flex-col gap-2">
          <h3 className="text-sm font-medium text-muted-foreground">Also waiting</h3>
          <ul className="flex flex-col gap-2">
            {others.map((item) =>
              answersInList(item) ? (
                <li key={item.id} className={enter}>
                  <Item {...props} item={item} listed />
                </li>
              ) : (
                <li
                  key={item.id}
                  className={cn(
                    'flex flex-wrap items-center justify-between gap-2 rounded-lg border p-3 text-base',
                    'transition-[color,background-color,border-color] duration-(--dur-normal) ease-(--ease-in-out)',
                    enter,
                  )}
                >
                  {item.kind === 'confirmation' ? (
                    <ConfirmationRow item={item} sending={props.sending} actions={props.actions} />
                  ) : (
                    <>
                      <span>
                        <span className="block font-medium">{item.title}</span>
                        <span className="block text-muted-foreground">{QUEUE_KIND_WORDS[item.kind]}</span>
                      </span>
                      {item.run == null ? null : <OpenRun {...props} item={item} />}
                    </>
                  )}
                  <CardRefusal {...props} item={item} />
                </li>
              ),
            )}
          </ul>
        </div>
      )}
    </div>
  )
}

/** Whether the list shows the whole card, with its answers: what an agent waits for is answered where it is seen. */
export function answersInList(item: QueueItem): boolean {
  return (
    (item.kind === 'permission' && item.permission != null && item.answers.includes('permission')) ||
    (item.kind === 'network_host' && item.host != null && item.answers.includes('host')) ||
    item.kind === 'ask_human' ||
    item.kind === 'questions_keep'
  )
}

function OpenRun({ item, opening, actions }: QueueProps & { readonly item: QueueItem }) {
  return (
    <Button
      variant="outline"
      size="sm"
      disabled={opening != null}
      aria-busy={opening === item.id}
      onClick={() => void actions.openItem(item.id)}
    >
      {opening === item.id ? 'Opening the run…' : 'Open the run'}
    </Button>
  )
}

/** Why the last thing pressed on this card failed. */
function CardRefusal({ item, refusal, actions }: QueueProps & { readonly item: QueueItem }) {
  if (refusal?.item !== item.id) return null
  return (
    <Callout tone="error" role="alert" className="flex w-full items-center justify-between gap-3 p-3 text-sm">
      <span className="whitespace-pre-wrap">{refusal.message}</span>
      <Button variant="ghost" size="sm" onClick={actions.dismissRefusal}>
        Dismiss the message
      </Button>
    </Callout>
  )
}

/** Under a card's answers: that one is on its way, or why it was not taken; and, in the list, the way to its run. */
function CardFoot(props: QueueProps & { readonly item: QueueItem; readonly listed?: boolean }) {
  const { item, answering, listed = false } = props
  return (
    <>
      {answering === item.id ? (
        <p role="status" className="text-sm text-muted-foreground">
          Sending your answer…
        </p>
      ) : null}
      <CardRefusal {...props} />
      {listed && item.run != null ? (
        <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
          <OpenRun {...props} />
          <span>{item.task == null ? item.run : `${item.task} · ${item.run}`}</span>
        </div>
      ) : null}
    </>
  )
}

function Item(props: QueueProps & { readonly item: QueueItem; readonly listed?: boolean }) {
  const { item } = props
  const takes = (kind: QueueItem['answers'][number]) => item.answers.includes(kind)
  if (item.kind === 'permission' && item.permission != null && takes('permission')) {
    return <PermissionItem {...props} />
  }
  if (item.kind === 'review') return <ReviewItem {...props} />
  if (item.kind === 'ask_human') return <AskHumanItem {...props} />
  if (item.kind === 'questions_keep') return <QuestionsKeepItem {...props} />
  if (item.kind === 'network_host' && item.host != null && takes('host')) {
    const refusal = props.hostRefusal?.item === item.id ? props.hostRefusal.message : null
    return (
      <div className="flex flex-col gap-2">
        <HostCard
          item={item}
          sending={props.sending}
          actions={props.actions}
          refusal={refusal}
          onOpenHosts={props.onOpenHosts === undefined ? undefined : () => props.onOpenHosts!(item)}
        />
        <CardFoot {...props} />
      </div>
    )
  }
  return (
    <Card className={ASKS}>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle>{item.title}</CardTitle>
          <CacheBadge cache={item.cache} />
        </div>
        <CardDescription>{QUEUE_KIND_WORDS[item.kind]}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-2 text-sm">
        {item.kind === 'usage_limit' && item.reset_ms != null ? (
          <p className="font-medium">{formatResetTime(item.reset_ms)}</p>
        ) : item.kind === 'blocked_prompt' ? (
          <Callout tone="warning" role="note" className="p-2.5 text-sm">
            {item.detail ?? item.title}
          </Callout>
        ) : (
          <p className="text-muted-foreground">This page cannot answer this one yet.</p>
        )}
      </CardContent>
    </Card>
  )
}

function AskHumanItem(props: QueueProps & { readonly item: QueueItem; readonly listed?: boolean }) {
  const { item, sending, actions } = props
  const [reply, setReply] = useState('')
  const offerRuling = useOfferRuling()
  const takes = (kind: QueueItem['answers'][number]) => item.answers.includes(kind)
  const submitText = (event: FormEvent) => {
    event.preventDefault()
    if (reply.trim() === '' || actions.answerText === undefined) return
    void actions.answerText(item.id, reply.trim()).then((err) => {
      if (err !== null) return
      setReply('')
      offerRuling({ source: item.task ?? item.run ?? item.id, rule: `${item.title}: ${reply.trim()}` })
    })
  }
  return (
    <Card className={ASKS}>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle>{item.title}</CardTitle>
          <CacheBadge cache={item.cache} />
        </div>
        <CardDescription>
          {[QUEUE_KIND_WORDS[item.kind], item.task, item.phase].filter((part) => part != null && part !== '').join(' · ')}
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-sm">
        {item.show.length === 0 ? null : (
          <p className="font-mono text-xs text-muted-foreground">{`See: ${item.show.join(', ')}`}</p>
        )}
        <div className="flex flex-wrap gap-2">
          {takes('proceed') && actions.proceed !== undefined ? (
            <Button size="sm" disabled={sending} onClick={() => void actions.proceed!(item.id)}>
              Proceed
            </Button>
          ) : null}
          {takes('dismiss') ? (
            <Button size="sm" variant="outline" disabled={sending} onClick={() => void actions.dismiss(item.id)}>
              Dismiss
            </Button>
          ) : null}
          {takes('stop') && actions.stopItem !== undefined ? (
            <Button size="sm" variant="destructive" disabled={sending} onClick={() => void actions.stopItem!(item.id)}>
              Stop run
            </Button>
          ) : null}
        </div>
        {takes('text') && actions.answerText !== undefined ? (
          <form className="flex flex-col gap-2" onSubmit={submitText}>
            <Textarea
              aria-label="Reply in your own words"
              placeholder="Write instructions or context for the agent…"
              value={reply}
              onChange={(event) => setReply(event.target.value)}
            />
            <div className="flex justify-end">
              <Button type="submit" size="sm" variant="secondary" disabled={sending || reply.trim() === ''}>
                Send reply
              </Button>
            </div>
          </form>
        ) : null}
        <CardFoot {...props} />
      </CardContent>
    </Card>
  )
}

function QuestionsKeepItem(props: QueueProps & { readonly item: QueueItem; readonly listed?: boolean }) {
  const { item, sending, actions } = props
  const choices = item.tokens ?? []
  return (
    <Card className={ASKS}>
      <CardHeader>
        <CardTitle>{item.title}</CardTitle>
        <CardDescription>
          {[QUEUE_KIND_WORDS[item.kind], item.source].filter((part) => part != null && part !== '').join(' · ')}
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-sm">
        {item.detail == null || item.detail === '' ? null : (
          <p className="text-muted-foreground">{item.detail}</p>
        )}
        <div className="flex flex-wrap gap-2">
          {choices.map((choice) => (
            <Button
              key={choice}
              size="sm"
              variant="outline"
              disabled={sending || actions.answerText === undefined}
              onClick={() => void actions.answerText?.(item.id, choice)}
            >
              {choice}
            </Button>
          ))}
        </div>
        <CardFoot {...props} />
      </CardContent>
    </Card>
  )
}

function PermissionItem(props: QueueProps & { readonly item: QueueItem; readonly listed?: boolean }) {
  const { item, sending, actions } = props
  const request = item.permission!
  const input = request.input
  return (
    <Card className={ASKS}>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle>{REQUEST_WORDS[request.kind]}</CardTitle>
          <CacheBadge cache={item.cache} />
        </div>
        <CardDescription>{item.title}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-base">
        {request.tool == null ? null : <p>{`Tool: ${request.tool}`}</p>}
        <WhyItAsks type={request.reason_type} text={request.reason} />
        <div>
          <h3 className="font-medium">What it would use</h3>
          {input == null ? (
            <p className="text-muted-foreground">{INPUT_UNKNOWN_WORDS}</p>
          ) : (
            <pre className="mt-1 overflow-x-auto rounded-md bg-muted p-2 font-mono text-xs">
              {typeof input === 'string' ? input : JSON.stringify(input, null, 2)}
            </pre>
          )}
          {item.untrusted_input ? (
            <p className="mt-1 text-destructive">
              This input came from text Collide does not trust. Read it before you answer.
            </p>
          ) : null}
        </div>
        <div className="flex flex-wrap gap-2">
          <Button disabled={sending} onClick={() => void actions.allowOnce(item.id)}>
            Allow the request once
          </Button>
          <Button variant="outline" disabled={sending} onClick={() => void actions.deny(item.id)}>
            Deny the request
          </Button>
        </div>
        <CardFoot {...props} />
      </CardContent>
    </Card>
  )
}

/** Small tag marking the agent's suggested answer from `fields.suggest` (0.10, Task flow). */
function SuggestedTag({ detail }: { readonly detail?: string }) {
  return (
    <span className="rounded bg-primary/15 px-1.5 py-0.5 text-xs font-medium text-primary">
      {detail ? `Suggested: ${detail}` : 'Suggested'}
    </span>
  )
}

/** One row in `Follow-ups (n)` with Keep, Fold into…, Carry, Dismiss, or question options and Re-prompt. */
function FollowUpRow({
  each,
  sending,
  runId,
  handoffPath,
  onDiscuss,
  selectable,
  selected,
  onToggleSelect,
  canReprompt,
  reviewItemId,
  actions,
}: {
  readonly each: FollowUp
  readonly sending: boolean
  readonly runId: string | null
  readonly handoffPath: string | null
  readonly onDiscuss?: (line: string) => void
  readonly selectable: boolean
  readonly selected: boolean
  readonly onToggleSelect: () => void
  readonly canReprompt: boolean
  readonly reviewItemId: string
  readonly actions: QueueActions
}) {
  const suggested = parseSuggest(each.suggest)
  const isOpen = isOpenFollowUp(each)
  const isPrivate = each.where === 'private'
  const isTask = isTaskFollowUp(each)
  const isQuestion = each.kind === 'question'
  const [mode, setMode] = useState<'none' | 'fold' | 'dismiss'>('none')
  const [foldTarget, setFoldTarget] = useState(suggested?.kind === 'fold' ? suggested.into : '')
  const [dismissReason, setDismissReason] = useState('')
  const [answerDraft, setAnswerDraft] = useState('')
  const [lastAnswer, setLastAnswer] = useState<string | null>(null)
  const resolvedAnswer = each.decision ?? lastAnswer
  const suggestLabel =
    suggested === null
      ? null
      : suggested.kind === 'fold'
        ? `fold into ${suggested.into}`
        : suggested.kind

  const submitFold = (event: FormEvent) => {
    event.preventDefault()
    const target = foldTarget.trim()
    if (target === '' || actions.foldFollowUp === undefined) return
    void actions.foldFollowUp(each.key, target).then((ok) => {
      if (ok) setMode('none')
    })
  }
  const submitDismiss = (event: FormEvent) => {
    event.preventDefault()
    if (actions.dismissFollowUp === undefined) return
    const reason = dismissReason.trim()
    void actions.dismissFollowUp(each.key, reason === '' ? undefined : reason).then((ok) => {
      if (ok) {
        setMode('none')
        setDismissReason('')
      }
    })
  }
  const sendQuestionAnswer = (choice: string) => {
    const trimmed = choice.trim()
    if (trimmed === '' || actions.resolveFollowUpQuestion === undefined) return
    void actions.resolveFollowUpQuestion(each.key, trimmed).then((err) => {
      if (err === null) {
        setLastAnswer(trimmed)
        setAnswerDraft('')
      }
    })
  }

  return (
    <li className="flex flex-col gap-2 rounded-md border px-3 py-2">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <span className="flex items-start gap-2">
          {selectable ? (
            <input
              type="checkbox"
              className="mt-1 size-4 cursor-pointer accent-primary"
              aria-label={`Select follow-up ${each.id}`}
              checked={selected}
              disabled={sending}
              onChange={onToggleSelect}
            />
          ) : null}
          <span className="flex flex-col gap-1">
            <span className="flex flex-wrap items-center gap-2">
              <span className="font-medium">{each.title}</span>
              <span className="text-muted-foreground">{each.id}</span>
              {isOpen && suggestLabel !== null ? <SuggestedTag detail={suggestLabel} /> : null}
            </span>
            {each.brief === null ? null : <span>{each.brief}</span>}
            <span className="text-muted-foreground">{followUpWhere(each)}</span>
          </span>
        </span>
        <span className="flex flex-wrap items-center gap-2">
          {onDiscuss === undefined ? null : (
            <DiscussButton
              target={{ kind: 'follow_up', taskId: each.key, runId, handoffPath }}
              onDiscuss={onDiscuss}
              label={`Discuss follow-up ${each.id}`}
            />
          )}
          {isPrivate && isOpen ? (
            <>
              <Button
                variant={suggested?.kind === 'keep' ? 'default' : 'outline'}
                size="sm"
                disabled={sending}
                onClick={() => void actions.keepFollowUp(each.key)}
              >
                Keep in the plan
              </Button>
              {isTask && actions.foldFollowUp !== undefined ? (
                <Button
                  variant={suggested?.kind === 'fold' ? 'default' : 'outline'}
                  size="sm"
                  disabled={sending}
                  onClick={() => {
                    if (mode !== 'fold' && foldTarget === '' && suggested?.kind === 'fold') {
                      setFoldTarget(suggested.into)
                    }
                    setMode(mode === 'fold' ? 'none' : 'fold')
                  }}
                >
                  Fold into…
                </Button>
              ) : null}
              {isTask && actions.carryFollowUp !== undefined ? (
                <Button
                  variant={suggested?.kind === 'carry' ? 'default' : 'outline'}
                  size="sm"
                  disabled={sending}
                  onClick={() => void actions.carryFollowUp!(each.key)}
                >
                  Carry
                </Button>
              ) : null}
              {actions.dismissFollowUp !== undefined ? (
                <Button
                  variant={suggested?.kind === 'dismiss' ? 'default' : 'outline'}
                  size="sm"
                  disabled={sending}
                  onClick={() => setMode(mode === 'dismiss' ? 'none' : 'dismiss')}
                >
                  Dismiss
                </Button>
              ) : null}
            </>
          ) : null}
        </span>
      </div>
      {mode === 'fold' && isPrivate && isOpen ? (
        <form onSubmit={submitFold} className="flex flex-wrap items-center gap-2 rounded-md border bg-muted/20 p-2 text-sm">
          <input
            type="text"
            aria-label={`Fold ${each.id} into task`}
            placeholder="Target task id (e.g. ts-0002-bb)"
            className="h-8 min-w-48 flex-1 rounded-md border bg-background px-2 font-mono text-xs"
            value={foldTarget}
            onChange={(event) => setFoldTarget(event.target.value)}
          />
          <Button type="submit" size="sm" disabled={sending || foldTarget.trim() === ''}>
            Fold
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={() => setMode('none')}>
            Cancel
          </Button>
        </form>
      ) : null}
      {mode === 'dismiss' && isPrivate && isOpen ? (
        <form onSubmit={submitDismiss} className="flex flex-wrap items-center gap-2 rounded-md border bg-muted/20 p-2 text-sm">
          <input
            type="text"
            aria-label={`Reason for dismissing ${each.id}`}
            placeholder="Reason (optional)"
            className="h-8 min-w-48 flex-1 rounded-md border bg-background px-2 text-xs"
            value={dismissReason}
            onChange={(event) => setDismissReason(event.target.value)}
          />
          <Button type="submit" size="sm" variant="outline" disabled={sending}>
            Confirm dismiss
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={() => setMode('none')}>
            Cancel
          </Button>
        </form>
      ) : null}
      {isQuestion && isOpen && each.where !== 'branch' && actions.resolveFollowUpQuestion !== undefined ? (
        <div className="flex flex-col gap-2 rounded-md border bg-muted/20 p-2 text-sm">
          {each.options !== undefined && each.options.length > 0 ? (
            <div className="flex flex-wrap gap-2">
              {each.recommended != null ? (
                <Button
                  type="button"
                  size="sm"
                  disabled={sending}
                  onClick={() => sendQuestionAnswer(each.recommended!)}
                >
                  Take recommendation
                </Button>
              ) : null}
              {each.options.map((opt) => (
                <Button
                  key={opt}
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={sending}
                  onClick={() => sendQuestionAnswer(opt)}
                >
                  {opt === each.recommended ? `${opt} (Recommended)` : opt}
                </Button>
              ))}
            </div>
          ) : null}
          <form
            className="flex flex-wrap items-center gap-2"
            onSubmit={(event) => {
              event.preventDefault()
              sendQuestionAnswer(answerDraft)
            }}
          >
            <input
              type="text"
              aria-label={`Answer question ${each.id}`}
              placeholder="Write your own answer…"
              className="h-8 min-w-48 flex-1 rounded-md border bg-background px-2 text-xs"
              value={answerDraft}
              onChange={(event) => setAnswerDraft(event.target.value)}
            />
            <Button type="submit" size="sm" variant="secondary" disabled={sending || answerDraft.trim() === ''}>
              Send answer
            </Button>
          </form>
        </div>
      ) : null}
      {isQuestion && resolvedAnswer != null && resolvedAnswer !== '' && canReprompt ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/20 p-2 text-sm">
          <span className="text-muted-foreground">{`Answer ready to send: ${resolvedAnswer}`}</span>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={sending}
            onClick={() => void actions.reprompt(reviewItemId, formatQuestionReprompt(each, resolvedAnswer))}
          >
            Re-prompt with the answer
          </Button>
        </div>
      ) : null}
    </li>
  )
}

/** What the run left for the person: fold lines added after start, and each follow-up with its Task flow answers. */
function FollowUps({
  followUps,
  foldedAfterStart = [],
  problem,
  unlisted,
  sending,
  runId,
  handoffPath,
  onDiscuss,
  canReprompt,
  reviewItemId,
  actions,
}: {
  readonly followUps: readonly FollowUp[]
  readonly foldedAfterStart?: readonly FoldedLine[]
  readonly problem: string | null
  /** Said when the diff left files out: plan items among them are not shown. */
  readonly unlisted: string | null
  readonly sending: boolean
  readonly runId: string | null
  readonly handoffPath: string | null
  readonly onDiscuss?: (line: string) => void
  readonly canReprompt: boolean
  readonly reviewItemId: string
  readonly actions: QueueActions
}) {
  const openPrivate = useMemo(
    () => followUps.filter((each) => each.where === 'private' && isOpenFollowUp(each)),
    [followUps],
  )
  const [selectedKeys, setSelectedKeys] = useState<readonly string[]>([])
  const [batchMode, setBatchMode] = useState<'none' | 'fold' | 'dismiss'>('none')
  const [batchFoldTarget, setBatchFoldTarget] = useState('')
  const [batchDismissReason, setBatchDismissReason] = useState('')
  const { activeSelected, selectedTaskKeys } = useMemo(
    () => batchSelection(openPrivate, selectedKeys),
    [openPrivate, selectedKeys],
  )
  const hasSelectedTasks = selectedTaskKeys.length > 0
  const hasNonTaskSelected = selectedTaskKeys.length < activeSelected.length
  const multi = openPrivate.length > 1 && actions.answerFollowUps !== undefined

  if (followUps.length === 0 && foldedAfterStart.length === 0 && problem === null && unlisted === null) return null

  const toggleKey = (key: string) => {
    setSelectedKeys((prev) => (prev.includes(key) ? prev.filter((k) => k !== key) : [...prev, key]))
  }
  const allSelected = openPrivate.length > 0 && activeSelected.length === openPrivate.length
  const applyBatch = (keys: readonly string[], answer: FollowUpAnswer) => {
    if (keys.length === 0 || actions.answerFollowUps === undefined) return
    void actions.answerFollowUps(keys, answer).then((ok) => {
      if (!ok) return
      setSelectedKeys((prev) => prev.filter((k) => !keys.includes(k)))
      setBatchMode('none')
      setBatchFoldTarget('')
      setBatchDismissReason('')
    })
  }

  return (
    <div className="flex flex-col gap-2">
      {foldedAfterStart.length === 0 ? null : (
        <Callout tone="warning" role="note" aria-label="Added after start" className="flex flex-col gap-1 p-3 text-sm">
          <h3 className="font-medium">Added after start</h3>
          <ul className="flex flex-col gap-1">
            {foldedAfterStart.map((folded) => (
              <li key={folded.line} className="font-mono text-xs">
                {folded.line}
              </li>
            ))}
          </ul>
        </Callout>
      )}
      {followUps.length === 0 ? null : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="font-medium">{`Follow-ups (${digitsOf(followUps.length)})`}</h3>
            {multi ? (
              <label className="flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground">
                <input
                  type="checkbox"
                  className="size-3.5 cursor-pointer accent-primary"
                  checked={allSelected}
                  onChange={() => setSelectedKeys(allSelected ? [] : openPrivate.map((each) => each.key))}
                />
                Select all
              </label>
            ) : null}
          </div>
          {multi && activeSelected.length > 0 ? (
            <div
              role="group"
              aria-label="Answer selected follow-ups"
              className="flex flex-col gap-2 rounded-md border bg-muted/30 p-2 text-sm"
            >
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-xs font-medium">{`${activeSelected.length} selected`}</span>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={sending}
                  onClick={() => applyBatch(activeSelected, { kind: 'keep' })}
                >
                  Keep selected
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={sending || !hasSelectedTasks}
                  onClick={() => applyBatch(selectedTaskKeys, { kind: 'carry' })}
                >
                  Carry selected
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={sending || !hasSelectedTasks}
                  onClick={() => setBatchMode(batchMode === 'fold' ? 'none' : 'fold')}
                >
                  Fold selected…
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={sending}
                  onClick={() => setBatchMode(batchMode === 'dismiss' ? 'none' : 'dismiss')}
                >
                  Dismiss selected
                </Button>
              </div>
              {hasNonTaskSelected ? (
                <p className="text-xs text-muted-foreground">
                  {hasSelectedTasks
                    ? `Carry and Fold apply only to tasks (${selectedTaskKeys.length} of ${activeSelected.length} selected).`
                    : 'Carry and Fold apply only to tasks.'}
                </p>
              ) : null}
              {batchMode === 'fold' && hasSelectedTasks ? (
                <form
                  className="flex flex-wrap items-center gap-2"
                  onSubmit={(event) => {
                    event.preventDefault()
                    if (hasSelectedTasks && batchFoldTarget.trim() !== '') {
                      applyBatch(selectedTaskKeys, { kind: 'fold', into: batchFoldTarget.trim() })
                    }
                  }}
                >
                  <input
                    type="text"
                    aria-label="Fold selected into task"
                    placeholder="Target task id (e.g. ts-0002-bb)"
                    className="h-8 min-w-48 flex-1 rounded-md border bg-background px-2 font-mono text-xs"
                    value={batchFoldTarget}
                    onChange={(event) => setBatchFoldTarget(event.target.value)}
                  />
                  <Button type="submit" size="sm" disabled={sending || !hasSelectedTasks || batchFoldTarget.trim() === ''}>
                    Fold
                  </Button>
                  <Button type="button" variant="ghost" size="sm" onClick={() => setBatchMode('none')}>
                    Cancel
                  </Button>
                </form>
              ) : null}
              {batchMode === 'dismiss' ? (
                <form
                  className="flex flex-wrap items-center gap-2"
                  onSubmit={(event) => {
                    event.preventDefault()
                    const reason = batchDismissReason.trim()
                    applyBatch(activeSelected, reason === '' ? { kind: 'dismiss' } : { kind: 'dismiss', reason })
                  }}
                >
                  <input
                    type="text"
                    aria-label="Reason for dismissing selected"
                    placeholder="Reason (optional)"
                    className="h-8 min-w-48 flex-1 rounded-md border bg-background px-2 text-xs"
                    value={batchDismissReason}
                    onChange={(event) => setBatchDismissReason(event.target.value)}
                  />
                  <Button type="submit" size="sm" variant="outline" disabled={sending}>
                    Confirm dismiss
                  </Button>
                  <Button type="button" variant="ghost" size="sm" onClick={() => setBatchMode('none')}>
                    Cancel
                  </Button>
                </form>
              ) : null}
            </div>
          ) : null}
          <ul aria-label="Follow-ups" className="flex flex-col gap-1">
            {followUps.map((each) => (
              <FollowUpRow
                key={each.key}
                each={each}
                sending={sending}
                runId={runId}
                handoffPath={handoffPath}
                onDiscuss={onDiscuss}
                selectable={multi && each.where === 'private' && isOpenFollowUp(each)}
                selected={activeSelected.includes(each.key)}
                onToggleSelect={() => toggleKey(each.key)}
                canReprompt={canReprompt}
                reviewItemId={reviewItemId}
                actions={actions}
              />
            ))}
          </ul>
        </>
      )}
      {problem === null ? null : (
        <ListState kind="error" title="Collide could not read the follow-ups." reason={problem} />
      )}
      {unlisted === null ? null : <p className="text-muted-foreground">{unlisted}</p>}
    </div>
  )
}

function ReviewItem(props: QueueProps & { readonly item: QueueItem }) {
  const { item, diff, diffProblem, picked, patch, sending, confirmingDiscard, budget, record, actions } = props
  const { followUps, followUpsProblem, askingAccept } = props
  const privateCount = unkept(followUps)
  const discardNote = discardFollowUpWords(followUps)
  const [words, setWords] = useState('')
  const [coldMode, setColdMode] = useState<ColdResumeMode>('fresh_handoff')
  const [comments, setComments] = useState<readonly DiffComment[]>(() => readDraftComments(item.id))
  const [composing, setComposing] = useState<{ line: DiffLine; index: number } | null>(null)
  const [draftText, setDraftText] = useState('')
  const [editingId, setEditingId] = useState<string | null>(null)
  const [editingText, setEditingText] = useState('')
  const isCold = item.cache != null && item.cache.warm_secs_left === 0
  // Parsed once for a patch, not on each key typed in the box below.
  const patchRows = useMemo(() => (patch === null ? [] : patchLines(patch.text)), [patch])
  const commentedIndices = useMemo(
    () =>
      new Set(
        picked === null ? [] : comments.filter((c) => c.path === picked).map((c) => c.lineIndex),
      ),
    [comments, picked],
  )
  const updateComments = (next: readonly DiffComment[]) => {
    setComments(next)
    writeDraftComments(item.id, next)
  }
  const takes = (kind: QueueItem['answers'][number]) => item.answers.includes(kind)
  const cost = costWords(record)
  const report = record?.report ?? null
  const changedPaths = useMemo(() => new Set(diff?.files.map((f) => f.path) ?? []), [diff])
  const lookHere = useMemo(() => parseLookHereFirst(report, changedPaths), [report, changedPaths])
  // Collide records no gate checks on a review before gates run in the daemon (ts-0570-rs).
  const checks = sortReviewChecks([])
  const acceptAnyway = hasProblemCheck(checks)
  const findings = record?.ref_findings ?? []
  const flagged = findings.length > 0
  const budgetProblem = 'problem' in budget ? budget.problem : null
  const budgetWarning = largeBudgetWarning(budget)
  const changed = diff === null ? 0 : diff.files.length + diff.more
  const copy =
    diff === null
      ? 'Collide could not count the changed files.'
      : `They hold ${countOf(changed, 'changed file')}.`
  const compiledWords = formatStructuredReprompt(comments, words)
  const sendBack = (event: FormEvent) => {
    event.preventDefault()
    if (compiledWords === '') return
    void actions.reprompt(item.id, formatColdReprompt(compiledWords, coldMode, isCold)).then(() => {
      setWords('')
      clearDraftComments(item.id)
      setComments([])
      setComposing(null)
    })
  }
  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle>{item.title}</CardTitle>
          <CacheBadge cache={item.cache} />
        </div>
        <CardDescription>
          Look at what changed, then accept it, send it back with new words, or discard it.
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4 text-base">
        <section aria-label="What it did" className="flex flex-col gap-1.5 rounded-md border bg-muted/30 p-3 text-sm">
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <h3 className="font-semibold">What it did</h3>
            <span className="text-xs text-muted-foreground">Agent&apos;s own words</span>
          </div>
          {report === null || report.trim() === '' ? (
            <p className="text-muted-foreground">The agent left no summary report.</p>
          ) : (
            <p className="whitespace-pre-wrap">{report}</p>
          )}
        </section>
        {lookHere.length === 0 ? null : (
          <section
            aria-label="Look here first"
            className="flex flex-col gap-1.5 rounded-md border border-ask-edge bg-ask-tint p-3 text-sm"
          >
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <h3 className="font-semibold">Look here first</h3>
              <span className="text-xs text-muted-foreground">Agent&apos;s own words</span>
            </div>
            <ul className="flex flex-col gap-1">
              {lookHere.map((place) => (
                <li key={`${place.path}:${place.line ?? ''}`}>
                  <button
                    type="button"
                    onClick={() => void actions.pickFile(place.path)}
                    className="cursor-pointer text-left text-xs hover:underline focus-visible:outline-2 focus-visible:outline-ring"
                  >
                    <span className="font-mono font-semibold">
                      {place.line === null ? place.path : `${place.path}:${place.line}`}
                    </span>
                    {place.reason === '' ? null : ` — ${place.reason}`}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        )}
        <section aria-label="Checks" className="flex flex-col gap-1.5 text-sm">
          <h3 className="font-semibold">Checks</h3>
          {checks.length === 0 ? (
            <p className="text-xs text-muted-foreground">No check was run by Collide yet.</p>
          ) : (
            <ul className="flex flex-col gap-1">
              {checks.map((check) => (
                <li key={check.name} className="flex items-center gap-2 text-xs">
                  <span className="font-medium">{check.status === 'passed' ? 'Passed' : check.status === 'failed' ? 'Failed' : 'Did not run'}</span>
                  <span>{check.name}</span>
                </li>
              ))}
            </ul>
          )}
        </section>
        {cost === null ? null : <p>{`Cost ${cost}`}</p>}
        {diff === null ? (
          <p className="text-muted-foreground">
            {`Collide could not read what changed${diffProblem === null ? '.' : `: ${diffProblem}`}`}
          </p>
        ) : (
          <div className="flex flex-col gap-2">
            <h3 className="font-medium">What changed</h3>
            {diff.files.length === 0 ? (
              <ListState kind="empty" title="No files changed." hint="The run ended without changing a file." />
            ) : null}
            {/* Its own scroll, so a run that changed hundreds of files leaves the patch and the answers within reach. */}
            <ul
              aria-label="Changed files"
              className="max-h-[40vh] divide-y overflow-y-auto rounded-md border empty:hidden"
            >
              {diff.files.map((file) => (
                <li key={file.path}>
                  <button
                    type="button"
                    aria-pressed={picked === file.path}
                    onClick={() => void actions.pickFile(picked === file.path ? null : file.path)}
                    className={cn(
                      'flex w-full cursor-pointer items-baseline justify-between gap-3 px-2.5 py-1 text-left text-xs',
                      'hover:bg-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring',
                      picked === file.path && 'bg-primary/10',
                    )}
                  >
                    <span className="min-w-0 font-medium break-all">{file.path}</span>
                    <span className="shrink-0 text-muted-foreground tabular-nums">
                      {`${fileStatusWords(file.status)}, ${countWords(file)}`}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
            {diff.more > 0 ? (
              <p className="text-muted-foreground">{`${countOf(diff.more, 'more file')} not listed.`}</p>
            ) : null}
            {diff.collapsed.map((folder) => (
              <p key={folder.path} className="text-muted-foreground">
                {`${folder.path} holds ${countOf(folder.files, 'file')}, which are not listed.`}
              </p>
            ))}
            {/* Under the changed files and above a picked file's patch, so a long patch never pushes it down. */}
            {flagged ? <RefFindings findings={findings} /> : null}
            {patch === null ? null : (
              <div className="flex flex-col gap-2">
                <div className="overflow-hidden rounded-md border">
                  <DiffLines
                    lines={patchRows}
                    first={-1}
                    view="changes"
                    commentedIndices={commentedIndices}
                    onCommentLine={
                      takes('reprompt') && picked !== null
                        ? (line, index) => {
                            setComposing({ line, index })
                            setDraftText('')
                          }
                        : undefined
                    }
                  />
                </div>
                {composing !== null && picked !== null ? (
                  <div
                    role="group"
                    aria-label="Add inline diff comment"
                    className="flex flex-col gap-2 rounded-md border bg-muted/30 p-3 text-xs"
                  >
                    <div className="flex items-center justify-between gap-2 text-muted-foreground">
                      <span className="font-mono">
                        {`${picked}:${composing.line.n ?? composing.index + 1}`}
                      </span>
                      <span className="truncate font-mono">{composing.line.text.trim()}</span>
                    </div>
                    <Textarea
                      aria-label="Inline comment"
                      placeholder="Leave a specific comment for this line…"
                      value={draftText}
                      onChange={(e) => setDraftText(e.target.value)}
                    />
                    <div className="flex justify-end gap-2">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => {
                          setComposing(null)
                          setDraftText('')
                        }}
                      >
                        Cancel
                      </Button>
                      <Button
                        type="button"
                        size="sm"
                        disabled={draftText.trim() === ''}
                        onClick={() => {
                          updateComments(
                            addDiffComment(comments, {
                              path: picked,
                              line: composing.line.n,
                              lineIndex: composing.index,
                              lineKind: composing.line.kind,
                              snippet: composing.line.text,
                              body: draftText,
                            }),
                          )
                          setComposing(null)
                          setDraftText('')
                        }}
                      >
                        Add comment
                      </Button>
                    </div>
                  </div>
                ) : null}
                {patch.truncated ? <p className="text-muted-foreground">This patch was cut short.</p> : null}
              </div>
            )}
          </div>
        )}
        {flagged && diff === null ? <RefFindings findings={findings} /> : null}
        <FollowUps
          followUps={followUps}
          foldedAfterStart={props.foldedAfterStart}
          problem={followUpsProblem}
          unlisted={diff === null ? null : unlistedPlanItemsWords(diff.more)}
          sending={sending}
          runId={item.run ?? null}
          handoffPath={record?.run === item.run ? (record?.handoff_note_path ?? null) : null}
          onDiscuss={props.onDiscuss}
          canReprompt={takes('reprompt')}
          reviewItemId={item.id}
          actions={actions}
        />
        <div className="sticky bottom-0 z-10 flex flex-wrap gap-2 border-t bg-card py-2.5">
          {takes('accept') ? (
            <div className="flex flex-col gap-1">
              <Button disabled={sending} onClick={() => void actions.accept(item.id)}>
                {acceptAnyway ? 'Accept it anyway' : 'Accept the run'}
              </Button>
              {flagged ? <small className="text-muted-foreground">{FLAG_STAYS_WORDS}</small> : null}
            </div>
          ) : null}
          {takes('discard') && !confirmingDiscard ? (
            <Button variant="outline" disabled={sending} onClick={() => void actions.discard(item.id)}>
              Discard the run
            </Button>
          ) : null}
        </div>
        {takes('accept') && askingAccept && privateCount > 0 ? (
          <div
            role="group"
            aria-label="Follow-ups not in your plan"
            className="flex flex-col gap-2 rounded-md border p-3"
          >
            <p>
              <strong>{acceptQuestionWords(privateCount)}</strong>
            </p>
            <div className="flex flex-wrap gap-2">
              <Button disabled={sending} onClick={() => void actions.keepAndAccept(item.id)}>
                Keep the follow-ups and accept the run
              </Button>
              <Button variant="outline" disabled={sending} onClick={() => void actions.acceptLeavingPrivate(item.id)}>
                Accept the run, leave the follow-ups private
              </Button>
              <Button variant="outline" onClick={() => actions.cancelAccept()}>
                Cancel
              </Button>
            </div>
          </div>
        ) : null}
        {takes('discard') && confirmingDiscard ? (
          <Callout tone="error" role="group" aria-label="Confirm discard" className="flex flex-col gap-2 p-3">
            <p>
              <strong>Delete this work?</strong>
            </p>
            <p className="text-muted-foreground">{`Run ${item.run ?? 'unknown'}`}</p>
            <p>
              {`This deletes the agent's copy of the project and its branch. ${copy} ` +
                'Your own checkout is not touched. This cannot be undone.'}
            </p>
            {discardNote === null ? null : <p>{discardNote}</p>}
            <div className="flex flex-wrap gap-2">
              <Button
                variant="destructive"
                disabled={sending}
                onClick={() => {
                  clearDraftComments(item.id)
                  setComments([])
                  void actions.discard(item.id)
                }}
              >
                Yes, delete this work
              </Button>
              <Button variant="outline" onClick={() => actions.keep()}>
                Keep the work
              </Button>
            </div>
          </Callout>
        ) : null}
        {takes('reprompt') ? (
          <form onSubmit={sendBack} className="flex flex-col gap-2">
            {isCold ? <ColdResumeToggle mode={coldMode} onChange={setColdMode} /> : null}
            {comments.length > 0 ? (
              <div aria-label="Pending inline comments" className="flex flex-col gap-1.5 rounded-md border p-2.5 text-xs">
                <div className="flex items-center justify-between">
                  <span className="font-medium">
                    {`Inline comments (${comments.length}) — compiled into Send back`}
                  </span>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={() => updateComments([])}
                  >
                    Clear all
                  </Button>
                </div>
                <ul className="flex flex-col gap-1.5">
                  {comments.map((comment) => (
                    <li key={comment.id} className="flex flex-col gap-1 rounded border bg-muted/20 p-2">
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-mono text-muted-foreground">
                          {`${comment.path}:${comment.line ?? comment.lineIndex + 1}`}
                        </span>
                        <div className="flex gap-1">
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              setEditingId(comment.id)
                              setEditingText(comment.body)
                            }}
                          >
                            Edit
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => updateComments(deleteDiffComment(comments, comment.id))}
                          >
                            Remove
                          </Button>
                        </div>
                      </div>
                      {editingId === comment.id ? (
                        <div className="flex flex-col gap-1.5">
                          <Textarea
                            aria-label="Edit inline comment"
                            value={editingText}
                            onChange={(e) => setEditingText(e.target.value)}
                          />
                          <div className="flex justify-end gap-1.5">
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              onClick={() => setEditingId(null)}
                            >
                              Cancel
                            </Button>
                            <Button
                              type="button"
                              size="sm"
                              onClick={() => {
                                updateComments(editDiffComment(comments, comment.id, editingText))
                                setEditingId(null)
                              }}
                            >
                              Save
                            </Button>
                          </div>
                        </div>
                      ) : (
                        <p className="text-foreground">{comment.body}</p>
                      )}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
            <Textarea
              aria-label="What should change?"
              placeholder={
                comments.length > 0
                  ? 'Optional overall note to include with your inline comments.'
                  : 'Say what to change. The agent carries on from where it stopped.'
              }
              value={words}
              onChange={(e) => setWords(e.target.value)}
            />
            <div className="flex flex-wrap items-center gap-3">
              <Button
                type="submit"
                variant="outline"
                disabled={sending || compiledWords === '' || budgetProblem !== null}
              >
                {comments.length > 0 ? `Send back (${comments.length} comments)` : 'Send back'}
              </Button>
              {'usd' in budget ? (
                <p className="text-muted-foreground">{`The send-back stops at ${dollarsWords(budget.usd)}.`}</p>
              ) : (
                <p className="text-destructive">{budgetProblem}</p>
              )}
              {budgetWarning === null ? null : <p className="text-muted-foreground">{budgetWarning}</p>}
            </div>
          </form>
        ) : null}
      </CardContent>
    </Card>
  )
}
