// The colour of each category (0.10), as the classes the cards, columns and drawer use for its dot and its words.
import type { Chip } from './model.ts'
import type { Category } from './types.ts'

export const DOT: Record<Category, string> = {
  backlog: 'bg-c-backlog',
  ready: 'bg-c-ready',
  active: 'bg-c-active',
  review: 'bg-c-review',
  done: 'bg-c-done',
  dropped: 'bg-c-dropped',
}

/** The dot of a column: its stage's colour, and a plain one for an epic, label or source column, which has none. */
export const columnDot = (column: { readonly category?: Category }) =>
  column.category === undefined ? 'bg-muted-foreground' : DOT[column.category]

export const TEXT: Record<Category, string> = {
  backlog: 'text-c-backlog',
  ready: 'text-c-ready',
  active: 'text-c-active',
  review: 'text-c-review',
  done: 'text-c-done',
  dropped: 'text-c-dropped',
}

/**
 * What a tone is. Colour is for state only (0.11), and one map gives it (note 84): running is info, waiting on you is
 * warning, red is for faults, blocked and queued are neutral, done is success. `disabled` is the faint grey of what is
 * dropped.
 */
export type Tone = 'neutral' | 'disabled' | 'info' | 'warning' | 'success' | 'error'

/**
 * The tone of each category, as `--c-*` in `index.css` has it. A queued task is normal, so Ready and Backlog are
 * neutral, and the colour goes to Active and Review.
 */
export const CATEGORY_TONE: Record<Category, Tone> = {
  backlog: 'neutral',
  ready: 'neutral',
  active: 'info',
  review: 'warning',
  done: 'success',
  dropped: 'disabled',
}

/**
 * The tone of a chip on a card: a status takes its category's, a difference is warning, a collision is a fault. A wait
 * on the person is warning, as the Queue has what needs them; a wait on another, a reopening, a fold and a supersede
 * are neutral. Work a done task carries is info, and work it leaves out is warning. An untrusted author is warning.
 */
export function chipTone(chip: Chip): Tone {
  switch (chip.id) {
    case 'status':
      return CATEGORY_TONE[chip.category!]
    case 'divergence':
    case 'untrusted':
      return 'warning'
    case 'collision':
      return 'error'
    case 'wait':
      return chip.person === true ? 'warning' : 'neutral'
    case 'carries':
      return 'info'
    case 'not-carried':
      return 'warning'
    case 'reopened':
    case 'folded':
    case 'superseded':
    case 'waits':
    case 'unblocks':
    case 'also':
    case 'also-under':
      return 'neutral'
  }
}
