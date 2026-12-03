// The guard mode of a prompt run (ts-0246-ft): "Contained" or "Ask everything", and the words that say what each does
// and where the one in force came from. The daemon decides (`run.guard`); this file only names it, as `budget.ts`
// names the "Stop at $" field.
import type { GuardFacts, GuardMode, GuardSource } from './types.ts'

/** The two choices, in the order the field offers them. */
export const GUARD_MODES: readonly { readonly mode: GuardMode; readonly label: string }[] = [
  { mode: 'contained', label: 'Contained' },
  { mode: 'ask_everything', label: 'Ask everything' },
]

/** The mode in force when the daemon has not been asked, or could not answer: the built-in default. */
export const DEFAULT_GUARD_MODE: GuardMode = 'contained'

/** What a mode does, as one plain line. */
export function guardModeWords(mode: GuardMode): string {
  return mode === 'contained'
    ? 'Commands run inside the sandbox without asking; reaching a new host asks first.'
    : 'Every command and every edit asks first.'
}

/**
 * Where the mode came from, as one plain line. An untrusted author's is the daemon's own `reason`, so the words stay
 * the daemon's; `null` when the daemon gave none.
 */
export function guardSourceWords(source: GuardSource, reason: string | null): string {
  switch (source) {
    case 'launch':
      return 'This launch'
    case 'board':
      return 'This board'
    case 'default':
      return 'Your default'
    case 'untrusted_author':
      return reason ?? "The task's author is not trusted: every command and every edit asks first."
  }
}

/** What the field shows: the mode in force, and the line for where it came from (null when that is not known). */
export interface GuardShown {
  readonly mode: GuardMode
  readonly source: string | null
}

/**
 * The mode the field shows. The person's choice is "This launch", unless the daemon says the author is not trusted,
 * which no choice overrides. Without a choice it is what the daemon said of this board; and before it has said (or when
 * it could not) it is the built-in default, with no source claimed.
 */
export function shownGuard(
  choice: GuardMode | null,
  guard: { readonly board: string; readonly facts: GuardFacts } | null,
  boardId: string | null,
): GuardShown {
  const facts = guard !== null && guard.board === boardId ? guard.facts : null
  if (facts !== null && facts.source === 'untrusted_author') {
    return { mode: facts.guard_mode, source: guardSourceWords(facts.source, facts.reason ?? null) }
  }
  if (choice !== null) return { mode: choice, source: guardSourceWords('launch', null) }
  if (facts !== null) return { mode: facts.guard_mode, source: guardSourceWords(facts.source, facts.reason ?? null) }
  return { mode: DEFAULT_GUARD_MODE, source: null }
}
