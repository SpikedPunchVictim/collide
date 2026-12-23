// The Columns menu of the Tasks page's view row (ts-0304-xv; note 102): what the columns of the board are, Auto first,
// then the modes the view's tasks can fill. A pick is the person's own choice and is kept with Save as a view.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/utils'
import type { ColumnsChoice } from '../ui/state.ts'
import { GROUP_MODES, GROUP_WORDS, autoMode, chosenColumns, offeredModes } from './model.ts'
import type { TasksData } from './types.ts'

export interface ColumnsMenuProps {
  readonly data: TasksData
  /** What the view or the person asked for: a mode, `auto`, or nothing. A mode the tasks cannot fill draws as Auto. */
  readonly groupBy: string | null
  readonly onPick: (choice: ColumnsChoice) => void
}

/** The button's words: "Columns: Auto: Stage of work" while Auto holds, else "Columns: Label". */
export function columnsWords(data: TasksData, groupBy: string | null): string {
  const chosen = chosenColumns(data, groupBy)
  const word = GROUP_WORDS[chosen === 'auto' ? autoMode(data) : chosen].word
  return chosen === 'auto' ? `Columns: Auto: ${word}` : `Columns: ${word}`
}

export function ColumnsMenu(props: ColumnsMenuProps) {
  const [open, setOpen] = useState(false)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" title="What the columns of this view are" aria-haspopup="menu">
          {columnsWords(props.data, props.groupBy)}
          <ChevronDown />
        </Button>
      </PopoverTrigger>
      <PopoverContent role="presentation" className="min-w-72 p-1">
        <ColumnsMenuBody
          {...props}
          onPick={(choice) => {
            props.onPick(choice)
            setOpen(false)
          }}
        />
      </PopoverContent>
    </Popover>
  )
}

/** What the menu holds, apart from the popover that shows it, so a test renders it for any view. */
export function ColumnsMenuBody({ data, groupBy, onPick }: ColumnsMenuProps) {
  const chosen = chosenColumns(data, groupBy)
  const offered = offeredModes(data)
  const left = GROUP_MODES.filter((mode) => !offered.includes(mode))
  const hidden = left.map((mode) => GROUP_WORDS[mode].word.toLowerCase())
  const oneSource = autoMode(data) === 'status'
  const row = (key: ColumnsChoice, word: string, sub: string) => (
    <button
      key={key}
      type="button"
      role="menuitemradio"
      aria-checked={chosen === key}
      onClick={() => onPick(key)}
      className={cn(
        'flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-sm',
        'hover:bg-muted focus-visible:bg-muted focus-visible:outline-none',
      )}
    >
      <span className="grow">
        {word}
        <span className="block text-xs text-muted-foreground">{sub}</span>
      </span>
      {chosen === key ? <Tick /> : null}
    </button>
  )
  return (
    <div role="menu" aria-label="Columns">
      {row(
        'auto',
        `Auto: ${GROUP_WORDS[autoMode(data)].word}`,
        oneSource ? 'One source here, so its own states' : 'More than one source here, so stage of work',
      )}
      {GROUP_MODES.filter((mode) => offered.includes(mode)).map((mode) =>
        row(mode, GROUP_WORDS[mode].word, GROUP_WORDS[mode].sub),
      )}
      <hr className="my-1 border-border" />
      <p className="px-2.5 py-0.5 text-xs text-muted-foreground">
        Save as a view keeps this choice.
        {hidden.length > 0 ? ` Not offered here, since it would be one column: ${hidden.join(', ')}.` : ''}
      </p>
    </div>
  )
}

function ChevronDown() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-4">
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}

function Tick() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-4">
      <path d="M20 6 9 17l-5-5" />
    </svg>
  )
}
