// The Lines control on Tracks and the Queue (0.11; revision 22; ts-0417-gj): pick the selected line, all lines, or a
// hand-picked multiselect grouped by open board.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/utils'
import { boardName, isMissing } from '../frame/boards.ts'
import type { BoardSummary } from '../loop/types.ts'
import {
  ALL_LINES,
  type LineRef,
  type LinesChoice,
  SELECTED_LINE,
  isLineChecked,
  lineKey,
  linesChoiceLabel,
} from './lines.ts'

export interface LinesControlProps {
  readonly boards: readonly BoardSummary[]
  readonly selected: LineRef | null
  readonly choice: LinesChoice
  readonly onChoose: (choice: LinesChoice) => void
  readonly onToggleLine: (line: LineRef) => void
}

export function LinesControl({ boards, selected, choice, onChoose, onToggleLine }: LinesControlProps) {
  const [open, setOpen] = useState(false)
  const label = linesChoiceLabel(choice, selected, boards)
  const selectedText =
    selected === null
      ? null
      : `${(() => {
          const found = boards.find((each) => each.id === selected.board)
          return found === undefined ? selected.board : boardName(found)
        })()} · ${selected.line}`
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="outline" size="sm" aria-label={`Lines: ${label}`} title="Choose which lines to show">
          <span className="text-muted-foreground">Lines:</span>
          <span>{label}</span>
          <ChevronDown />
        </Button>
      </PopoverTrigger>
      <PopoverContent aria-label="Lines shown" align="end" className="w-72">
        <div className="flex flex-col gap-1">
          <button
            type="button"
            aria-pressed={choice.mode === 'all'}
            onClick={() => {
              onChoose(ALL_LINES)
              setOpen(false)
            }}
            className={cn(
              'flex w-full cursor-pointer flex-col rounded-md px-2 py-1.5 text-left hover:bg-muted',
              choice.mode === 'all' && 'bg-primary/10 font-semibold text-primary',
            )}
          >
            <span>All lines</span>
            <span className="text-xs font-normal text-muted-foreground">
              Includes lines added later
            </span>
          </button>
          <button
            type="button"
            aria-pressed={choice.mode === 'selected'}
            disabled={selected === null}
            onClick={() => {
              onChoose(SELECTED_LINE)
              setOpen(false)
            }}
            className={cn(
              'flex w-full cursor-pointer flex-col rounded-md px-2 py-1.5 text-left hover:bg-muted disabled:cursor-not-allowed disabled:opacity-50',
              choice.mode === 'selected' && 'bg-primary/10 font-semibold text-primary',
            )}
          >
            <span>Selected line</span>
            {selectedText === null ? null : (
              <span className="text-xs font-normal text-muted-foreground">{selectedText}</span>
            )}
          </button>
          {boards.length === 0 ? null : <hr className="my-1 border-t" />}
          {boards.map((board) => {
            const name = boardName(board)
            const gone = isMissing(board)
            return (
              <fieldset key={board.id} aria-label={name} className="flex flex-col gap-0.5 px-1 py-0.5">
                <legend className="px-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
                  {name}
                </legend>
                {gone || board.lines.length === 0 ? (
                  <p className="px-1 text-xs text-muted-foreground">
                    {gone ? 'folder not found' : 'No lines'}
                  </p>
                ) : (
                  board.lines.map((line) => {
                    const target: LineRef = { board: board.id, line: line.ref_name }
                    const checked = isLineChecked(target, choice, selected)
                    return (
                      <label
                        key={lineKey(board.id, line.ref_name)}
                        className="flex cursor-pointer items-center gap-2 rounded-md px-1.5 py-1 text-sm hover:bg-muted"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => onToggleLine(target)}
                          aria-label={`${name} · ${line.ref_name}`}
                          className="size-3.5 accent-primary"
                        />
                        <span className="min-w-0 truncate">{line.ref_name}</span>
                      </label>
                    )
                  })
                )}
              </fieldset>
            )
          })}
        </div>
      </PopoverContent>
    </Popover>
  )
}

function ChevronDown() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-3.5">
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}
