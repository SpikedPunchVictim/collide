// A card of the Field (ts-0181-ft; notes 5 to 7 of the board mock): the title, the short id and stage, and the chips.
// The board's columns and the run order draw the same card, so a task is read the same in each.
import { useContext } from 'react'
import { Badge } from '@/components/ui/badge'
import { LIFT, cn } from '@/lib/utils'
import { DOT, TEXT, chipTone } from './colours.ts'
import { MarkedContext } from './marked.ts'
import type { Card, Chip } from './model.ts'

export interface CardButtonProps {
  readonly card: Card
  readonly selected: boolean
  /** The card changed in a read just now: it flashes once (`field-flash` in `index.css`), and says nothing. */
  readonly flash: boolean
  /** The card is of the epic that is picked (ts-0216-ve): it is lit, and says nothing. */
  readonly lit?: boolean
  readonly onSelect: (id: string) => void
}

export function CardButton({ card, selected, flash, lit = false, onSelect }: CardButtonProps) {
  const marked = useContext(MarkedContext).has(card.key)
  return (
    <button
      type="button"
      data-card={card.id}
      data-flash={flash ? 'true' : undefined}
      data-lit={lit ? 'true' : undefined}
      data-marked={marked ? 'true' : undefined}
      aria-current={selected}
      onClick={() => onSelect(card.id)}
      className={cn(
        'flex w-full cursor-pointer flex-col gap-1.5 rounded-lg border bg-card px-3 py-2.5 text-left',
        LIFT,
        'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
        // A card being worked on has the lit border (note 5).
        card.category === 'active' && 'border-c-active ring-1 ring-c-active',
        selected && 'outline-2 outline-offset-1 outline-ring',
        lit && 'border-primary/60 bg-primary/10',
        // Marked by an agent: a ring, and nothing is hidden (note 53).
        marked && 'ring-2 ring-primary',
        flash && 'field-flash',
      )}
    >
      <span
        className={cn('leading-snug font-medium', card.category === 'dropped' && 'text-muted-foreground line-through')}
      >
        {card.title}
      </span>
      <span className="text-xs text-muted-foreground">
        {card.shortId}
        {card.stage === null ? null : ` · ${card.stage}`}
      </span>
      {card.chips.length === 0 ? null : (
        <span className="flex flex-wrap gap-1.5">
          {card.chips.map((chip) => (
            <ChipView key={chip.id} chip={chip} />
          ))}
        </span>
      )}
    </button>
  )
}

/**
 * A chip's own look. A status takes its category's colour (`--c-*`); a difference is warning and a collision a fault. A
 * hub chip (`unblocks`) is a fact, not a state, so it is plain (note 86). The words are always written beside it.
 */
function chipClass(chip: Chip): string {
  switch (chip.id) {
    case 'status':
      return TEXT[chip.category!]
    case 'divergence':
      return 'border-warning/40 text-warning'
    case 'collision':
      return 'border-error/40 text-error'
    case 'unblocks':
      return 'font-medium text-foreground'
    case 'waits':
      return 'text-muted-foreground'
  }
}

function ChipView({ chip }: { chip: Chip }) {
  return (
    <Badge variant="outline" data-tone={chipTone(chip)} className={cn('font-normal', chipClass(chip))}>
      {chip.id === 'status' ? <span className={cn('size-2 rounded-full', DOT[chip.category!])} /> : null}
      {chip.id === 'divergence' ? <span aria-hidden="true">↗</span> : null}
      {chip.text}
    </Badge>
  )
}
