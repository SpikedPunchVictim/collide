// The budget of a prompt run, which a person types in dollars (ts-0235-bk), and the words for money the page shows. The
// daemon takes a number, so the text is read here, once, and a bad one is said in words before anything is sent.
import type { RunRecord } from './types.ts'

/** What the field holds before anyone types. */
export const DEFAULT_BUDGET = '2.50'

/** An amount to send, or why the text is not one. */
export type Budget = { readonly usd: number } | { readonly problem: string }

/** The amount in the field. Empty, not a number, zero and negative are each a problem in words. */
export function parseBudget(text: string): Budget {
  const typed = text.trim()
  if (typed === '') return { problem: 'Type the most this run may cost, in dollars.' }
  const usd = Number(typed)
  if (!Number.isFinite(usd)) return { problem: `"${typed}" is not an amount in dollars.` }
  if (usd <= 0) return { problem: 'The budget must be above $0.' }
  return { usd }
}

/** Dollars and cents: `$2.50`. */
export const dollarsWords = (usd: number): string => `$${usd.toFixed(2)}`

/** The amount above which the page warns, and still lets the run start (ts-0236-wb). */
export const LARGE_BUDGET_USD = 10

/** The warning for an amount above `LARGE_BUDGET_USD`, or null: $10.00 or less, and text that is not an amount. */
export function largeBudgetWarning(budget: Budget): string | null {
  if ('problem' in budget || budget.usd <= LARGE_BUDGET_USD) return null
  return `More than ${dollarsWords(LARGE_BUDGET_USD)}: check the amount.`
}

/**
 * What the run cost, from its record: "$0.84", or "at least $0.84" when a turn did not report its cost. Nothing when no
 * turn did, since an unknown cost is not $0.00 (0.13).
 */
export function costWords(record: RunRecord | null): string | null {
  if (record === null) return null
  const turns = record.calls.filter((call) => call.scope === 'turn' || call.scope === 'step')
  const known = turns.flatMap((call) => (call.cost?.currency === 'USD' ? [call.cost.amount] : []))
  if (known.length === 0) return null
  const total = dollarsWords(known.reduce((sum, amount) => sum + amount, 0))
  return known.length < turns.length ? `at least ${total}` : total
}
