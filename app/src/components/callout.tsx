// A callout (note 87 of the board mock): a border and a pale fill in its tone, over the card. Its text stays the body
// colour, so it reads as it does anywhere else. The fill and the edge are roles of the scheme (`--warning-tint`,
// `--warning-edge`), and `test/contrast.test.ts` measures the text on each fill.
import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'

export type CalloutTone = 'info' | 'warning' | 'error'

const TONE: Record<CalloutTone, string> = {
  info: 'border-info-edge bg-info-tint',
  warning: 'border-warning-edge bg-warning-tint',
  error: 'border-error-edge bg-error-tint',
}

export function Callout({ tone, className, ...props }: ComponentProps<'div'> & { readonly tone: CalloutTone }) {
  const classes = cn('rounded-lg border', TONE[tone], className)
  return <div data-slot="callout" data-tone={tone} className={classes} {...props} />
}
