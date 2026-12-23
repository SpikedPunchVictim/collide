// Describe what to show (ts-0206-nf; 0.11, The ask box; note 16 of the board mock): the request Collide sends for an ask
// started from the filter bar's box. It names the Tasks page's view through a fixed preamble that Collide writes before
// the person's words, so `ask.start` has no field for it. The window also narrows such an ask (`ui/call.ts`).
import { cleanText } from '../ui/validate.ts'

/** The view a Describe ask is scoped to: its name, and the expression it holds of its own, or null for none. */
export interface DescribeView {
  readonly name: string
  readonly where: string | null
}

/** The line every Describe request opens with. */
export const DESCRIBE_PREAMBLE = 'Describe what to show on the Tasks page.'

/** The most of a view's name and of its expression the preamble repeats. */
const MAX_NAME = 80
const MAX_WHERE = 400

/**
 * The request for an ask from the Describe box: the preamble with the view's name and expression, the one rule that
 * narrows the agent, then the person's words, which are the last line and are not changed.
 */
export function describeRequest(view: DescribeView, words: string): string {
  const where = view.where === null ? '' : cleanText(view.where, MAX_WHERE)
  const expression = where === '' ? 'it has no expression of its own' : `its expression is ${where}`
  return [
    `${DESCRIBE_PREAMBLE} The view is "${cleanText(view.name, MAX_NAME)}"; ${expression}.`,
    'Rules: answer with set_view only; say plainly what a view cannot express.',
    words,
  ].join('\n')
}
