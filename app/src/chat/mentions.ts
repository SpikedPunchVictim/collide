// Mentioning a task, run, or file in the shared chat with `@` (ts-0549-mn): decides when the list opens, narrows it as
// the person types, tracks inserted mention spans through edits, and resolves picked names to ids or paths on send.

export type MentionKind = 'task' | 'run' | 'file'

/** One task, run, or file the person can mention with `@`. */
export interface MentionItem {
  readonly kind: MentionKind
  /** What the agent receives: a task id, run id, or file path. */
  readonly ref: string
  /** What the person sees in the list and the sent message. */
  readonly name: string
  /** Optional secondary text in the list (such as a directory path or status). */
  readonly detail?: string
}

/** A mention inserted into the draft at `[start, end)`. */
export interface MentionSpan {
  readonly start: number
  readonly end: number
  readonly item: MentionItem
}

/** An active `@` trigger around the caret. */
export interface MentionQuery {
  /** Index of the `@` character. */
  readonly start: number
  /** Caret offset at the end of the typed query. */
  readonly end: number
  /** Text after `@` up to the caret. */
  readonly query: string
}

/** One piece of a sent message body, keeping picked mentions clickable by name. */
export type MessageSegment =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'mention'; readonly mention: MentionItem }

/** The resolved draft body ready to send to the agent and draw in the chat. */
export interface ResolvedMentions {
  /** Text sent to the agent, with each picked mention replaced by its `ref`. */
  readonly text: string
  /** Segments for displaying picked mentions by name; `undefined` when none are picked. */
  readonly segments: readonly MessageSegment[] | undefined
  /** The picked mentions present in the sent text, in order. */
  readonly mentions: readonly MentionItem[]
}

const BEFORE_AT_OK = /[\s([{"'“‘]/
const KIND_ORDER: Record<MentionKind, number> = { task: 0, run: 1, file: 2 }

/** The display token inserted into the draft for a mention item. */
export const mentionToken = (item: MentionItem): string => `@${item.name}`

/**
 * Finds the active `@` query ending at `caret`, or `null` when the list should stay closed (such as inside a word or
 * email address, inside a selection, or inside an already-picked mention).
 */
export function findMentionQuery(
  text: string,
  caret: number,
  spans: readonly MentionSpan[] = [],
): MentionQuery | null {
  if (caret <= 0 || caret > text.length) return null
  if (spans.some((span) => span.start < caret && caret <= span.end)) return null
  let index = caret - 1
  while (index >= 0) {
    const ch = text[index]!
    if (ch === '@') {
      if (index > 0 && !BEFORE_AT_OK.test(text[index - 1]!)) return null
      if (spans.some((span) => index >= span.start && index < span.end)) return null
      return { start: index, end: caret, query: text.slice(index + 1, caret) }
    }
    if (/\s/.test(ch)) return null
    index -= 1
  }
  return null
}

function matchRank(item: MentionItem, needle: string): number | null {
  const name = item.name.toLowerCase()
  const ref = item.ref.toLowerCase()
  const detail = item.detail?.toLowerCase() ?? ''
  if (name === needle || ref === needle) return 0
  if (name.startsWith(needle) || ref.startsWith(needle)) return 1
  const wordHit =
    name.split(/[\s\-_/.]+/).some((part) => part.startsWith(needle)) ||
    ref.split(/[\s\-_/.]+/).some((part) => part.startsWith(needle))
  if (wordHit) return 2
  if (name.includes(needle) || ref.includes(needle)) return 3
  if (detail !== '' && detail.includes(needle)) return 4
  return null
}

/**
 * Narrows `items` to those matching `query`, ordered by match quality then kind (tasks, runs, files). An empty query
 * returns all items ordered by kind.
 */
export function filterMentions(
  items: readonly MentionItem[],
  query: string,
  limit?: number,
): MentionItem[] {
  const needle = query.trim().toLowerCase()
  if (needle === '') {
    const ordered = [...items].sort((a, b) => KIND_ORDER[a.kind] - KIND_ORDER[b.kind])
    return limit === undefined ? ordered : ordered.slice(0, limit)
  }
  const ranked: Array<{ item: MentionItem; rank: number; index: number }> = []
  for (let index = 0; index < items.length; index += 1) {
    const item = items[index]!
    const rank = matchRank(item, needle)
    if (rank !== null) ranked.push({ item, rank, index })
  }
  ranked.sort(
    (a, b) => a.rank - b.rank || KIND_ORDER[a.item.kind] - KIND_ORDER[b.item.kind] || a.index - b.index,
  )
  const result = ranked.map((entry) => entry.item)
  return limit === undefined ? result : result.slice(0, limit)
}

/** Replaces the active `@query` with the chosen item's display token and a trailing space, keeping spans aligned. */
export function applyMention(
  draft: string,
  query: MentionQuery,
  item: MentionItem,
  spans: readonly MentionSpan[],
): { readonly draft: string; readonly caret: number; readonly spans: MentionSpan[] } {
  const token = mentionToken(item)
  const needsSpace = query.end >= draft.length || !/\s/.test(draft[query.end]!)
  const inserted = needsSpace ? `${token} ` : token
  const nextDraft = `${draft.slice(0, query.start)}${inserted}${draft.slice(query.end)}`
  const delta = inserted.length - (query.end - query.start)
  const nextSpans: MentionSpan[] = []
  for (const span of spans) {
    if (span.end <= query.start) {
      nextSpans.push(span)
    } else if (span.start >= query.end) {
      nextSpans.push({ ...span, start: span.start + delta, end: span.end + delta })
    }
  }
  nextSpans.push({ start: query.start, end: query.start + token.length, item })
  nextSpans.sort((a, b) => a.start - b.start)
  return { draft: nextDraft, caret: query.start + inserted.length, spans: nextSpans }
}

/** Updates mention spans after a text change, dropping any span whose text was edited. */
export function adjustMentionSpans(
  prev: string,
  next: string,
  spans: readonly MentionSpan[],
): MentionSpan[] {
  if (spans.length === 0 || prev === next) return [...spans]
  let prefix = 0
  const maxCommon = Math.min(prev.length, next.length)
  while (prefix < maxCommon && prev[prefix] === next[prefix]) prefix += 1
  // Measure the shared suffix independently of `prefix` so inserting `@`-prefixed text before a mention shifts it.
  let suffix = 0
  while (suffix < maxCommon && prev[prev.length - 1 - suffix] === next[next.length - 1 - suffix]) {
    suffix += 1
  }
  const editEnd = prev.length - suffix
  const delta = next.length - prev.length
  const kept: MentionSpan[] = []
  for (const span of spans) {
    if (span.end <= prefix && next.slice(span.start, span.end) === mentionToken(span.item)) {
      kept.push(span)
    } else if (span.start >= editEnd && span.start + delta >= 0) {
      const shifted = { ...span, start: span.start + delta, end: span.end + delta }
      const last = kept.at(-1)
      if (
        (last === undefined || shifted.start >= last.end) &&
        next.slice(shifted.start, shifted.end) === mentionToken(shifted.item)
      ) {
        kept.push(shifted)
      }
    }
  }
  return kept
}

/** Replaces picked mentions in the trimmed draft body with each item's `ref`, returning segments for display by name. */
export function resolveMentions(rawDraft: string, spans: readonly MentionSpan[]): ResolvedMentions {
  const body = rawDraft.trim()
  if (spans.length === 0 || body === '') {
    return { text: body, segments: undefined, mentions: [] }
  }
  const leading = rawDraft.length - rawDraft.trimStart().length
  const sorted = [...spans]
    .filter(
      (span) =>
        span.start >= leading &&
        span.end <= leading + body.length &&
        rawDraft.slice(span.start, span.end) === mentionToken(span.item),
    )
    .sort((a, b) => a.start - b.start)
  if (sorted.length === 0) {
    return { text: body, segments: undefined, mentions: [] }
  }
  const segments: MessageSegment[] = []
  const mentions: MentionItem[] = []
  let text = ''
  let cursor = 0
  for (const span of sorted) {
    const start = span.start - leading
    const end = span.end - leading
    if (start < cursor) continue
    if (start > cursor) {
      const plain = body.slice(cursor, start)
      text += plain
      segments.push({ kind: 'text', text: plain })
    }
    text += span.item.ref
    segments.push({ kind: 'mention', mention: span.item })
    mentions.push(span.item)
    cursor = end
  }
  if (cursor < body.length) {
    const tail = body.slice(cursor)
    text += tail
    segments.push({ kind: 'text', text: tail })
  }
  return { text, segments, mentions }
}
