// What the page driver reads and does (ts-0225-sz). The driver core (`driver.ts`) works over these two small shapes
// and not over `document`, so a test can give it a tree parsed from rendered markup, and `dom.ts` gives it the page's
// own. Nothing here runs a script the caller sends: the methods are fixed (`driver.ts`).

/** One element, as the driver reads it. Its identity stays the same for as long as the element lives. */
export interface El {
  /** The tag, in lower case. */
  readonly tag: string
  attr(name: string): string | null
  /** The child nodes in order: an element, or the text between elements. */
  readonly nodes: readonly (El | string)[]
  /** What a text field, a select or a text area holds now, or null for any other element. */
  readonly value: string | null
  /** Whether a checkbox or a radio is on, or null for any other element. */
  readonly checked: boolean | null
  readonly disabled: boolean
}

export interface Box {
  x: number
  y: number
  w: number
  h: number
}

/** What the driver needs of the page around the elements. */
export interface Env {
  root(): El
  byId(id: string): El | null
  /** Whether the element is laid out and not hidden (not `display: none`, not `hidden`, not `aria-hidden`). */
  isVisible(el: El): boolean
  box(el: El): Box
  focused(): El | null
  /** Focuses the element and clicks it, as the pointer does: mouse down, mouse up, click. */
  click(el: El): void
  /** Focuses a field and sets what it holds, then tells the page the way typing does (an `input` event). */
  setValue(el: El, value: string): void
  /** Sends a key to the element, or to what has focus when it is null, and does what the key does by default. */
  key(el: El | null, key: string, mods: readonly string[]): void
  sleep(ms: number): Promise<void>
  now(): number
}

/** A node of the snapshot's tree. */
export interface SnapNode {
  /** `e<n>`, the same for the same element from one snapshot to the next. A `text` node has none. */
  ref?: string
  role: string
  name?: string
  text?: string
  value?: string
  state?: string[]
  testid?: string
  box?: Box
  children?: SnapNode[]
}

/**
 * What a call to the driver may fail with. `kind` is `no_match`, `ambiguous`, `timeout`, `not_actionable` or
 * `failed`.
 */
export class DriveFailure extends Error {
  constructor(
    readonly kind: string,
    message: string,
  ) {
    super(message)
    this.name = 'DriveFailure'
  }
}
