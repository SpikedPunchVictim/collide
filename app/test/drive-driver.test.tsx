import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { createDriver } from '../src/dev/drive/driver.ts'
import { DriveFailure, type SnapNode } from '../src/dev/drive/types.ts'
import { type MiniEl, pagePlay } from './support/mini-dom.ts'

// The page driver's methods over rendered markup (ts-0225-sz). The tree is read from what `renderToString` makes of
// real JSX and the driver acts on it through a recording page (`support/mini-dom.ts`). Layout, focus and React's own
// events need Chrome: `browser/drive.spec.ts` drives the real page through the bridge.

const Page = () => (
  <main>
    <h1>Larder</h1>
    <nav aria-label="Boards">
      <a href="/field">Field</a>
      <a href="/loop">Loop</a>
    </nav>
    <form aria-label="Ask form">
      <label htmlFor="request">Request</label>
      <input id="request" type="text" defaultValue="show it" placeholder="Ask an agent" />
      <button type="submit" data-testid="send">Send</button>
      <button type="button" disabled data-testid="cancel">Cancel</button>
    </form>
    <label>
      <input type="checkbox" defaultChecked data-testid="remember" /> Remember
    </label>
    <ul>
      <li data-testid="row-1">Design the board</li>
      <li data-testid="row-2">Ship the board</li>
    </ul>
    <div aria-hidden="true">
      <button type="button">Ghost</button>
    </div>
    <button type="button" hidden>
      Tucked away
    </button>
    <div role="status">Saved</div>
    <section aria-label="What changed">
      <p>Changed</p>
    </section>
    <section>
      <p>Unnamed</p>
    </section>
  </main>
)

const start = () => {
  const page = pagePlay(renderToString(<Page />))
  return { page, driver: createDriver(page.env) }
}

const nodes = (tree: SnapNode): SnapNode[] => [tree, ...(tree.children ?? []).flatMap(nodes)]
const snapshotOf = async (driver: ReturnType<typeof createDriver>) =>
  ((await driver.handle('snapshot', {})) as { tree: SnapNode }).tree
const named = (tree: SnapNode, role: string, name: string) =>
  nodes(tree).find((node) => node.role === role && node.name === name)
const failure = async (call: Promise<unknown>) => {
  const error = await call.then(
    () => undefined,
    (e: unknown) => e,
  )
  expect(error).toBeInstanceOf(DriveFailure)
  return error as DriveFailure
}

describe('snapshot', () => {
  test('names each node by role, accessible name, text, value and state', async () => {
    const { driver } = start()
    const tree = await snapshotOf(driver)
    expect(named(tree, 'heading', 'Larder')).toBeDefined()
    expect(named(tree, 'navigation', 'Boards')).toBeDefined()
    expect(named(tree, 'link', 'Field')).toBeDefined()
    expect(nodes(tree).find((n) => n.role === 'status')?.children?.[0]?.text).toBe('Saved')
    expect(named(tree, 'button', 'Send')).toMatchObject({ testid: 'send' })
  })

  test('a named section is a region and a named form is a form; an unnamed section is neither', async () => {
    const { driver } = start()
    const tree = await snapshotOf(driver)
    expect(named(tree, 'region', 'What changed')).toBeDefined()
    expect(named(tree, 'form', 'Ask form')).toBeDefined()
    expect(nodes(tree).filter((node) => node.role === 'region')).toHaveLength(1)
  })

  test('a text field is named by its label and holds its value', async () => {
    const { driver } = start()
    const field = named(await snapshotOf(driver), 'textbox', 'Request')
    expect(field).toMatchObject({ value: 'show it' })
  })

  test('a disabled button and a checked box say so in their state', async () => {
    const { driver } = start()
    const tree = await snapshotOf(driver)
    expect(named(tree, 'button', 'Cancel')?.state).toEqual(['disabled'])
    expect(named(tree, 'checkbox', 'Remember')?.state).toEqual(['checked'])
  })

  test('every node with a role has a box', async () => {
    const { driver } = start()
    const tree = await snapshotOf(driver)
    expect(named(tree, 'button', 'Send')?.box).toEqual({ x: expect.any(Number), y: expect.any(Number), w: 100, h: 10 })
  })

  test('leaves out what is hidden or aria-hidden', async () => {
    const { driver } = start()
    const tree = await snapshotOf(driver)
    expect(named(tree, 'button', 'Ghost')).toBeUndefined()
    expect(named(tree, 'button', 'Tucked away')).toBeUndefined()
    expect(JSON.stringify(tree)).not.toContain('Ghost')
  })

  test('gives each element a ref that is the same in the next snapshot and unlike any other', async () => {
    const { driver } = start()
    const first = nodes(await snapshotOf(driver)).filter((n) => n.ref !== undefined)
    const second = nodes(await snapshotOf(driver)).filter((n) => n.ref !== undefined)
    expect(second.map((n) => [n.role, n.name, n.ref])).toEqual(first.map((n) => [n.role, n.name, n.ref]))
    const refs = first.map((n) => n.ref)
    expect(new Set(refs).size).toBe(refs.length)
    expect(refs.every((ref) => /^e\d+$/.test(ref!))).toBe(true)
  })
})

describe('click', () => {
  test('by role and name clicks that element', async () => {
    const { driver, page } = start()
    await driver.handle('click', { role: 'button', name: 'Send' })
    expect(page.events).toEqual([{ type: 'click', on: 'send' }])
  })

  test('by ref clicks the element the snapshot named', async () => {
    const { driver, page } = start()
    const ref = named(await snapshotOf(driver), 'link', 'Loop')!.ref
    await driver.handle('click', { ref })
    expect(page.events).toEqual([{ type: 'click', on: 'a' }])
    expect(page.events).toHaveLength(1)
  })

  test('by text, by test id', async () => {
    const { driver, page } = start()
    await driver.handle('click', { text: 'Ship the board' })
    await driver.handle('click', { testid: 'row-1' })
    expect(page.events).toEqual([
      { type: 'click', on: 'row-2' },
      { type: 'click', on: 'row-1' },
    ])
  })

  test('says what it clicked', async () => {
    const { driver } = start()
    expect(await driver.handle('click', { role: 'button', name: 'Send' })).toMatchObject({
      role: 'button',
      name: 'Send',
      ref: expect.stringMatching(/^e\d+$/),
    })
  })

  test('a name matches whole, ignoring case and extra space', async () => {
    const { driver, page } = start()
    await driver.handle('click', { role: 'button', name: '  send ' })
    expect(page.events).toHaveLength(1)
    const miss = await failure(driver.handle('click', { role: 'button', name: 'Sen' }))
    expect(miss.kind).toBe('no_match')
  })

  test('a disabled element is not actionable and is not clicked', async () => {
    const { driver, page } = start()
    const error = await failure(driver.handle('click', { role: 'button', name: 'Cancel' }))
    expect(error.kind).toBe('not_actionable')
    expect(error.message).toContain('disabled')
    expect(page.events).toEqual([])
  })

  test('a hidden element is no match', async () => {
    const { driver } = start()
    const error = await failure(driver.handle('click', { role: 'button', name: 'Ghost' }))
    expect(error.kind).toBe('no_match')
  })

  test('no match says what was asked for', async () => {
    const { driver } = start()
    const error = await failure(driver.handle('click', { role: 'button', name: 'Nothing' }))
    expect(error.message).toContain('button')
    expect(error.message).toContain('Nothing')
  })

  test('more than one match is ambiguous and lists them by ref', async () => {
    const { driver, page } = start()
    const error = await failure(driver.handle('click', { role: 'button' }))
    expect(error.kind).toBe('ambiguous')
    expect(error.message).toMatch(/e\d+ button "Send"/)
    expect(page.events).toEqual([])
  })

  test('a ref the page no longer has is no match and says to take a new snapshot', async () => {
    const { driver } = start()
    const error = await failure(driver.handle('click', { ref: 'e999' }))
    expect(error.kind).toBe('no_match')
    expect(error.message).toContain('snapshot')
  })
})

describe('type', () => {
  test('sets what the field holds, found by its label, and the next snapshot has it', async () => {
    const { driver, page } = start()
    await driver.handle('type', { role: 'textbox', name: 'Request', value: 'show the larder' })
    expect(page.events).toEqual([{ type: 'value', on: 'request', detail: 'show the larder' }])
    expect(named(await snapshotOf(driver), 'textbox', 'Request')?.value).toBe('show the larder')
  })

  test('an empty value clears the field', async () => {
    const { driver } = start()
    await driver.handle('type', { role: 'textbox', name: 'Request', value: '' })
    expect(named(await snapshotOf(driver), 'textbox', 'Request')?.value).toBe('')
  })

  test('an element that is not a field is not actionable', async () => {
    const { driver, page } = start()
    const error = await failure(driver.handle('type', { role: 'button', name: 'Send', value: 'x' }))
    expect(error.kind).toBe('not_actionable')
    expect(page.events).toEqual([])
  })
})

describe('key', () => {
  test('goes to the target, with its modifiers', async () => {
    const { driver, page } = start()
    await driver.handle('key', { role: 'textbox', name: 'Request', key: 'Enter', mods: ['Shift'] })
    expect(page.events).toEqual([{ type: 'key', on: 'request', detail: 'Shift+Enter' }])
  })

  test('with no target goes to what has focus', async () => {
    const { driver, page } = start()
    await driver.handle('key', { key: 'Escape' })
    expect(page.events).toEqual([{ type: 'key', on: 'focus', detail: 'Escape' }])
  })
})

describe('wait_for', () => {
  test('answers at once for what is there', async () => {
    const { driver } = start()
    expect(await driver.handle('wait_for', { text: 'Saved', timeout_ms: 200 })).toMatchObject({ found: true })
  })

  test('waits for what appears later', async () => {
    let shown = false
    const page = pagePlay(renderToString(<Page />), {
      hidden: (el: MiniEl) => el.attrs['data-testid'] === 'row-2' && !shown,
    })
    const driver = createDriver(page.env)
    page.later(100, () => {
      shown = true
    })
    const result = await driver.handle('wait_for', { testid: 'row-2', timeout_ms: 3000 })
    expect(result).toMatchObject({ found: true })
    expect(shown).toBe(true)
  })

  test('waits for what goes, with gone', async () => {
    let shown = true
    const page = pagePlay(renderToString(<Page />), {
      hidden: (el: MiniEl) => el.attrs['data-testid'] === 'row-1' && !shown,
    })
    const driver = createDriver(page.env)
    page.later(100, () => {
      shown = false
    })
    expect(await driver.handle('wait_for', { testid: 'row-1', gone: true, timeout_ms: 3000 })).toMatchObject({
      gone: true,
    })
    expect(shown).toBe(false)
  })

  test('runs out with a timeout that says what it waited for', async () => {
    const { driver } = start()
    const error = await failure(driver.handle('wait_for', { text: 'Never shown', timeout_ms: 150 }))
    expect(error.kind).toBe('timeout')
    expect(error.message).toContain('Never shown')
    expect(error.message).toContain('150')
  })

  test('an element that stays when it should go is a timeout', async () => {
    const { driver } = start()
    const error = await failure(driver.handle('wait_for', { text: 'Saved', gone: true, timeout_ms: 150 }))
    expect(error.kind).toBe('timeout')
  })
})

describe('the methods are fixed', () => {
  test.each(['eval', 'drive.eval', 'evaluate', 'script', 'click ', 'constructor', '__proto__'])(
    '%j is no method and runs nothing',
    async (name) => {
      const { driver, page } = start()
      const error = await failure(driver.handle(name, { script: 'document.title' }))
      expect(error.kind).toBe('failed')
      expect(error.message).toContain('no method')
      expect(page.events).toEqual([])
    },
  )
})
