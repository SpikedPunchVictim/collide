// The card of a status the board does not map (ts-0300-rw; mock note 108). The pack says which status in the item's own
// title and detail; this file draws them, says where the status's tasks go, shows the board.yaml snippet that fixes it
// (with Copy), and offers Dismiss. The app names no command of its own and writes nothing: the fix is the person's.
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { QUEUE_KIND_WORDS } from '../components/words.ts'
import { CopyButton } from '../firstrun/CopyButton.tsx'
import { parts } from '../firstrun/model.ts'
import type { SourceFacts } from './source-facts.ts'
import type { QueueItem } from './types.ts'
import { clockWords, countOf } from '../lib/format.ts'

/** What the card calls: the one answer a status check takes, with the item's id. */
export interface StatusCheckActions {
  readonly dismiss: (item: string) => Promise<void>
}

/** A status as YAML reads it in a flow list: plain when it is only words, else in double quotes. */
const yamlName = (status: string): string =>
  /^[A-Za-z0-9][A-Za-z0-9 _.-]*$/.test(status) ? status : JSON.stringify(status)

/** The lines to add to `board.yaml`, with the status under the review category as the place to start from. */
export const mappingSnippet = (status: string, source = 'github'): string =>
  `status_mapping:\n  ${source}:\n    categories:\n      review: [${yamlName(status)}]`

/** Where the status's tasks go, in words: with none known or none there, no count. */
const goWords = (kept: number | null): string => {
  if (kept === null || kept <= 0) return 'Its tasks show in a column of its own and count as backlog.'
  const verbs = kept === 1 ? 'shows in a column of its own and counts' : 'show in a column of its own and count'
  return `Its ${countOf(kept, 'task')} ${verbs} as backlog.`
}

export function StatusCheckCard({
  item,
  facts,
  sending,
  actions,
}: {
  readonly item: QueueItem
  readonly facts: SourceFacts | undefined
  readonly sending: boolean
  readonly actions: StatusCheckActions
}) {
  const status = item.status ?? 'the status'
  const detail = item.detail ?? ''
  const dismissNote = `${item.id}-dismiss-note`
  const pack = facts?.pack ?? null
  const snippet = mappingSnippet(status, item.source ?? undefined)
  return (
    <Card role="group" aria-label="A project status the board does not map">
      <CardHeader>
        <CardTitle>
          <Badge variant="warning">{QUEUE_KIND_WORDS.status_check}</Badge>
        </CardTitle>
        <CardDescription>{`${pack === null ? '' : `${pack} · `}since ${clockWords(item.since_ms)}`}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-base">
        <p>
          <b>{item.title}</b>
        </p>
        {detail === '' ? null : (
          <p>
            {parts(detail).map((part, index) =>
              part.code ? (
                <code key={index} className="font-mono">
                  {part.text}
                </code>
              ) : (
                <span key={index}>{part.text}</span>
              ),
            )}
          </p>
        )}
        <p className="text-muted-foreground">{goWords(facts?.kept ?? null)}</p>
        <p>
          {'Add it under the category you want, in '}
          <code className="font-mono">board.yaml</code>
          {'.'}
        </p>
        <div className="flex flex-wrap items-start gap-2">
          <pre className="min-w-0 flex-1 overflow-x-auto rounded-md border bg-muted p-2 font-mono text-sm">
            {snippet}
          </pre>
          <CopyButton text={snippet} words="Copy the snippet" />
        </div>
        <p className="text-muted-foreground">
          {`A category op, such as Done from a menu, never writes ${status}. A person can still pick it by name.`}
        </p>
        <div className="flex max-w-xs flex-col gap-1">
          <Button
            variant="outline"
            disabled={sending}
            aria-describedby={dismissNote}
            onClick={() => void actions.dismiss(item.id)}
          >
            Dismiss the card
          </Button>
          <small id={dismissNote} className="text-muted-foreground">
            Hides it until a restart. The column stays marked.
          </small>
        </div>
      </CardContent>
    </Card>
  )
}
