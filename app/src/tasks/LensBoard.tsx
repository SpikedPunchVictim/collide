// The lens on the Tasks page (ts-0204-ea; 0.11, A view and a lens are two things; note 48 of the board mock): a column
// for each group the agent made, with its name and its reason under it, and "Not grouped" for the tasks it left out.
// The name and the reason are the agent's words, so they are text, and the reason says whose it is. Selecting a group
// selects its tasks and launches nothing.
import { ListState } from '../components/list-state.tsx'
import type { ReactNode } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { countOf, countWords } from '../lib/format.ts'
import { CardButton } from './CardButton.tsx'
import { type LensBoard as Board, type LensColumn, lensStamp } from './lens.ts'
import type { Card } from './model.ts'
import type { Lens } from '../ui/index.ts'

export interface LensBoardProps {
  readonly lens: Lens
  readonly board: Board
  /** The keys of the tasks that are selected. */
  readonly selectedIds: ReadonlySet<string>
  readonly selected: string | null
  readonly flashed: ReadonlySet<string>
  readonly onSelect: (cardId: string) => void
  /** Selects the keys of a group, or takes them out of the selection. */
  readonly onSelectGroup: (ids: readonly string[], on: boolean) => void
  /** True while additional lens groups are still streaming in (ts-0325-ux). */
  readonly streaming?: boolean
}

export function LensBoard({
  lens,
  board,
  selectedIds,
  selected,
  flashed,
  onSelect,
  onSelectGroup,
  streaming = false,
}: LensBoardProps) {
  const cards = (list: readonly Card[]) =>
    list.map((card) => (
      <CardButton
        key={card.id}
        card={card}
        selected={card.id === selected}
        flash={flashed.has(card.id)}
        onSelect={onSelect}
      />
    ))
  return (
    <section aria-label="Lens" className="flex min-w-0 flex-1 flex-col gap-2">
      <p role="status" aria-label="About this lens" className="flex items-center gap-2 text-sm text-muted-foreground">
        <span>{lensStamp(lens)}</span>
        {streaming ? (
          <Badge variant="secondary" className="text-2xs">
            Streaming groups…
          </Badge>
        ) : null}
      </p>
      <div aria-label="Columns" className="flex items-start gap-3 overflow-x-auto pb-2">
        {board.groups.map((group, position) => (
          <GroupColumn
            key={position}
            group={group}
            chosen={group.ids.filter((id) => selectedIds.has(id)).length}
            onSelectGroup={onSelectGroup}
          >
            {cards(group.cards)}
          </GroupColumn>
        ))}
        {board.rest === null ? null : (
          <section
            data-column
            data-rest="dim"
            aria-label="Not grouped"
            className="flex w-[280px] shrink-0 flex-col gap-2 rounded-lg border bg-muted p-2.5 opacity-60"
          >
            <div className="flex items-start gap-2 px-1 pb-1">
              <div className="min-w-0 flex-1">
                <div className="font-semibold">Not grouped</div>
                <div className="text-xs text-muted-foreground">The agent left these out</div>
              </div>
              <span className="text-sm font-medium text-muted-foreground">{countWords(board.rest.cards.length)}</span>
            </div>
            {board.rest.cards.length === 0 ? (
              <ListState kind="empty" title="Nothing here." hint="A task shows here when the agent leaves it out." />
            ) : (
              cards(board.rest.cards)
            )}
          </section>
        )}
      </div>
    </section>
  )
}

interface GroupColumnProps {
  readonly group: LensColumn
  /** How many of the group's keys are selected. */
  readonly chosen: number
  readonly onSelectGroup: LensBoardProps['onSelectGroup']
  readonly children: ReactNode
}

function GroupColumn({ group, chosen, onSelectGroup, children }: GroupColumnProps) {
  const all = group.ids.length > 0 && chosen === group.ids.length
  return (
    <section
      data-column
      data-lens-group
      aria-label={group.name}
      className="flex w-[280px] shrink-0 flex-col gap-2 rounded-lg border bg-muted p-2.5"
    >
      <div className="flex items-start gap-2 px-1 pb-1">
        <div className="min-w-0 flex-1">
          <div className="font-semibold break-words">{group.name}</div>
          <div className="text-xs break-words text-muted-foreground">
            <Badge variant="outline" className="mr-1 border-waiting/40 text-waiting">
              Agent:
            </Badge>
            {group.reason}
          </div>
        </div>
        <span className="text-sm font-medium text-muted-foreground">{countWords(group.cards.length)}</span>
      </div>
      {children}
      {group.gone === 0 ? null : (
        <p className="px-1 text-xs text-muted-foreground">
          {`${countOf(group.gone, 'task')} of this group ${group.gone === 1 ? 'is' : 'are'} no longer on the board`}
        </p>
      )}
      <div className="flex items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          aria-pressed={all}
          title="Selects these tasks. Nothing is launched."
          className={cn(all && 'bg-primary/10 font-semibold text-primary')}
          onClick={() => onSelectGroup(group.ids, !all)}
        >
          {all ? 'Group selected' : 'Select group'}
        </Button>
        {chosen === 0 ? null : (
          <span className="text-xs text-muted-foreground">{`${countWords(chosen)} selected`}</span>
        )}
      </div>
    </section>
  )
}
