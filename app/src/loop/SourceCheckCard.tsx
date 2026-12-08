// The card of a source that could not be checked (ts-0289-fe; mock note 100). The pack says why in the item's own
// title and reason; this file draws them, names the tasks that stay, and offers Retry and Dismiss. The app names no
// command of its own: a command shows (with Copy) only when the reason quotes one in backticks.
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { QUEUE_KIND_WORDS } from '../components/words.ts'
import { CopyButton } from '../firstrun/CopyButton.tsx'
import { parts } from '../firstrun/model.ts'
import type { SourceFacts } from './source-facts.ts'
import type { QueueItem } from './types.ts'
import { sinceWords } from './words.ts'

/** What the card calls: the two answers a source check takes, each with the item's id. */
export interface SourceCheckActions {
  readonly retry: (item: string) => Promise<void>
  readonly dismiss: (item: string) => Promise<void>
}

/** The tasks that stay, in words: with none known or none there, only that nothing is removed. */
const keptWords = (kept: number | null): string => {
  if (kept === null || kept <= 0) return 'Nothing is removed.'
  const [count, verb] = kept === 1 ? ['1 task', 'stays'] : [`${kept} tasks`, 'stay']
  return `${count} from it ${verb} on the board as of the last check. Nothing is removed.`
}

export function SourceCheckCard({
  item,
  facts,
  sending,
  actions,
}: {
  readonly item: QueueItem
  readonly facts: SourceFacts | undefined
  readonly sending: boolean
  readonly actions: SourceCheckActions
}) {
  const source = item.source ?? 'the source'
  const reason = item.detail ?? ''
  const command = parts(reason).find((part) => part.code && part.text.trim() !== '')
  const retryNote = `${item.id}-retry-note`
  const dismissNote = `${item.id}-dismiss-note`
  const pack = facts?.pack ?? null
  return (
    <Card role="group" aria-label="A source that could not be checked">
      <CardHeader>
        <CardTitle>
          <Badge variant="warning">{QUEUE_KIND_WORDS.source_check}</Badge>
        </CardTitle>
        <CardDescription>{`${pack === null ? '' : `${pack} · `}since ${sinceWords(item.since_ms)}`}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-base">
        <p>
          <b>{item.title}</b>
        </p>
        {reason === '' ? null : (
          <p>
            {parts(reason).map((part, index) =>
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
        {command === undefined ? null : (
          <div className="flex flex-wrap items-center gap-2">
            <span>
              {'The command '}
              <code className="font-mono">{command.text}</code>
            </span>
            <CopyButton text={command.text} />
          </div>
        )}
        <p className="text-muted-foreground">{keptWords(facts?.kept ?? null)}</p>
        <div className="flex flex-wrap items-start gap-4">
          <div className="flex max-w-xs flex-col gap-1">
            <Button disabled={sending} aria-describedby={retryNote} onClick={() => void actions.retry(item.id)}>
              Retry
            </Button>
            <small id={retryNote} className="text-muted-foreground">
              {`Checks ${source} now. A good check clears this card.`}
            </small>
          </div>
          <div className="flex max-w-xs flex-col gap-1">
            <Button
              variant="outline"
              disabled={sending}
              aria-describedby={dismissNote}
              onClick={() => void actions.dismiss(item.id)}
            >
              Dismiss
            </Button>
            <small id={dismissNote} className="text-muted-foreground">
              Hides it until the source is fresh and fails again. A restart shows it again.
            </small>
          </div>
        </div>
      </CardContent>
    </Card>
  )
}
