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

/** The tone of a chip on a card: a status takes its category's, a difference is warning, a collision is a fault. */
export function chipTone(chip: Chip): Tone {
  switch (chip.id) {
    case 'status':
      return CATEGORY_TONE[chip.category!]
    case 'divergence':
      return 'warning'
    case 'collision':
      return 'error'
    case 'waits':
    case 'unblocks':
      return 'neutral'
  }
}
