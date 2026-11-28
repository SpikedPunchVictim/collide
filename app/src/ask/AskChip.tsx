// The chip on the Field (ts-0203-xn; 0.11, Chips; notes 49, 50 and 53 of the board mock): what an ask or a client
// changed, above what it changed. Collide's statement comes first and is Collide's own words. Below it, marked as the
// agent's, are its title and closing words, as text. Then who made it and when, the flag about reads, Undo, and Save
// as a view for a change of the view.
import { type ReactNode, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/utils'
import type { ViewEntry } from '../field/types.ts'
import { celOf, saveBoxOf } from '../filters/model.ts'
import type { Chip } from '../ui/state.ts'
import { FLAG_WORDS, byWords, chipWord, flagOf, readsWords, savedViewOf, timeWords } from './chip.ts'
import type { AskRun } from './model.ts'

export interface AskChipProps {
  readonly chip: Chip
  /** The ask that made it, or null for a client outside the window. */
  readonly run: AskRun | null
  /** Undo is offered: this is the last change and a person's own change has not ended it. */
  readonly undo: boolean
  /** The name of the view this chip was saved as, or null. */
  readonly saved: string | null
  /** How many of the view's tasks the change shows, in words, for a change of the view. */
  readonly count: string | null
  /** The selected view as the board lists it, which Save as a view starts from. */
  readonly base: ViewEntry | undefined
  /** The board's views, which a name typed in the save box is looked up in. */
  readonly views: readonly ViewEntry[]
  readonly onUndo: () => void
  /** Writes a view of the person's own, replacing one of that name if asked. A refusal is the words it throws. */
  readonly onSave: (name: string, view: NonNullable<ReturnType<typeof viewOf>>, overwrite: boolean) => Promise<void>
}

const viewOf = (chip: Chip, base: ViewEntry | undefined, name: string) => {
  const made = savedViewOf(chip, base, name)
  return 'view' in made ? made.view : null
}

export function AskChip({ chip, run, undo, saved, count, base, views, onUndo, onSave }: AskChipProps) {
  const flag = flagOf(chip, run)
  const seconds = run?.endedAt == null ? null : Math.round((run.endedAt - run.startedAt) / 100) / 10
  const expression = chip.view === undefined ? null : celOf(chip.view.filter, base?.view.where)
  const layout = chip.view === undefined ? [] : layoutLines(chip)
  return (
    <section aria-label="What the ask changed" className="flex flex-col gap-1.5 rounded-lg border bg-card px-3 py-2.5">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant="outline" className="border-primary/40 text-primary">
          {chipWord(chip)}
        </Badge>
        <b>{chip.statement}</b>
        {count === null ? null : <span className="text-sm text-muted-foreground">{count}</span>}
        <span className="flex-1" />
        {undo ? (
          <Button variant="outline" size="sm" onClick={onUndo}>
            Undo
          </Button>
        ) : (
          <span className="text-xs text-muted-foreground">Undo ended: you changed the view</span>
        )}
        {chip.tool !== 'set_view' ? null : saved === null ? (
          <SaveAsView chip={chip} base={base} views={views} onSave={onSave} />
        ) : (
          <Badge variant="outline" className="border-c-done/40 text-c-done">{`Saved as a view: ${saved}`}</Badge>
        )}
      </div>
      {expression === null && layout.length === 0 ? null : (
        <pre className="rounded-md bg-muted px-2.5 py-1.5 font-mono text-xs whitespace-pre-wrap">
          {[expression, ...layout].filter((line) => line !== null).join('\n')}
        </pre>
      )}
      {chip.tool === 'highlight' ? (
        <p className="text-sm text-muted-foreground">These tasks are marked; nothing is hidden.</p>
      ) : null}
      {chip.title === null ? null : (
        <div className="text-sm">
          <Badge variant="outline" className="border-waiting/40 text-waiting">
            The agent&apos;s words, unverified
          </Badge>{' '}
          <b>{chip.title}</b>
          {chip.reason === null || chip.reason === '' ? null : `. ${chip.reason}`}
          {run === null || run.words === '' ? null : ` ${run.words}`}
        </div>
      )}
      <div className="text-xs text-muted-foreground">
        {[
          byWords(chip),
          run === null ? `changed at ${timeWords(chip.at)}` : `asked at ${timeWords(chip.at)}: “${run.request}”`,
          seconds === null ? null : `${seconds} s`,
          run?.cost ?? null,
          readsWords(run),
        ]
          .filter((part) => part !== null)
          .join(' · ')}
      </div>
      {flag === null ? null : (
        <div
          role="note"
          className={cn('rounded-md border border-waiting/35 bg-waiting/10 px-2.5 py-1.5 text-sm')}
        >
          <b>{FLAG_WORDS[flag].bold}</b>
          {FLAG_WORDS[flag].rest}
        </div>
      )}
    </section>
  )
}

/** The lines of the grouping and the sort the change set, as the mock writes them under the expression. */
function layoutLines(chip: Chip): string[] {
  const view = chip.view
  if (view === undefined) return []
  return [
    ...(view.groupBy === null ? [] : [`layout.groupBy: ${view.groupBy}`]),
    ...(view.sort === null ? [] : [`layout.sort: ${view.sort.by} ${view.sort.dir}`]),
  ]
}

/** Save as a view (0.11, Chips): a name, and a view of the person's own with what the change made. */
function SaveAsView({
  chip,
  base,
  views,
  onSave,
}: Pick<AskChipProps, 'chip' | 'base' | 'views' | 'onSave'>): ReactNode {
  const [open, setOpen] = useState(false)
  const [name, setName] = useState('My view')
  const [problem, setProblem] = useState<string | null>(null)
  const box = saveBoxOf(views, name)
  const replacing = box.kind === 'replace'
  const save = async () => {
    const made = savedViewOf(chip, base, name)
    if ('why' in made) {
      setProblem(made.why)
      return
    }
    try {
      await onSave(made.view.name, made.view, replacing)
      setOpen(false)
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : String(failure))
    }
  }
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        setProblem(null)
      }}
    >
      <PopoverTrigger asChild>
        <Button variant="outline" size="sm">
          Save as a view…
        </Button>
      </PopoverTrigger>
      <PopoverContent aria-label="Save as a view" className="flex flex-col gap-2 p-3">
        <label htmlFor="ask-view-name" className="text-sm font-medium">
          View name
        </label>
        <Input id="ask-view-name" value={name} autoComplete="off" onChange={(event) => setName(event.target.value)} />
        <p className="text-xs text-muted-foreground">
          {replacing
            ? `${box.name} is already your view. Replace it with what this change made.`
            : 'The view is kept for you.'}
        </p>
        {box.kind === 'refused' ? <p className="text-sm text-destructive">{box.why}</p> : null}
        {problem === null ? null : (
          <p role="alert" className="text-sm text-destructive">
            {problem}
          </p>
        )}
        <div className="flex justify-end">
          <Button size="sm" disabled={box.kind === 'refused'} onClick={() => void save()}>
            {replacing ? `Replace ${box.name}` : 'Save view'}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  )
}
