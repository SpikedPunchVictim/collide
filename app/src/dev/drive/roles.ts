// The role and the accessible name of an element, as the driver reports and matches them (ts-0225-sz). This is the
// part of the ARIA rules that the app's own markup needs, not all of them: an explicit `role`, else the role the tag
// has; a name from `aria-labelledby`, `aria-label`, the label of a field, `alt`, the content of the kinds of element
// that are named by it, or `title`.
import type { Env, El } from './types.ts'

const INPUT_ROLES: Record<string, string> = {
  text: 'textbox',
  email: 'textbox',
  url: 'textbox',
  tel: 'textbox',
  password: 'textbox',
  search: 'searchbox',
  number: 'spinbutton',
  range: 'slider',
  checkbox: 'checkbox',
  radio: 'radio',
  button: 'button',
  submit: 'button',
  reset: 'button',
}

const TAG_ROLES: Record<string, string> = {
  a: 'link',
  button: 'button',
  textarea: 'textbox',
  select: 'combobox',
  h1: 'heading',
  h2: 'heading',
  h3: 'heading',
  h4: 'heading',
  h5: 'heading',
  h6: 'heading',
  ul: 'list',
  ol: 'list',
  li: 'listitem',
  nav: 'navigation',
  main: 'main',
  header: 'banner',
  footer: 'contentinfo',
  aside: 'complementary',
  img: 'img',
  table: 'table',
  tr: 'row',
  td: 'cell',
  th: 'columnheader',
  dialog: 'dialog',
  option: 'option',
  progress: 'progressbar',
}

/** Roles whose name is their content. */
const NAMED_BY_CONTENT = new Set([
  'button',
  'link',
  'heading',
  'tab',
  'menuitem',
  'menuitemcheckbox',
  'menuitemradio',
  'option',
  'treeitem',
  'cell',
  'columnheader',
  'row',
  'listitem',
  'tooltip',
  'checkbox',
  'radio',
  'switch',
])

const SKIPPED = new Set(['script', 'style', 'template', 'noscript', 'head', 'meta', 'link', 'title'])

export const isSkipped = (el: El) => SKIPPED.has(el.tag)

/** The role of the element: the one it declares, the one its tag has, or `generic`. `a` without `href` is generic. */
export function roleOf(el: El): string {
  const declared = el.attr('role')?.trim().split(/\s+/)[0]
  if (declared) return declared
  if (el.tag === 'input') return INPUT_ROLES[el.attr('type') ?? 'text'] ?? 'textbox'
  if (el.tag === 'a' && el.attr('href') === null) return 'generic'
  // A section or a form is a landmark only when it has a name.
  const named = el.attr('aria-label') !== null || el.attr('aria-labelledby') !== null
  if (named && el.tag === 'section') return 'region'
  if (named && el.tag === 'form') return 'form'
  return TAG_ROLES[el.tag] ?? 'generic'
}

export const squash = (text: string) => text.replace(/\s+/g, ' ').trim()

/** The text under the element that a person can see: hidden elements and scripts add none. */
export function textOf(el: El, env: Env): string {
  const parts = el.nodes.map((node) => {
    if (typeof node === 'string') return node
    if (isSkipped(node) || !env.isVisible(node)) return ''
    return ` ${textOf(node, env)} `
  })
  return squash(parts.join(''))
}

/** The label that names a field: a `label` around it, or one whose `for` is its id. */
function labelOf(el: El, env: Env): string {
  const id = el.attr('id')
  const found: El[] = []
  const walk = (at: El) => {
    for (const node of at.nodes) {
      if (typeof node === 'string') continue
      const wraps = node.tag === 'label' && contains(node, el)
      const forIt = node.tag === 'label' && id !== null && node.attr('for') === id
      if (wraps || forIt) found.push(node)
      walk(node)
    }
  }
  walk(env.root())
  return squash(found.map((label) => textOfWithout(label, el, env)).join(' '))
}

const contains = (parent: El, child: El): boolean =>
  parent.nodes.some((node) => typeof node !== 'string' && (node === child || contains(node, child)))

/** The text of `el` without what is under `skip`: a label's own text, not the field inside it. */
function textOfWithout(el: El, skip: El, env: Env): string {
  const parts = el.nodes.map((node) => {
    if (typeof node === 'string') return node
    if (node === skip || isSkipped(node) || !env.isVisible(node)) return ''
    return ` ${textOfWithout(node, skip, env)} `
  })
  return squash(parts.join(''))
}

/** The accessible name, and whether it is the content that gave it (the snapshot then leaves the text out). */
export function nameOf(el: El, role: string, env: Env): { name: string; fromContent: boolean } {
  const by = el.attr('aria-labelledby')
  if (by !== null) {
    const named = squash(
      by
        .split(/\s+/)
        .map((id) => env.byId(id))
        .map((target) => (target === null ? '' : textOf(target, env)))
        .join(' '),
    )
    if (named !== '') return { name: named, fromContent: false }
  }
  const label = squash(el.attr('aria-label') ?? '')
  if (label !== '') return { name: label, fromContent: false }
  if (['input', 'textarea', 'select'].includes(el.tag)) {
    const type = el.attr('type') ?? 'text'
    if (el.tag === 'input' && ['button', 'submit', 'reset'].includes(type)) {
      return { name: squash(el.attr('value') ?? type), fromContent: false }
    }
    const labelled = labelOf(el, env)
    if (labelled !== '') return { name: labelled, fromContent: false }
    const hint = squash(el.attr('placeholder') ?? '')
    if (hint !== '') return { name: hint, fromContent: false }
  }
  const alt = squash(el.attr('alt') ?? '')
  if (alt !== '') return { name: alt, fromContent: false }
  if (NAMED_BY_CONTENT.has(role)) {
    const content = textOf(el, env)
    if (content !== '') return { name: content, fromContent: true }
  }
  return { name: squash(el.attr('title') ?? ''), fromContent: false }
}

/** The states the snapshot lists, as words. */
export function stateOf(el: El, env: Env): string[] {
  const states: string[] = []
  const flag = (name: string, word: string) => {
    if (el.attr(name) === 'true') states.push(word)
  }
  if (el.disabled || el.attr('aria-disabled') === 'true') states.push('disabled')
  if (el.checked === true || el.attr('aria-checked') === 'true') states.push('checked')
  flag('aria-expanded', 'expanded')
  flag('aria-selected', 'selected')
  flag('aria-pressed', 'pressed')
  flag('aria-invalid', 'invalid')
  flag('aria-busy', 'busy')
  if (el.attr('aria-current') !== null && el.attr('aria-current') !== 'false') states.push('current')
  if (el.attr('required') !== null || el.attr('aria-required') === 'true') states.push('required')
  if (env.focused() === el) states.push('focused')
  return states
}
