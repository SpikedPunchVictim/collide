// PR-style inline diff comments for Queue Review items (ts-0326-ak): anchors comments to file path + line/hunk,
// preserves drafts across tab switches per Queue item id, and compiles them into one structured re-prompt.
import type { DiffLine } from '../drawer/diff.ts'

export interface DiffComment {
  readonly id: string
  readonly path: string
  /** Target line number in the new file, or null for removed/hunk lines. */
  readonly line: number | null
  readonly lineIndex: number
  readonly lineKind: DiffLine['kind']
  readonly snippet: string
  readonly body: string
}

export interface NewDiffComment {
  readonly path: string
  readonly line: number | null
  readonly lineIndex: number
  readonly lineKind: DiffLine['kind']
  readonly snippet: string
  readonly body: string
}

let nextCommentSeq = 1

export function addDiffComment(
  list: readonly DiffComment[],
  draft: NewDiffComment,
): readonly DiffComment[] {
  const body = draft.body.trim()
  if (body === '') return list
  const entry: DiffComment = {
    id: `c-${nextCommentSeq++}`,
    path: draft.path,
    line: draft.line,
    lineIndex: draft.lineIndex,
    lineKind: draft.lineKind,
    snippet: draft.snippet.trim(),
    body,
  }
  return [...list, entry]
}

export function editDiffComment(
  list: readonly DiffComment[],
  id: string,
  body: string,
): readonly DiffComment[] {
  const trimmed = body.trim()
  if (trimmed === '') return list.filter((c) => c.id !== id)
  return list.map((c) => (c.id === id ? { ...c, body: trimmed } : c))
}

export function deleteDiffComment(
  list: readonly DiffComment[],
  id: string,
): readonly DiffComment[] {
  return list.filter((c) => c.id !== id)
}

/** In-memory draft store keyed by Queue item id so comments survive tab switches before submit/discard. */
const drafts = new Map<string, readonly DiffComment[]>()

export function readDraftComments(itemId: string): readonly DiffComment[] {
  return drafts.get(itemId) ?? []
}

export function writeDraftComments(itemId: string, list: readonly DiffComment[]): void {
  if (list.length === 0) drafts.delete(itemId)
  else drafts.set(itemId, list)
}

export function clearDraftComments(itemId: string): void {
  drafts.delete(itemId)
}

/**
 * Formats anchored inline diff comments plus an optional general note into one clear structured re-prompt.
 * With zero inline comments, returns `generalNote.trim()` unchanged so plain re-prompts keep their exact shape.
 */
export function formatStructuredReprompt(
  comments: readonly DiffComment[],
  generalNote: string,
): string {
  const note = generalNote.trim()
  if (comments.length === 0) return note

  // Group comments by file path while preserving insertion order.
  const byFile = new Map<string, DiffComment[]>()
  for (const comment of comments) {
    const bucket = byFile.get(comment.path) ?? []
    bucket.push(comment)
    byFile.set(comment.path, bucket)
  }

  const sections: string[] = ['## Review Comments']
  for (const [path, fileComments] of byFile) {
    sections.push(`\n### \`${path}\``)
    for (const c of fileComments) {
      const anchor = c.line !== null ? `Line ${c.line}` : c.lineKind === 'hunk' ? 'Hunk' : 'Removed line'
      const codePart = c.snippet === '' ? '' : ` (\`${c.snippet.slice(0, 80)}\`)`
      sections.push(`- **${anchor}**${codePart}: ${c.body}`)
    }
  }

  if (note !== '') {
    sections.push(`\n## Additional Notes\n${note}`)
  }
  return sections.join('\n')
}
