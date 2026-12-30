// Folding a long paste into a chip in the chat (ts-0547-lp), so a log does not bury the words around it.
import { countOf } from '@/lib/format.ts'

/** A paste with at least this many lines is folded into a chip. */
export const FOLD_LINES = 10

/** One long paste folded into a chip. */
export interface FoldedPaste {
  readonly id: string
  /** The full pasted text, with line endings normalized to `\n`. */
  readonly text: string
  readonly lines: number
}

/** How a sent message was composed when it included folded paste chips. */
export interface SentPasteParts {
  /** The typed words around the folded pastes, trimmed. */
  readonly body: string
  readonly pastes: readonly FoldedPaste[]
}

/** Normalizes `\r\n` and `\r` line endings to `\n`. */
export const normalizeLines = (text: string): string => text.replace(/\r\n?/g, '\n')

/** Counts lines in pasted text, dropping one trailing newline so a copied block matches its line count. */
export function lineCount(text: string): number {
  const normalized = normalizeLines(text)
  if (normalized === '') return 0
  const trimmed = normalized.endsWith('\n') ? normalized.slice(0, -1) : normalized
  return trimmed.split('\n').length
}

/** True when a paste is long enough to fold into a chip. */
export const shouldFoldPaste = (text: string): boolean => text.trim() !== '' && lineCount(text) >= FOLD_LINES

/** The chip label, such as `Pasted 240 lines` or `Pasted 1,240 lines`. */
export const pasteLabel = (lines: number): string => `Pasted ${countOf(lines, 'line')}`

/** Joins a pasted block before surrounding text while keeping the pasted text verbatim. */
export function joinPasteText(pasteText: string, rest: string): string {
  if (pasteText === '') return rest
  if (rest === '') return pasteText
  const gap = pasteText.endsWith('\n') ? '\n' : '\n\n'
  return `${pasteText}${gap}${rest}`
}

/** Turns a folded paste back into plain text in the draft. */
export const unfoldPaste = (draft: string, paste: FoldedPaste): string => joinPasteText(paste.text, draft)

/** Builds the full message sent to the agent and its chip breakdown. */
export function buildMessage(
  draft: string,
  pastes: readonly FoldedPaste[],
): { readonly full: string } & SentPasteParts {
  const body = draft.trim()
  const pasted = pastes.reduce((acc, paste) => joinPasteText(acc, paste.text), '')
  const full = joinPasteText(pasted, body)
  return { full, body, pastes }
}
