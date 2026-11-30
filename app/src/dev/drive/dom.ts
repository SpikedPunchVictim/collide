// The driver's view of the page itself (ts-0225-sz): the elements of `document` as the driver's `El`, and the few
// things the driver does to them. A click is the pointer's events on the element, a key is the keyboard events with
// the default action of Enter and Space, and typing sets the value the way the platform does and says so with an
// `input` event, which is what React listens to. These are events of the page. No key or mouse event of the system is
// sent, and the window need not be in front.
import { type Box, type El, type Env, DriveFailure } from './types.ts'

const wrappers = new WeakMap<Element, El>()
const elements = new WeakMap<El, Element>()

function wrap(node: Element): El {
  let el = wrappers.get(node)
  if (el === undefined) {
    const made: El = {
      tag: node.tagName.toLowerCase(),
      attr: (name) => node.getAttribute(name),
      get nodes() {
        return Array.from(node.childNodes).flatMap((child): (El | string)[] => {
          if (child.nodeType === Node.ELEMENT_NODE) return [wrap(child as Element)]
          return child.nodeType === Node.TEXT_NODE ? [child.textContent ?? ''] : []
        })
      },
      get value() {
        const field = node as HTMLInputElement
        const holds =
          node instanceof HTMLInputElement || node instanceof HTMLTextAreaElement || node instanceof HTMLSelectElement
        return holds ? field.value : null
      },
      get checked() {
        const toggle = node instanceof HTMLInputElement && (node.type === 'checkbox' || node.type === 'radio')
        return toggle ? node.checked : null
      },
      get disabled() {
        return (node as HTMLButtonElement).disabled === true
      },
    }
    wrappers.set(node, made)
    elements.set(made, node)
    el = made
  }
  return el
}

const nodeOf = (el: El): HTMLElement => elements.get(el) as HTMLElement

const CODES: Record<string, string> = {
  Enter: 'Enter',
  Escape: 'Escape',
  Tab: 'Tab',
  ' ': 'Space',
  Backspace: 'Backspace',
}

function mouse(type: string, target: HTMLElement, x: number, y: number) {
  const init = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, button: 0, view: window }
  const pointer = type === 'click' ? type : `pointer${type.slice('mouse'.length)}`
  if (type !== 'click') {
    target.dispatchEvent(new PointerEvent(pointer, { ...init, pointerType: 'mouse', isPrimary: true }))
  }
  target.dispatchEvent(new MouseEvent(type, init))
}

/**
 * Moves focus to `node`. A window that is in the background fires no `blur` or `focusout` on the element that had
 * focus, so a field that saves on blur would not save. When the browser fired none, they are sent here, as a window
 * with focus would have: `blur`, then `focusout`, which bubbles. When it fired them, nothing is sent twice.
 */
function moveFocus(node: HTMLElement) {
  const from = document.activeElement
  let blurred = false
  const saw = () => {
    blurred = true
  }
  from?.addEventListener('blur', saw)
  node.focus({ preventScroll: true })
  from?.removeEventListener('blur', saw)
  const bare = from === null || from === document.body || from === document.documentElement
  if (bare || from === node || blurred || document.activeElement !== node) return
  const init = { composed: true, relatedTarget: node, view: window }
  from.dispatchEvent(new FocusEvent('blur', init))
  from.dispatchEvent(new FocusEvent('focusout', { ...init, bubbles: true }))
}

export const domEnv: Env = {
  root: () => wrap(document.body),
  byId: (id) => {
    const found = document.getElementById(id)
    return found === null ? null : wrap(found)
  },
  isVisible: (el) => {
    const node = nodeOf(el)
    if (node.hidden || node.getAttribute('aria-hidden') === 'true' || node.hasAttribute('inert')) return false
    const style = getComputedStyle(node)
    return style.display !== 'none' && style.visibility !== 'hidden'
  },
  box: (el): Box => {
    const rect = nodeOf(el).getBoundingClientRect()
    return { x: Math.round(rect.x), y: Math.round(rect.y), w: Math.round(rect.width), h: Math.round(rect.height) }
  },
  focused: () => {
    const active = document.activeElement
    return active === null || active === document.body || active === document.documentElement ? null : wrap(active)
  },
  click: (el) => {
    const node = nodeOf(el)
    node.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    const rect = node.getBoundingClientRect()
    const x = rect.x + rect.width / 2
    const y = rect.y + rect.height / 2
    const top = document.elementFromPoint(x, y)
    if (top !== null && top !== node && !node.contains(top) && !top.contains(node)) {
      throw new DriveFailure('not_actionable', `the element is covered by <${top.tagName.toLowerCase()}> at its centre`)
    }
    moveFocus(node)
    mouse('mousedown', node, x, y)
    mouse('mouseup', node, x, y)
    node.click()
  },
  setValue: (el, value) => {
    const node = nodeOf(el) as HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement
    node.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    moveFocus(node)
    // React keeps its own record of a field's value and ignores a plain assignment: the setter of the prototype is
    // the one it does not wrap.
    const proto = Object.getPrototypeOf(node) as object
    const set = Object.getOwnPropertyDescriptor(proto, 'value')?.set
    if (set === undefined) throw new DriveFailure('not_actionable', 'the element has no value to set')
    set.call(node, value)
    node.dispatchEvent(new Event('input', { bubbles: true }))
    if (node instanceof HTMLSelectElement) node.dispatchEvent(new Event('change', { bubbles: true }))
  },
  key: (el, key, mods) => {
    const node = el === null ? ((document.activeElement as HTMLElement | null) ?? document.body) : nodeOf(el)
    if (el !== null) moveFocus(node)
    const init = {
      key,
      code: CODES[key] ?? (key.length === 1 ? `Key${key.toUpperCase()}` : key),
      bubbles: true,
      cancelable: true,
      composed: true,
      shiftKey: mods.includes('Shift'),
      ctrlKey: mods.includes('Control'),
      altKey: mods.includes('Alt'),
      metaKey: mods.includes('Meta'),
    }
    const down = new KeyboardEvent('keydown', init)
    node.dispatchEvent(down)
    if (!down.defaultPrevented && mods.length === 0) {
      const form = node instanceof HTMLInputElement ? node.form : null
      const presses = node instanceof HTMLButtonElement || node.getAttribute('role') === 'button'
      const kind = (node as HTMLInputElement).type
      const link = node instanceof HTMLAnchorElement && key === 'Enter'
      if (key === 'Enter' && form !== null && !['checkbox', 'radio', 'button'].includes(kind)) {
        form.requestSubmit()
      } else if ((key === 'Enter' || key === ' ') && (presses || link)) {
        node.click()
      }
    }
    node.dispatchEvent(new KeyboardEvent('keyup', init))
  },
  sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
  now: () => Date.now(),
}
