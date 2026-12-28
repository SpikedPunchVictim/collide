// The page driver of the dev drive channel (ts-0225-sz) over the real page: the bridge page is built with the driver
// on (`global-setup.ts`), so `window.__collideDrive` answers the methods the shell sends as events. The page is the
// real one, over the real daemon and fake Claude, in Chrome. Nothing launches a real agent. The shell's own hop (the
// event and the `drive_reply` command) and the window's screenshot need the real window: the person's first look at it
// is the reviewer's, and `app/src-tauri/tests/drive.rs` and `app/test/drive-tauri.test.ts` hold what they can.
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import type { Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { WITHIN, fill, openBoard } from './support/octo-board.ts'
import type { Plan, World } from './support/world.ts'

const lines = (steps: readonly object[]) =>
  `${['{"wait_eof":true}', ...steps.map((step) => JSON.stringify(step))].join('\n')}\n`
const planOf = (steps: readonly object[]): Plan => ({ first: lines(steps), path: [dirname(process.execPath)] })

interface Node {
  ref?: string
  role: string
  name?: string
  text?: string
  value?: string
  box?: { x: number; y: number; w: number; h: number }
  children?: Node[]
}

/** Calls a method of the page driver, as the shell does. */
const drive = (page: Page, method: string, params: object = {}) =>
  page.evaluate(
    ([name, given]) =>
      (window as unknown as { __collideDrive: { call(m: string, p: object): Promise<unknown> } }).__collideDrive.call(
        name as string,
        given as object,
      ),
    [method, params],
  )

const everyNode = (node: Node): Node[] => [node, ...(node.children ?? []).flatMap(everyNode)]
const snapshot = async (page: Page) => everyNode(((await drive(page, 'snapshot')) as { tree: Node }).tree)

const PLAN = planOf([
  { init: true },
  { tools_call: { name: 'query', arguments: { subject: 'tasks' } } },
  {
    tools_call: {
      name: 'set_view',
      arguments: { surface: 'tasks', title: 'Ready only', filter: { status: ['ready'] } },
    },
  },
  { assistant: 'Showing the ready tasks.' },
  { result: { text: 'Showing the ready tasks.' } },
])

test('snapshots the page, clicks Ask, types a request, presses Enter, and waits for the chip', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(PLAN)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  // The Ask button is in the Desk's dock.
  await drive(page, 'click', { role: 'button', name: 'The Desk' })
  const first = await snapshot(page)
  const ask = first.find((node) => node.role === 'button' && node.name === 'Ask an agent')
  expect(ask, 'the Ask an agent button is in the snapshot').toBeDefined()
  expect(ask?.ref).toMatch(/^e\d+$/)
  expect(ask?.box?.w).toBeGreaterThan(0)
  const design = first.find((node) => node.role === 'button' && /Design the board/.test(node.name ?? ''))
  expect(design, 'a task of the Tasks page is in the snapshot').toBeDefined()

  // A ref is the same in the next snapshot.
  const again = (await snapshot(page)).find((node) => node.role === 'button' && node.name === 'Ask an agent')
  expect(again?.ref).toBe(ask?.ref)

  await drive(page, 'click', { ref: ask!.ref })
  await drive(page, 'wait_for', { role: 'dialog', name: 'Ask an agent', timeout_ms: 10_000 })
  const typed = await drive(page, 'type', {
    role: 'textbox',
    name: 'Ask',
    value: 'show only the ready tasks',
  })
  expect(typed).toMatchObject({ role: 'textbox', name: 'Ask' })
  const field = (await snapshot(page)).find((node) => node.role === 'textbox' && node.name === 'Ask')
  expect(field?.value).toBe('show only the ready tasks')

  await drive(page, 'key', { role: 'textbox', name: 'Ask', key: 'Enter' })
  const chip = await drive(page, 'wait_for', { role: 'region', name: 'What the ask changed', timeout_ms: WITHIN })
  expect(chip).toMatchObject({ found: true, role: 'region' })
  const after = await snapshot(page)
  expect(after.some((node) => (node.text ?? '').includes('set_view: tasks filter status in ["ready"]'))).toBe(true)
  // The Tasks page is narrowed: the task that is not ready goes (the page takes a moment to draw it).
  await drive(page, 'wait_for', { role: 'button', name: design!.name, gone: true, timeout_ms: 10_000 })

  // The box closes when the ask succeeds. A click on a button it still covers is refused, as a hand would be stopped.
  await drive(page, 'wait_for', { role: 'dialog', name: 'Ask an agent', gone: true, timeout_ms: 10_000 })
  // The chip's own button, by role and name, and the chip goes with the click.
  await drive(page, 'click', { role: 'button', name: 'Undo the view' })
  await drive(page, 'wait_for', { role: 'region', name: 'What the ask changed', gone: true, timeout_ms: 10_000 })
  await drive(page, 'wait_for', { role: 'button', name: design!.name, timeout_ms: 10_000 })
})

test('the console, a failure, and a name that is no method', async ({ startWorld, openPage }) => {
  const world = await startWorld(PLAN)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  await page.evaluate(() => {
    console.warn('a warning from the page')
    setTimeout(() => {
      throw new Error('thrown in a timer')
    }, 0)
  })
  // The error is thrown in a timer, so the first calls may come before it: the lines stay, the errors come once.
  const seen = { lines: [] as string[], errors: [] as string[] }
  await expect
    .poll(async () => {
      const taken = (await drive(page, 'console')) as typeof seen
      seen.lines = taken.lines
      seen.errors.push(...taken.errors)
      return seen.errors.join('|')
    })
    .toContain('thrown in a timer')
  expect(seen.lines).toContain('warn: a warning from the page')
  expect(((await drive(page, 'console')) as typeof seen).errors).toEqual([])

  const noMatch = await page.evaluate(() =>
    (window as unknown as { __collideDrive: { call(m: string, p: object): Promise<unknown> } }).__collideDrive
      .call('click', { role: 'button', name: 'There is no such button' })
      .then(
        () => 'resolved',
        (failure: { kind: string; message: string }) => `${failure.kind}: ${failure.message}`,
      ),
  )
  expect(noMatch).toContain('no_match')
  const evalTry = await page.evaluate(() =>
    (window as unknown as { __collideDrive: { call(m: string, p: object): Promise<unknown> } }).__collideDrive
      .call('eval', { script: 'document.title' })
      .then(
        () => 'resolved',
        (failure: { message: string }) => failure.message,
      ),
  )
  expect(evalTry).toContain('no method')
})

// A window in the background fires no `blur` or `focusout` when focus moves. Chrome under test has none, so the test
// makes it so: a listener on the window ends every event the browser itself makes of these two, and leaves the ones a
// script makes.
const backgroundWindow = (page: Page) =>
  page.evaluate(() => {
    for (const type of ['blur', 'focusout']) {
      window.addEventListener(type, (event) => event.isTrusted && event.stopImmediatePropagation(), true)
    }
  })

const MODEL = { role: 'textbox', name: 'claude-haiku Model' }
const TIMEOUT = { role: 'textbox', name: 'claude-haiku Timeout in seconds' }

async function openModelField(world: World, openPage: (world: World) => Promise<Page>) {
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: 'Agents' }).click()
  const card = page.locator('div[data-slot="card"][aria-label="claude-haiku"]')
  await expect(card).toBeVisible({ timeout: WITHIN })
  await card.getByText('Details').click()
  await expect(card.getByLabel('claude-haiku Model', { exact: true })).toHaveValue('haiku')
  return { page, card }
}

const userFile = (world: World) => join(world.root, '.config', 'collide', 'config.yaml')
const userText = (world: World) => (existsSync(userFile(world)) ? readFileSync(userFile(world), 'utf8') : '')

test('a field that saves on blur is saved when the drive moves on, in a window that is in the background', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(PLAN)
  const { page, card } = await openModelField(world, openPage)
  await backgroundWindow(page)
  await drive(page, 'type', { ...MODEL, value: 'sonnet' })
  expect(userText(world), 'nothing is saved while the field has focus').not.toContain('sonnet')
  await drive(page, 'click', TIMEOUT)
  await expect.poll(() => userText(world)).toContain('sonnet')
  await expect(card.getByLabel('claude-haiku Model', { exact: true })).toHaveValue('sonnet')
})

test('a field loses focus once when the drive moves on, in a window that has focus', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(PLAN)
  const { page } = await openModelField(world, openPage)
  const blurs = await page.evaluate(() => {
    const seen: string[] = []
    const field = document.querySelector('input[aria-label="claude-haiku Model"]') as HTMLInputElement
    for (const type of ['blur', 'focusout']) field.addEventListener(type, () => seen.push(type))
    ;(window as unknown as { blurs: string[] }).blurs = seen
    return seen
  })
  expect(blurs).toEqual([])
  await drive(page, 'type', { ...MODEL, value: 'sonnet' })
  await drive(page, 'click', TIMEOUT)
  await expect.poll(() => userText(world)).toContain('sonnet')
  expect(await page.evaluate(() => (window as unknown as { blurs: string[] }).blurs)).toEqual(['blur', 'focusout'])
})
