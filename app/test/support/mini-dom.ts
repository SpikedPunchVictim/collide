// A small tree of elements read from rendered markup, for the page driver's tests (ts-0225-sz). The app has no DOM
// library (its component tests render to a string), so this reads that string into the driver's own element shape
// (`src/dev/drive/types.ts`) and acts as a page: it records what the driver does and lets a test change what a field
// holds. Real DOM behavior (layout, focus, React's events) is the Playwright spec's (`browser/drive.spec.ts`).
import type { Box, El, Env } from '../../src/dev/drive/types.ts'

const VOID = new Set(['input', 'br', 'img', 'hr', 'meta', 'link'])
const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", '#x27': "'", '#39': "'" }

const decode = (text: string) => text.replace(/&(#?\w+);/g, (whole, name: string) => ENTITIES[name] ?? whole)

export class MiniEl implements El {
  nodes: (MiniEl | string)[] = []
  held: string | null = null
  on: boolean | null = null
  parent: MiniEl | null = null
  constructor(
    readonly tag: string,
    readonly attrs: Record<string, string>,
  ) {}
  attr(name: string) {
    return this.attrs[name] ?? null
  }
  get value() {
    if (this.held !== null) return this.held
    return ['input', 'textarea', 'select'].includes(this.tag) ? (this.attrs.value ?? '') : null
  }
  get checked() {
    if (this.on !== null) return this.on
    const toggle = this.tag === 'input' && ['checkbox', 'radio'].includes(this.attrs.type ?? '')
    return toggle ? 'checked' in this.attrs : null
  }
  get disabled() {
    return 'disabled' in this.attrs
  }
}

/** Reads markup into elements. It reads what React renders: lower-case tags, quoted attributes, no comments. */
export function parse(html: string): MiniEl {
  const root = new MiniEl('root', {})
  let at = root
  const token = /<!--[\s\S]*?-->|<\/(\w+)\s*>|<(\w+)((?:\s+[^\s=>/]+(?:="[^"]*")?)*)\s*(\/?)>|([^<]+)/g
  for (const match of html.matchAll(token)) {
    const [, closing, opening, rawAttrs, selfClosed, text] = match
    if (text !== undefined) {
      at.nodes.push(decode(text))
    } else if (closing !== undefined) {
      at = at.parent ?? root
    } else if (opening !== undefined) {
      const attrs: Record<string, string> = {}
      for (const pair of (rawAttrs ?? '').matchAll(/([^\s=>/]+)(?:="([^"]*)")?/g)) {
        attrs[pair[1]!] = decode(pair[2] ?? '')
      }
      const el = new MiniEl(opening, attrs)
      el.parent = at
      at.nodes.push(el)
      if (!VOID.has(opening) && selfClosed !== '/') at = el
    }
  }
  return root
}

const all = (el: MiniEl): MiniEl[] => [el, ...el.nodes.flatMap((node) => (typeof node === 'string' ? [] : all(node)))]

export interface Event {
  type: 'click' | 'value' | 'key'
  /** The element's id, its test id or its tag, whichever it has first. */
  on: string
  detail?: string
}

/** A page over a parsed tree. `events` is what the driver did to it, in order. */
export function pagePlay(html: string, options: { hidden?: (el: MiniEl) => boolean } = {}) {
  const top = parse(html)
  const events: Event[] = []
  const elements = all(top)
  let focus: MiniEl | null = null
  const label = (el: MiniEl) => el.attrs.id ?? el.attrs['data-testid'] ?? el.tag
  const hiddenBy = (el: MiniEl): boolean =>
    el.attrs.hidden !== undefined ||
    el.attrs['aria-hidden'] === 'true' ||
    (options.hidden?.(el) ?? false) ||
    (el.parent !== null && hiddenBy(el.parent))
  const env: Env = {
    root: () => top,
    byId: (id) => elements.find((el) => el.attrs.id === id) ?? null,
    isVisible: (el) => !hiddenBy(el as MiniEl),
    box: (el): Box => ({ x: 0, y: elements.indexOf(el as MiniEl) * 10, w: 100, h: 10 }),
    focused: () => focus,
    click: (el) => {
      focus = el as MiniEl
      events.push({ type: 'click', on: label(el as MiniEl) })
    },
    setValue: (el, value) => {
      focus = el as MiniEl
      ;(el as MiniEl).held = value
      events.push({ type: 'value', on: label(el as MiniEl), detail: value })
    },
    key: (el, key, mods) => {
      events.push({ type: 'key', on: el === null ? 'focus' : label(el as MiniEl), detail: [...mods, key].join('+') })
    },
    sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
    now: () => Date.now(),
  }
  return {
    env,
    top,
    events,
    /** Changes the tree the way a page does, after a delay: it takes `change` and runs it. */
    later: (ms: number, change: () => void) => void setTimeout(change, ms),
    find: (id: string) => elements.find((el) => el.attrs.id === id || el.attrs['data-testid'] === id)!,
    focusedLabel: () => (focus === null ? null : label(focus)),
  }
}
