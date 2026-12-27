// Done since you looked (revision 29; ts-0407-vs): pure rules for marking a session that finished a turn while it was
// not on screen in a front window. The daemon stores the seen turn (last write wins) so every window agrees.

export interface SeenCheckInput {
  /** Whether the app window is not hidden/minimized (`document.visibilityState === 'visible'`). */
  readonly windowVisible: boolean
  /** Whether the app window is in front (`document.hasFocus()`). */
  readonly windowFocused: boolean
  /** Whether this session's track, output or chat is currently shown. */
  readonly onScreen: boolean
  /** The session's latest completed turn count. */
  readonly turns: number
  /** The last turn this client already wrote as seen. */
  readonly lastWrittenTurn: number
}

/** Whether the session has completed a turn that the person has not yet seen. */
export function isSessionUnseen(turns: number, seenTurn: number): boolean {
  return turns > seenTurn
}

/**
 * Returns the turn number to persist via `run.seen_set`, or `null` when nothing should be written.
 * Writes only when the window is visible, focused, and showing the session, and at most once per turn.
 */
export function nextSeenWrite(input: SeenCheckInput): number | null {
  if (!input.windowVisible || !input.windowFocused || !input.onScreen) return null
  if (input.turns <= input.lastWrittenTurn) return null
  return input.turns
}

/** The seen turn written by "Mark unread": sets it back one turn so the latest completed turn reads as unseen. */
export function markUnreadTurn(turns: number): number {
  return Math.max(0, turns - 1)
}
