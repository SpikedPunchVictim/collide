// One agent's card on the Agents page (ts-0210-mz; notes 55 and 56 of the board mock): its kind, what it can do, its
// budget and timeout with where each came from, its last use and spend, the version chips of Claude, its last test, and
// the buttons. The fields a person edits are in "Details", each written as it is set. Everything the daemon or a file
// holds is drawn as text.
import { Callout } from '@/components/callout'
import { type KeyboardEvent, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { Chips } from '../loop/Chips.tsx'
import { versionChips } from '../loop/words.ts'
import type { AgentVersions } from '../loop/types.ts'
import { type AgentCardModel, type Editor, RED_FLAG_WORDS, textOf, valueOf, editorsOf } from './agents-model.ts'

export interface AgentCardProps {
  readonly card: AgentCardModel
  readonly versions: AgentVersions | null
  readonly now: number
  /** The agent being tested now, or null. */
  readonly testing: string | null
  /** Why the last test of this agent could not run. */
  readonly testError: string | null
  /** The last refusal of each key, in the daemon's words. */
  readonly refused: Readonly<Record<string, string>>
  readonly onTest: (id: string) => void
  readonly onSetField: (id: string, field: string, value: unknown) => Promise<boolean>
  readonly onAcknowledge: (id: string) => void
  readonly onRemove: (id: string) => void
}

const TONE = { neutral: 'secondary', good: 'default', bad: 'destructive' } as const

function EditorRow(props: {
  readonly id: string
  readonly editor: Editor
  readonly raw: unknown
  readonly refusal: string | null
  readonly onSetField: AgentCardProps['onSetField']
}) {
  const { id, editor, raw, refusal, onSetField } = props
  const shown = textOf(editor.input, raw)
  const [typed, setTyped] = useState(shown)
  const [problem, setProblem] = useState<string | null>(null)
  const name = `${id} ${editor.label}`
  // The box follows the value the daemon holds, unless the person is part-way through a change.
  const [held, setHeld] = useState(shown)
  if (held !== shown) {
    setHeld(shown)
    setTyped(shown)
  }
  const commit = async () => {
    if (typed === shown) return
    const value = valueOf(editor.input, typed)
    if ('error' in value) {
      setProblem(value.error)
      return
    }
    setProblem(null)
    await onSetField(id, editor.field, value.ok)
  }
  const onKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter') void commit()
  }
  const multi = editor.input === 'lines' || editor.input === 'env'
  return (
    <div className="flex flex-col gap-1">
      <label className="text-muted-foreground">
        {editor.label}
        {multi ? (
          <Textarea
            aria-label={name}
            rows={2}
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            onBlur={() => void commit()}
          />
        ) : (
          <Input
            aria-label={name}
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            onBlur={() => void commit()}
            onKeyDown={onKey}
          />
        )}
      </label>
      {problem === null && refusal === null ? null : (
        <p role="alert" className="whitespace-pre-wrap text-destructive">
          {problem ?? refusal}
        </p>
      )}
    </div>
  )
}

export function AgentCard(props: AgentCardProps) {
  const { card, versions, now, testing, testError, refused, onTest, onSetField, onAcknowledge, onRemove } = props
  const chips = card.kind === 'claude-code' ? versionChips(versions, now) : null
  const busy = testing !== null
  const editors = editorsOf(card.kind)
  const fieldOf = (field: string) => card.fields.find((each) => each.field === field)
  return (
    <Card className="flex flex-col gap-3 p-4" aria-label={card.id}>
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="text-base font-semibold">{card.id}</h3>
        <span className="text-muted-foreground">{card.kindWord}</span>
        <Badge variant={TONE[card.status.tone]}>{card.status.chip}</Badge>
        {card.usedByAsk ? <Badge variant="outline">The Ask box uses it</Badge> : null}
      </div>
      <p>{card.access}</p>
      {card.asksWarning === null ? null : (
        <Callout tone="warning" role="note" className="px-3 py-2">
          <b>{card.asksWarning.lead}</b> {card.asksWarning.rest}
          {card.asksWarning.unknown === null ? null : (
            <span className="text-muted-foreground"> {card.asksWarning.unknown}</span>
          )}
        </Callout>
      )}
      {chips === null ? null : <Chips inUse={chips.inUse} published={chips.published} />}
      <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
        <dt className="text-muted-foreground">Budget</dt>
        <dd>
          {card.budget.words}
          {card.budget.source === null ? null : <span className="text-muted-foreground"> · {card.budget.source}</span>}
        </dd>
        <dt className="text-muted-foreground">Timeout</dt>
        <dd>
          {card.timeout.words}
          {card.timeout.source === null ? null : (
            <span className="text-muted-foreground"> · {card.timeout.source}</span>
          )}
        </dd>
        {card.usage === null ? null : (
          <>
            <dt className="text-muted-foreground">Use</dt>
            <dd>{card.usage}</dd>
          </>
        )}
      </dl>
      {card.listening === null ? null : <p>{card.listening}</p>}
      {card.budgetNotice === null ? null : <p className="text-muted-foreground">{card.budgetNotice}</p>}
      {card.test === null ? null : (
        <div className="flex flex-col gap-1">
          {card.test.when === null ? null : <p className="font-medium">{card.test.when}</p>}
          <ul className="list-disc pl-5">
            {card.test.rows.map((row) => (
              <li key={row}>{row}</li>
            ))}
          </ul>
          {card.test.notes.map((note) => (
            <p key={note} className="text-destructive">
              {note}
            </p>
          ))}
        </div>
      )}
      {card.acknowledgeOffered ? (
        <Callout tone="error" role="alert" className="flex flex-col gap-2 p-3">
          <p>{RED_FLAG_WORDS}</p>
          <div>
            <Button
              type="button"
              variant="outline"
              aria-label={`Acknowledge ${card.id}`}
              onClick={() => onAcknowledge(card.id)}
            >
              Acknowledge the warning…
            </Button>
          </div>
        </Callout>
      ) : null}
      {testError === null ? null : (
        <p role="alert" className="whitespace-pre-wrap text-destructive">
          {testError}
        </p>
      )}
      {card.problems.map((problem) => (
        <p key={problem} role="alert" className="whitespace-pre-wrap text-destructive">
          {problem}
        </p>
      ))}
      {refused[`agents.${card.id}`] === undefined ? null : (
        <p role="alert" className="whitespace-pre-wrap text-destructive">
          {refused[`agents.${card.id}`]}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        {card.testable ? (
          <Button
            type="button"
            variant="outline"
            aria-label={`Test ${card.id}`}
            disabled={busy}
            onClick={() => onTest(card.id)}
          >
            {testing === card.id ? 'Testing…' : 'Test this agent'}
          </Button>
        ) : null}
        {card.canRemove ? (
          <Button type="button" variant="outline" aria-label={`Remove ${card.id}`} onClick={() => onRemove(card.id)}>
            Remove the agent…
          </Button>
        ) : null}
      </div>
      <details>
        <summary className="cursor-pointer text-muted-foreground">Details</summary>
        <div className="mt-2 flex flex-col gap-3">
          {editors.map((editor) => (
            <EditorRow
              key={editor.field}
              id={card.id}
              editor={editor}
              raw={fieldOf(editor.field)?.raw}
              refusal={refused[`agents.${card.id}.${editor.field}`] ?? null}
              onSetField={onSetField}
            />
          ))}
          <table className="w-full text-left">
            <caption className="sr-only">Every field of {card.id}, and the layer that set it</caption>
            <thead>
              <tr>
                <th scope="col">Field</th>
                <th scope="col">Value</th>
                <th scope="col">Set by</th>
              </tr>
            </thead>
            <tbody>
              {card.fields.map((field) => (
                <tr key={field.key}>
                  <th scope="row" className="font-normal">
                    {field.name}
                  </th>
                  <td className="break-all">{field.value}</td>
                  <td>{field.layerWord}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </Card>
  )
}
