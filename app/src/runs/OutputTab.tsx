// What the run's agents wrote, phase after phase, and the box to write to the one that works (ts-0555-ot). The box also
// answers a question the run waits on, so there is one place to type.
import { useEffect, useRef, useState } from 'react'
import { Callout } from '@/components/callout'
import { MessageBox } from '../chat/MessageBox.tsx'
import type { Loop } from '../loop/loop.ts'
import type { QueueItem, RunSummary } from '../loop/types.ts'
import type { OwnerClient } from '../owner/index.ts'
import { PhaseOutput } from './OutputPane.tsx'
import { useOfferRuling } from './ruling-offer.tsx'
import { runIsOver } from './runFilter.ts'

const QUESTIONS: readonly QueueItem['kind'][] = ['ask_human', 'human_phase', 'question']

export interface OutputTabProps {
  readonly owner: OwnerClient
  readonly run: RunSummary
  readonly items: readonly QueueItem[]
  readonly actions: Pick<Loop, 'messageAgent' | 'answerText'>
}

export function OutputTab({ owner, run, items, actions }: OutputTabProps) {
  const foot = useRef<HTMLDivElement>(null)
  const [draft, setDraft] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  /** Sent, and not yet taken up by the agent. */
  const [sent, setSent] = useState<readonly { id: number; text: string }[]>([])
  const offerRuling = useOfferRuling()
  const phases = [...new Set(run.phases.map((phase) => phase.name))]
  const mine = items.filter((item) => item.run === run.id)
  const question = mine.find((item) => QUESTIONS.includes(item.kind))
  const over = runIsOver(run)
  const now = over
    ? null
    : (run.phases.findLast((phase) => phase.started_ms != null && phase.ended_ms == null)?.name ?? null)

  useEffect(() => {
    let gone = false
    let stop: (() => void) | null = null
    void owner
      .subscribe((event) => {
        if (event.method !== 'run.output' || event.params.run !== run.id) return
        const read = event.params.entry.event
        if (read.type !== 'user_message') return
        setSent((held) => {
          const at = held.findIndex((each) => each.text === read.text)
          return at < 0 ? held : held.filter((_, index) => index !== at)
        })
      })
      .then((unsubscribe) => (gone ? unsubscribe() : (stop = unsubscribe)))
    return () => {
      gone = true
      stop?.()
    }
  }, [owner, run.id])

  const send = async (text: string) => {
    setProblem(null)
    setDraft('')
    const id = performance.now()
    if (question === undefined) setSent((held) => [...held, { id, text }])
    const refused =
      question !== undefined
        ? await actions.answerText(question.id, text)
        : await actions.messageAgent(run.id, now!, text)
    if (refused === null) {
      if (question !== undefined) {
        offerRuling({ source: question.task ?? question.run ?? question.id, rule: `${question.title}: ${text}` })
      }
      return
    }
    // The words are the person's: they come back to the box, before any they typed since.
    setSent((held) => held.filter((each) => each.id !== id))
    setDraft((typed) => (typed === '' ? text : `${text}\n${typed}`))
    setProblem(refused)
  }

  return (
    <section aria-label="Output" className="flex flex-col gap-3">
      {phases.length === 0 ? <p className="text-sm text-muted-foreground">No agent has started yet.</p> : null}
      {phases.map((phase, index) => (
        <details key={phase} open={index === phases.length - 1 || undefined} className="group">
          <summary className="border-b pb-1 text-sm text-muted-foreground">Phase {phase}</summary>
          <div className="pt-2">
            <PhaseOutput
              owner={owner}
              run={run.id}
              phase={phase}
              // The newest line and the box, unless something waits above that must be seen first.
              onShown={() => {
                if (phase === now && mine.length === 0) foot.current?.scrollIntoView({ block: 'end' })
              }}
            />
          </div>
        </details>
      ))}
      {sent.length === 0 ? null : (
        <ul aria-label="Messages the agent has not read yet" className="flex flex-col gap-1 text-sm">
          {sent.map(({ id, text }) => (
            <li key={id} className="whitespace-pre-wrap wrap-anywhere">
              <span className="text-muted-foreground">You, sent </span>
              {text}
            </li>
          ))}
        </ul>
      )}
      {problem === null ? null : (
        <Callout tone="error" role="alert" className="p-3 text-sm">
          Your message was not sent: {problem}
        </Callout>
      )}
      {over ? null : question !== undefined || now !== null ? (
        <MessageBox
          label={question !== undefined ? 'Answer the question' : 'Message the agent'}
          hint={question !== undefined ? 'Answer in your own words' : 'Write to the agent while it works'}
          draft={draft}
          onDraft={setDraft}
          onSend={(text) => void send(text)}
        />
      ) : mine.some((item) => item.kind === 'review') ? (
        <p className="text-sm text-muted-foreground">
          The agent has finished. To ask for changes, use “Send back” in the review above.
        </p>
      ) : null}
      <div ref={foot} />
    </section>
  )
}
