// The paging of `query` (ts-0207-en; 0.11 "A page fits under the output cap", R5): the size of a page, the cut of a
// body and the cursor. They are plain functions over text, so a test needs no window.
//
// A page is sized by an estimate, not a tokenizer: the UTF-8 bytes divided by three, a cautious count for English and
// JSON (no new dependency). A page ends before its estimate reaches `PAGE_TOKENS`, which leaves the MCP output cap
// (25,000 tokens by default, 0.3) room even when the real count is higher.
import type { Filters } from '../filters/model.ts'
import type { TracksFilter } from './state.ts'

/** A page ends before its estimated size reaches this many tokens. */
export const PAGE_TOKENS = 20_000
/** A body is returned only for this many ids at most, and is cut at this many bytes. */
export const MAX_BODY_IDS = 20
export const BODY_BYTES = 2048

const encoder = new TextEncoder()
export const byteLength = (text: string): number => encoder.encode(text).length

/** The estimated tokens of a page's text: its UTF-8 bytes divided by three. */
export const estimateTokens = (text: string): number => byteLength(text) / 3

/** A body cut at `BODY_BYTES` of UTF-8, never inside a letter, with its full size in bytes. */
export function cutBody(body: string): { readonly text: string; readonly bytes: number; readonly cut: boolean } {
  const all = encoder.encode(body)
  if (all.length <= BODY_BYTES) return { text: body, bytes: all.length, cut: false }
  let end = BODY_BYTES
  // A byte that starts 10 in binary continues a letter, so the cut moves back to the letter's start.
  while (end > 0 && ((all[end] ?? 0) & 0xc0) === 0x80) end -= 1
  return { text: new TextDecoder().decode(all.slice(0, end)), bytes: all.length, cut: true }
}

/** The filter as text that is the same for the same choices: a group's values in order, whatever the agent's order. */
function canonical(filter: Filters | TracksFilter): string {
  const sorted = Object.entries(filter)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([name, value]) => [name, Array.isArray(value) ? [...value].sort() : value])
  return JSON.stringify(sorted)
}

/** A 32-bit FNV-1a hash as 8 hex digits. It tells one filter from another; it is no secret. */
function hashOf(text: string): string {
  let hash = 0x811c9dc5
  for (const byte of encoder.encode(text)) hash = Math.imul(hash ^ byte, 0x01000193) >>> 0
  return hash.toString(16).padStart(8, '0')
}

/** The cursor after `lastId`: opaque to the agent, and made of the filter's hash and that id. */
export function cursorOf(filter: Filters | TracksFilter, lastId: string): string {
  const binary = String.fromCharCode(...encoder.encode(`${hashOf(canonical(filter))}|${lastId}`))
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

const RESTART = 'call query again without a cursor'

/** The row a cursor goes on after, or the words for a cursor that is another filter's or is not one `query` gave. */
export function readCursor(
  cursor: string,
  filter: Filters | TracksFilter,
): { readonly ok: true; readonly after: string } | { readonly ok: false; readonly message: string } {
  const garbled = { ok: false, message: `the cursor is not one that query gave; ${RESTART}` } as const
  let made: string
  try {
    const binary = atob(cursor.replace(/-/g, '+').replace(/_/g, '/'))
    made = new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(binary, (letter) => letter.charCodeAt(0)))
  } catch {
    return garbled
  }
  const [, hash, after] = /^([0-9a-f]{8})\|(.+)$/s.exec(made) ?? []
  if (hash === undefined || after === undefined) return garbled
  if (hash !== hashOf(canonical(filter))) {
    return { ok: false, message: `the cursor is from a different filter; ${RESTART}` }
  }
  return { ok: true, after }
}

/** The words for a cursor whose row is no longer among the rows the filter shows. */
export const STALE_CURSOR = `the cursor is stale, its task is no longer there; ${RESTART}`
