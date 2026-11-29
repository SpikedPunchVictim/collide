// The page driver's methods (ts-0225-sz): what `drive.snapshot`, `drive.click`, `drive.type`, `drive.key`,
// `drive.wait_for` and `drive.console` do in the page. The methods are fixed. A name that is not one of them fails and
// runs nothing: there is no `eval`, and no param is read as code.
import { isSkipped, nameOf, roleOf, squash, stateOf, textOf } from './roles.ts'
import { type El, type Env, DriveFailure, type SnapNode } from './types.ts'

/** How often `wait_for` looks again, in milliseconds. */
const POLL_MS = 50

/** What `drive.console` gives: the last lines of the console, and the errors since the last call. */
export interface ConsoleTake {
  lines: string[]
  errors: string[]
}

export interface DriverOptions {
  console?: () => ConsoleTake
}

type Params = Record<string, unknown>

const asText = (value: unknown): string | undefined => (typeof value === 'string' ? value : undefined)
const fold = (text: string) => squash(text).toLowerCase()

/** The visible elements in document order. A hidden element takes its subtree with it. */
function visibleElements(env: Env): El[] {
  const found: El[] = []
  const walk = (at: El) => {
    for (const node of at.nodes) {
      if (typeof node === 'string' || isSkipped(node) || !env.isVisible(node)) continue
      found.push(node)
      walk(node)
    }
  }
  walk(env.root())
  return found
}

export function createDriver(env: Env, options: DriverOptions = {}) {
  const refs = new WeakMap<El, string>()
  const byRef = new Map<string, WeakRef<El>>()
  let counter = 0

  const refOf = (el: El): string => {
    let ref = refs.get(el)
    if (ref === undefined) {
      counter += 1
      ref = `e${counter}`
      refs.set(el, ref)
      byRef.set(ref, new WeakRef(el))
    }
    return ref
  }

  const describe = (el: El) => {
    const role = roleOf(el)
    return { ref: refOf(el), role, name: nameOf(el, role, env).name }
  }

  const tree = (at: El, fromContent: boolean): SnapNode[] =>
    at.nodes.flatMap((node): SnapNode[] => {
      if (typeof node === 'string') {
        const text = squash(node)
        return text === '' || fromContent ? [] : [{ role: 'text', text }]
      }
      if (isSkipped(node) || !env.isVisible(node)) return []
      const role = roleOf(node)
      const testid = node.attr('data-testid')
      if (role === 'generic' && testid === null) return tree(node, fromContent)
      const { name, fromContent: named } = nameOf(node, role, env)
      const state = stateOf(node, env)
      const children = tree(node, fromContent || named)
      const entry: SnapNode = { ref: refOf(node), role }
      if (name !== '') entry.name = name
      if (node.value !== null) entry.value = node.value
      if (state.length > 0) entry.state = state
      if (testid !== null) entry.testid = testid
      entry.box = env.box(node)
      if (children.length > 0) entry.children = children
      return [entry]
    })

  /** The elements a target names, or the failure when it names none, and what it asked for in words. */
  const search = (params: Params): { found: El[]; asked: string } => {
    const ref = asText(params.ref)
    const role = asText(params.role)
    const text = asText(params.text)
    const testid = asText(params.testid)
    const all = visibleElements(env)
    if (ref !== undefined) {
      const el = byRef.get(ref)?.deref()
      return { found: el !== undefined && all.includes(el) ? [el] : [], asked: `ref ${ref}` }
    }
    if (role !== undefined) {
      const name = asText(params.name)
      const found = all.filter(
        (el) =>
          roleOf(el) === role && (name === undefined || fold(nameOf(el, role, env).name) === fold(name)),
      )
      return { found, asked: name === undefined ? `role ${role}` : `role ${role} named "${name}"` }
    }
    if (text !== undefined) {
      const wanted = fold(text)
      const has = (el: El) => fold(textOf(el, env)).includes(wanted)
      const found = all.filter(
        (el) => has(el) && !el.nodes.some((node) => typeof node !== 'string' && env.isVisible(node) && has(node)),
      )
      return { found, asked: `text "${text}"` }
    }
    if (testid !== undefined) {
      return { found: all.filter((el) => el.attr('data-testid') === testid), asked: `test id "${testid}"` }
    }
    throw new DriveFailure('failed', 'a target needs one of ref, role, text or testid')
  }

  /** The one element a target names. */
  const resolve = (params: Params): El => {
    const { found, asked } = search(params)
    if (found.length === 1) return found[0]!
    if (found.length === 0) {
      const hint = params.ref === undefined ? '' : ': take a new snapshot, the page has changed'
      throw new DriveFailure('no_match', `nothing visible matches ${asked}${hint}`)
    }
    const listed = found
      .slice(0, 6)
      .map((el) => {
        const { ref, role, name } = describe(el)
        return `${ref} ${role} "${name}"`
      })
      .join(', ')
    const more = found.length > 6 ? `, and ${found.length - 6} more` : ''
    throw new DriveFailure('ambiguous', `${found.length} elements match ${asked}: ${listed}${more}`)
  }

  const isOff = (el: El) => el.disabled || el.attr('aria-disabled') === 'true'

  const snapshot = () => ({ tree: { role: 'page', children: tree(env.root(), false) } as SnapNode })

  const click = (params: Params) => {
    const el = resolve(params)
    const done = describe(el)
    if (isOff(el)) throw new DriveFailure('not_actionable', `${done.ref} ${done.role} "${done.name}" is disabled`)
    env.click(el)
    return done
  }

  const type = (params: Params) => {
    const el = resolve(params)
    const done = describe(el)
    const field = el.tag === 'textarea' || el.tag === 'select' || (el.tag === 'input' && el.value !== null)
    const kind = el.attr('type') ?? ''
    const plain = el.tag !== 'input' || !['checkbox', 'radio', 'button', 'submit', 'reset'].includes(kind)
    const what = `${done.ref} ${done.role} "${done.name}"`
    if (!field || !plain) throw new DriveFailure('not_actionable', `${what} is not a text field`)
    if (isOff(el) || el.attr('readonly') !== null) {
      throw new DriveFailure('not_actionable', `${what} cannot be typed into`)
    }
    env.setValue(el, asText(params.value) ?? '')
    return done
  }

  const key = (params: Params) => {
    const name = asText(params.key)
    if (name === undefined) throw new DriveFailure('failed', 'key needs the name of a key')
    const mods = Array.isArray(params.mods) ? params.mods.filter((m): m is string => typeof m === 'string') : []
    const aimed = ['ref', 'role', 'text', 'testid'].some((k) => params[k] !== undefined)
    if (!aimed) {
      env.key(null, name, mods)
      return { key: name }
    }
    const el = resolve(params)
    env.key(el, name, mods)
    return { key: name, ...describe(el) }
  }

  const waitFor = async (params: Params) => {
    const gone = params.gone === true
    const limit = typeof params.timeout_ms === 'number' ? params.timeout_ms : 5000
    const until = env.now() + limit
    for (;;) {
      const { found, asked } = search(params)
      if (gone && found.length === 0) return { gone: true }
      if (!gone && found.length > 0) return { found: true, matches: found.length, ...describe(found[0]!) }
      if (env.now() >= until) {
        const wanted = gone ? 'to go' : 'to appear'
        throw new DriveFailure('timeout', `waited ${limit} ms for ${asked} ${wanted}`)
      }
      await env.sleep(Math.min(POLL_MS, Math.max(1, until - env.now())))
    }
  }

  return {
    async handle(method: string, params: unknown): Promise<unknown> {
      const given = (typeof params === 'object' && params !== null ? params : {}) as Params
      switch (method) {
        case 'snapshot':
          return snapshot()
        case 'click':
          return click(given)
        case 'type':
          return type(given)
        case 'key':
          return key(given)
        case 'wait_for':
          return waitFor(given)
        case 'console':
          if (options.console === undefined) throw new DriveFailure('failed', 'this page keeps no console log')
          return options.console()
        default:
          throw new DriveFailure('failed', `no method \`${method}\` in the page driver`)
      }
    },
  }
}
