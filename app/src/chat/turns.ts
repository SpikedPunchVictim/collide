// What a conversation with an agent is to the chat (ts-0545-ch), and which of the person's messages the arrows go to.
// It names no page and no vendor's agent.

/** What the agent did for one reply. */
export interface ChatWork {
  readonly ms?: number
  readonly costUsd?: number
  /** Each step in words, in order. */
  readonly steps: readonly string[]
}

/** One message of the person and the agent's reply to it. */
export interface ChatTurn {
  readonly id: string
  /** The person's words; `null` for a reply that no message asked for. */
  readonly mine: string | null
  /** When the person sent it, in words. */
  readonly at?: string
  /** The reply, as Markdown; `null` while the agent works. */
  readonly reply: string | null
  readonly work?: ChatWork
}

/** Where the conversation is scrolled to, in pixels. */
export interface ChatPlace {
  /** The top of each of the person's messages. */
  readonly tops: readonly number[]
  readonly scrollTop: number
  /** The conversation is at its end. */
  readonly end: boolean
  /** The message an arrow went to, until the person scrolls. */
  readonly at: number | null
}

/** What the arrows say and do: `up` and `down` are a message's index, `down` the count of them for the end. */
export interface ChatHops {
  /** The message in view, from 1. */
  readonly now: number
  readonly count: number
  readonly up: number | null
  readonly down: number | null
}

/** A message this close to the top edge is the one in view, not one above it. */
const EDGE = 4

export function hopsOf({ tops, scrollTop, end, at }: ChatPlace): ChatHops {
  const count = tops.length
  const onOne = at !== null && at < count
  const above = end ? count : tops.filter((top) => top < scrollTop - EDGE).length
  const up = onOne ? at - 1 : above - 1
  const down = onOne ? at + 1 : end ? count : above
  return {
    now: onOne ? at + 1 : Math.max(1, above),
    count,
    up: up >= 0 ? up : null,
    down: down < count || !end ? Math.min(down, count) : null,
  }
}

/** The person's messages in the order they were sent. */
export function myMessagesOf(turns: readonly ChatTurn[]): string[] {
  return turns.flatMap((turn) => (turn.mine === null ? [] : [turn.mine]))
}

/** Where Up or Down in the message box goes in earlier messages (ts-0550-eb), or `null` when it stays put. */
export function recallOf({
  messages,
  at,
  key,
}: {
  readonly messages: readonly string[]
  /** The message currently brought back, or `null` in the empty box. */
  readonly at: number | null
  readonly key: 'up' | 'down'
}): { readonly at: number | null; readonly text: string } | null {
  if (messages.length === 0) return null
  if (key === 'up') {
    const next = at === null ? messages.length - 1 : Math.min(at - 1, messages.length - 1)
    if (next < 0) return null
    return { at: next, text: messages[next]! }
  }
  if (at === null) return null
  const next = at + 1
  if (next >= messages.length) return { at: null, text: '' }
  return { at: next, text: messages[next]! }
}
