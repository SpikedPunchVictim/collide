// The guard mode of a prompt run (ts-0246-ft): "Contained" or "Ask everything", and the words that say what each does
// and where the one in force came from. The daemon decides (`run.guard`); this file only names it, as `budget.ts`
// names the "Stop at $" field.
import type { GuardMode, GuardRead, GuardSource, UserFlag } from './types.ts'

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
  guard: GuardRead | null,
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

/** The heading of the block that lists the flags. */
export const FLAGS_HEADING = 'From your own Claude settings'

/**
 * The flags to list: those the daemon gave for the board shown, when it was asked about the mode the person has
 * chosen now. An answer for another mode is not the words for this one, so it shows nothing until the right one comes.
 */
export function shownFlags(
  choice: GuardMode | null,
  guard: GuardRead | null,
  boardId: string | null,
): readonly UserFlag[] {
  if (guard === null || guard.board !== boardId || guard.asked !== choice) return []
  return guard.facts.flags ?? []
}

/** A piece of a flag's sentence: plain text, or a name to show as code. */
export interface FlagPart {
  readonly code: boolean
  readonly text: string
}

/**
 * A flag's sentence in the pieces it is drawn from. The daemon puts the flag's name in backticks, as typed by the
 * person, so a name with a backtick in it is found by the whole of `name` first. A sentence that does not hold its name
 * is split on its backticks, in pairs; a backtick with no partner stays in the text. The pieces are text: the caller
 * draws them as text nodes, so nothing in a name is read as markup.
 */
export function flagParts(flag: UserFlag): readonly FlagPart[] {
  const quoted = `\`${flag.name}\``
  const at = flag.sentence.indexOf(quoted)
  if (at >= 0 && flag.name !== '') {
    return nonEmpty([
      { code: false, text: flag.sentence.slice(0, at) },
      { code: true, text: flag.name },
      { code: false, text: flag.sentence.slice(at + quoted.length) },
    ])
  }
  const pieces = flag.sentence.split('`')
  const parts: FlagPart[] = []
  for (let i = 0; i < pieces.length; i++) {
    const text = pieces[i] ?? ''
    const opens = i % 2 === 1
    const closed = i < pieces.length - 1
    if (opens && closed) parts.push({ code: true, text })
    // A backtick with no partner is part of the text, with the words after it.
    else if (opens) parts.push({ code: false, text: `\`${text}` })
    else parts.push({ code: false, text })
  }
  return nonEmpty(joinText(parts))
}

const nonEmpty = (parts: FlagPart[]): FlagPart[] => parts.filter((p) => p.text !== '')

/** Joins texts that sit side by side, so an unpaired backtick does not split a line in two. */
function joinText(parts: FlagPart[]): FlagPart[] {
  const joined: FlagPart[] = []
  for (const part of parts) {
    const last = joined.at(-1)
    if (last !== undefined && !last.code && !part.code) {
      joined[joined.length - 1] = { code: false, text: last.text + part.text }
    } else joined.push(part)
  }
  return joined
}
