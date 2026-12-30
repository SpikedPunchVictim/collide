// A card of the Tasks page (ts-0181-ft; notes 5 to 7 of the board mock): the title, the short id and stage, and the
// chips. The board's columns and the run order draw the same card, so a task is read the same in each.
import { useContext } from 'react'
import { Badge } from '@/components/ui/badge'
import { UntrustedMark } from '@/components/untrusted-mark'
import { LIFT, cn } from '@/lib/utils'
import { DOT, TEXT, chipTone } from './colours.ts'
import { WorkingContext } from '../runs/working.ts'
import { NeedsYouContext } from '../runs/questions.ts'
import { MarkedContext } from './marked.ts'
import type { Card, Chip } from './model.ts'

export interface CardButtonProps {
  readonly card: Card
  readonly selected: boolean
  /** The card changed in a read just now: it flashes once (`tasks-flash` in `index.css`), and says nothing. */
  readonly flash: boolean
  /** The card is of the epic that is picked (ts-0216-ve): it is lit, and says nothing. */
  readonly lit?: boolean
  /** The card is part of a multi-task selection (ts-0558-ms). */
  readonly multiSelected?: boolean
  readonly onSelect: (id: string) => void
  /** Called instead of `onSelect` on Command/Control-click or Shift-click. */
  readonly onMultiSelect?: (key: string, shift: boolean) => void
}

export function CardButton({
  card,
  selected,
  flash,
  lit = false,
  multiSelected = false,
  onSelect,
  onMultiSelect,
}: CardButtonProps) {
  const marked = useContext(MarkedContext).has(card.key)
  const works = useContext(WorkingContext).has(card.key)
  const needsYou = useContext(NeedsYouContext).has(card.key)
  return (
    <button
      type="button"
      data-card={card.id}
      data-card-slot={card.slot}
      data-copy={card.copy ? 'true' : undefined}
      data-flash={flash ? 'true' : undefined}
      data-lit={lit ? 'true' : undefined}
      data-marked={marked ? 'true' : undefined}
      data-needs-you={needsYou ? 'true' : undefined}
      data-multi-selected={multiSelected ? 'true' : undefined}
      aria-current={selected}
      onClick={(event) => {
        if (onMultiSelect !== undefined && (event.metaKey || event.ctrlKey || event.shiftKey)) {
          event.preventDefault()
          onMultiSelect(card.key, event.shiftKey)
          return
        }
        onSelect(card.id)
      }}
      className={cn(
        'flex w-full cursor-pointer flex-col gap-1.5 rounded-lg border bg-card px-3 py-2.5 text-left',
        // The copy a second label draws is dashed and has no fill: the same card, a pointer to its home (note 102).
        card.copy && 'border-dashed bg-transparent',
        LIFT,
        'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
        // A card being worked on has the lit border (note 5).
        card.category === 'active' && 'border-c-active ring-1 ring-c-active',
        // The light that goes round needs a faint border to show against.
        works && 'atwork border-c-active/30 ring-0',
        needsYou && !works && 'border-ask-edge bg-ask-tint/40',
        selected && 'outline-2 outline-offset-1 outline-ring',
        multiSelected && 'border-primary ring-2 ring-primary/70',
        lit && 'border-primary/60 bg-primary/10',
        // Marked by an agent: a ring, and nothing is hidden (note 53).
        marked && 'ring-2 ring-primary',
        flash && 'tasks-flash',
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
      {!needsYou && card.chips.length === 0 ? null : (
        <span className="flex flex-wrap gap-1.5">
          {needsYou ? (
            <Badge variant="warning" data-tone="warning" data-needs-you-badge="true">
              Needs you
            </Badge>
          ) : null}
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
    case 'untrusted':
      return 'border-warning/40 text-warning'
    case 'collision':
      return 'border-error/40 text-error'
    case 'unblocks':
      return 'font-medium text-foreground'
    case 'wait':
      // What needs the person is the Queue's warning badge (`Badge variant="warning"`); a wait on another is muted.
      return cn('max-w-full min-w-0', chip.person !== true && 'text-muted-foreground')
    case 'carries':
      return 'border-info/40 text-info'
    case 'not-carried':
      return 'border-warning/40 text-warning'
    case 'reopened':
    case 'folded':
    case 'superseded':
    case 'waits':
    case 'also':
    case 'also-under':
      return 'text-muted-foreground'
  }
}

function ChipView({ chip }: { chip: Chip }) {
  // The mark is drawn by its own component, which the drawer's header draws too (note 109).
  if (chip.id === 'untrusted') return <UntrustedMark why={chip.title ?? ''} />
  const needsPerson = chip.id === 'wait' && chip.person === true
  return (
    <Badge
      variant={needsPerson ? 'warning' : 'outline'}
      data-tone={chipTone(chip)}
      title={chip.title}
      className={cn(!needsPerson && 'font-normal', chipClass(chip))}
    >
      {chip.id === 'status' ? <span className={cn('size-2 rounded-full', DOT[chip.category!])} /> : null}
      {chip.id === 'divergence' ? <span aria-hidden="true">↗</span> : null}
      {chip.lead === undefined ? (
        chip.text
      ) : (
        <>
          <span className="shrink-0">{chip.lead}</span>
          <span className="min-w-0 truncate">{chip.clip}</span>
        </>
      )}
    </Badge>
  )
}
