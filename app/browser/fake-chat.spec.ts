// The shared chat (ts-0545-ch), alone on a page: the arrows between the person's messages, a reply that arrives while
// they read back, and the message box.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const world = (count: number) => `two-boards&chat=${count}`
const box = (page: Page) => page.getByRole('textbox', { name: 'Talk with the agent' })
const log = (page: Page) => page.getByRole('log')
const up = (page: Page) => page.getByRole('button', { name: 'Go to your previous message' })
const down = (page: Page) => page.getByRole('button', { name: /^Go to your next message/ })
const place = (page: Page) => page.getByRole('group', { name: 'Your messages' })
const fromEnd = (page: Page) => log(page).evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop)
const scrollTop = (page: Page) => log(page).evaluate((el) => el.scrollTop)
const height = async (page: Page) => (await box(page).boundingBox())!.height
const reply = (page: Page, text: string) => page.evaluate((words) => window.collideChat.reply(words), text)
const setTurns = (page: Page, turns: Array<{ id: string; mine: string | null; reply: string | null }>) =>
  page.evaluate((next) => window.collideChat.setTurns(next), turns)

test('the arrows go to each message, and are off at both ends', async ({ openFake }) => {
  const page = await openFake(world(3))
  await page.setViewportSize({ width: 900, height: 500 })
  await expect.poll(() => fromEnd(page)).toBeLessThan(6)
  await expect(down(page)).toHaveAttribute('aria-disabled', 'true')
  for (const n of [3, 2, 1]) {
    await up(page).click()
    await expect(place(page)).toContainText(`${n} of 3`)
    await expect(page.getByText(`Question ${n}`, { exact: true })).toBeInViewport()
  }
  await expect(up(page)).toHaveAttribute('aria-disabled', 'true')
  await down(page).click()
  await expect(place(page)).toContainText('2 of 3')
  await down(page).click()
  await down(page).click()
  await expect.poll(() => fromEnd(page)).toBeLessThan(6)
  await expect(down(page)).toHaveAttribute('aria-disabled', 'true')
})

test('Option and an arrow key do the same in an empty box, and leave a draft alone', async ({ openFake }) => {
  const page = await openFake(world(3))
  await page.setViewportSize({ width: 900, height: 500 })
  await box(page).press('Alt+ArrowUp')
  await box(page).press('Alt+ArrowUp')
  await expect(place(page)).toContainText('2 of 3')
  await box(page).fill('half a thought')
  await box(page).press('Alt+ArrowUp')
  await expect(place(page)).toContainText('2 of 3')
})

test('a reply that arrives while reading back moves nothing and marks the down arrow', async ({ openFake }) => {
  const page = await openFake(world(6))
  await page.setViewportSize({ width: 900, height: 500 })
  await up(page).click()
  await up(page).click()
  await expect(page.getByText('Question 5', { exact: true })).toBeInViewport()
  await page.waitForTimeout(500)
  const before = await scrollTop(page)
  await reply(page, 'A late answer')
  await expect(down(page)).toHaveAccessibleName(/A new reply is below/)
  expect(Math.abs((await scrollTop(page)) - before)).toBeLessThan(2)
  await log(page).press('End')
  await expect(down(page)).toHaveAccessibleName('Go to your next message')
})

test('scrolling up with the wheel leaves the end, and a reply does not pull back to it', async ({ openFake }) => {
  const page = await openFake(world(6))
  await page.setViewportSize({ width: 900, height: 500 })
  await expect.poll(() => fromEnd(page)).toBeLessThan(6)
  await log(page).hover()
  await page.mouse.wheel(0, -300)
  await expect.poll(() => fromEnd(page)).toBeGreaterThan(200)
  await reply(page, 'A late answer')
  await expect(down(page)).toHaveAccessibleName(/A new reply is below/)
  expect(await fromEnd(page)).toBeGreaterThan(200)
})

test('at the end, the chat follows a new reply', async ({ openFake }) => {
  const page = await openFake(world(6))
  await reply(page, 'A late answer. '.repeat(200))
  await expect(page.getByText('A late answer.').first()).toBeAttached()
  await expect.poll(() => fromEnd(page)).toBeLessThan(6)
})

test('a draft and its cursor survive a reply', async ({ openFake }) => {
  const page = await openFake(world(2))
  await box(page).fill('half a thought')
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(4, 4))
  await reply(page, 'A late answer')
  await expect(page.getByText('A late answer')).toBeVisible()
  await expect(box(page)).toBeFocused()
  await expect(box(page)).toHaveValue('half a thought')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBe(4)
})

test('Enter sends and keeps the cursor, and Shift and Enter starts a line', async ({ openFake }) => {
  const page = await openFake(world(0))
  await expect(page.getByText('Nothing said yet')).toBeVisible()
  await box(page).fill('one')
  await box(page).press('Shift+Enter')
  await box(page).pressSequentially('two')
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual(['one\ntwo'])
  await expect(box(page)).toHaveValue('')
  await expect(box(page)).toBeFocused()
  await expect(page.getByText('Working')).toBeVisible()
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toHaveLength(1)
})

test('the box opens on focus, grows to a limit, and closes only when empty', async ({ openFake }) => {
  const page = await openFake(world(6))
  await page.setViewportSize({ width: 1200, height: 800 })
  const small = await height(page)
  await box(page).focus()
  await expect.poll(() => height(page)).toBeGreaterThan(90)
  await box(page).fill('a line\n'.repeat(60))
  await expect.poll(() => height(page)).toBeGreaterThan(250)
  expect(await height(page)).toBeLessThanOrEqual(800 * 0.38 + 1)
  await expect.poll(() => fromEnd(page)).toBeLessThan(6)
  await box(page).fill('kept')
  await log(page).focus()
  await expect.poll(() => height(page)).toBeGreaterThan(90)
  await box(page).fill('')
  await log(page).focus()
  await expect.poll(() => height(page)).toBeLessThan(small + 2)
})

test('in the large box Enter starts a line, Escape goes back, and Command and Enter sends', async ({ openFake }) => {
  const page = await openFake(world(6))
  await page.setViewportSize({ width: 1200, height: 800 })
  await box(page).focus()
  const larger = page.getByRole('button', { name: 'Write in a larger box' })
  await larger.click()
  await expect.poll(() => height(page)).toBeGreaterThan(350)
  await expect(page.getByText('⌘ Enter sends')).toBeVisible()
  await box(page).fill('one')
  await box(page).press('Enter')
  await expect(box(page)).toHaveValue('one\n')
  await box(page).press('Escape')
  await expect(larger).toHaveAttribute('aria-pressed', 'false')
  await expect(box(page)).toHaveValue('one\n')
  await larger.click()
  await box(page).press('Meta+Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual(['one'])
})

test('the work line opens to its steps', async ({ openFake }) => {
  const page = await openFake(world(1))
  await page.getByText('Worked 1 min · 2 steps · $0.31').click()
  await expect(page.getByText('Read core/src/pack.rs')).toBeVisible()
})

test('with reduced motion an arrow jumps', async ({ openFake }) => {
  const page = await openFake(world(3), (each) => each.emulateMedia({ reducedMotion: 'reduce' }))
  await page.setViewportSize({ width: 900, height: 400 })
  await up(page).click()
  await up(page).click()
  await up(page).click()
  expect(await scrollTop(page)).toBeLessThan(20)
})

test('a long conversation stays quick, and an arrow lands on its message', async ({ openFake }) => {
  const page = await openFake(world(400))
  await expect.poll(() => fromEnd(page)).toBeLessThan(6)
  await up(page).click()
  await expect(place(page)).toContainText('400 of 400')
  await up(page).click()
  await expect(page.getByText('Question 399', { exact: true })).toBeInViewport()
  const ms = await box(page).evaluate(async (el: HTMLTextAreaElement) => {
    el.focus()
    const start = performance.now()
    for (let i = 0; i < 20; i++) {
      document.execCommand('insertText', false, 'x')
      await new Promise((done) => requestAnimationFrame(done))
    }
    return (performance.now() - start) / 20
  })
  expect(ms).toBeLessThan(50)
})

test('up and down arrows bring back earlier messages, and sending makes a new one', async ({ openFake }) => {
  const page = await openFake(world(3))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 2')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 1')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 1')
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('Question 2')
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('Question 3')
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('')

  // Bring back, edit, and send as a new message while the earlier one stays unchanged.
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3')
  await box(page).pressSequentially(' again')
  await expect(box(page)).toHaveValue('Question 3 again')
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual(['Question 3 again'])
  await expect(page.getByText('Question 3', { exact: true })).toBeVisible()
  await expect(page.getByText('Question 3 again', { exact: true })).toBeVisible()
  await expect(box(page)).toHaveValue('')

  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3 again')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3')
})

test('with text in the box, arrow keys move the cursor instead of replacing it', async ({ openFake }) => {
  const page = await openFake(world(3))
  await box(page).fill('line one\nline two')
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(el.value.length, el.value.length))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('line one\nline two')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeLessThan(9)
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('line one\nline two')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeGreaterThanOrEqual(9)
})

test('editing a recalled message switches arrow keys back to cursor movement', async ({ openFake }) => {
  const page = await openFake(world(2))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 2')
  await box(page).press('Shift+Enter')
  await box(page).pressSequentially('more')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 2\nmore')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeLessThan(11)
})

test('switching to empty turns invalidates recall so arrows move the cursor and do not revive', async ({ openFake }) => {
  const page = await openFake(world(0))
  const convA = [
    { id: 'a0', mine: 'first\nline', reply: 'ok' },
    { id: 'a1', mine: 'line one\nline two', reply: 'ok' },
  ]
  await setTurns(page, convA)
  await expect(page.getByText('first')).toBeVisible()
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('line one\nline two')

  await setTurns(page, [])
  await expect(page.getByText('Nothing said yet')).toBeVisible()
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(el.value.length, el.value.length))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('line one\nline two')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeLessThan(9)
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('line one\nline two')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeGreaterThanOrEqual(9)

  // Switching away to empty turns and back must not revive the cleared recall.
  await setTurns(page, convA)
  await expect(page.getByText('first')).toBeVisible()
  await box(page).fill('')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('line one\nline two')

  await setTurns(page, [])
  await expect(page.getByText('Nothing said yet')).toBeVisible()
  await setTurns(page, convA)
  await expect(page.getByText('first')).toBeVisible()
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(el.value.length, el.value.length))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('line one\nline two')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeLessThan(9)
})

test('switching to different turns at the stale recall index lets arrows move the cursor', async ({ openFake }) => {
  const page = await openFake(world(0))
  const convA = [
    { id: 'a0', mine: 'a0', reply: 'ok' },
    { id: 'a1', mine: 'a1', reply: 'ok' },
    { id: 'a2', mine: 'a2\nsecond', reply: 'ok' },
  ]

  // Longer conversation with stale index below the end: ArrowUp must not jump to b1.
  await setTurns(page, convA)
  await expect(page.getByText('a0', { exact: true })).toBeVisible()
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('a2\nsecond')
  await setTurns(page, [
    { id: 'b0', mine: 'b0', reply: 'ok' },
    { id: 'b1', mine: 'b1', reply: 'ok' },
    { id: 'b2', mine: 'b2', reply: 'ok' },
    { id: 'b3', mine: 'b3', reply: 'ok' },
    { id: 'b4', mine: 'b4', reply: 'ok' },
  ])
  await expect(page.getByText('b4', { exact: true })).toBeVisible()
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(el.value.length, el.value.length))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('a2\nsecond')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeLessThan(3)
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('a2\nsecond')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeGreaterThanOrEqual(3)

  // Same-length conversation where stale index is the last item: ArrowDown must not clear draft.
  await box(page).fill('')
  await setTurns(page, convA)
  await expect(page.getByText('a0', { exact: true })).toBeVisible()
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('a2\nsecond')
  await setTurns(page, [
    { id: 'c0', mine: 'c0', reply: 'ok' },
    { id: 'c1', mine: 'c1', reply: 'ok' },
    { id: 'c2', mine: 'c2', reply: 'ok' },
  ])
  await expect(page.getByText('c2', { exact: true })).toBeVisible()
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(0, 0))
  await box(page).press('ArrowDown')
  await expect(box(page)).toHaveValue('a2\nsecond')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeGreaterThanOrEqual(3)

  // Different turn id with identical text at the stale index also invalidates recall.
  await box(page).fill('')
  await setTurns(page, convA)
  await expect(page.getByText('a0', { exact: true })).toBeVisible()
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('a2\nsecond')
  await setTurns(page, [
    { id: 'd0', mine: 'd0', reply: 'ok' },
    { id: 'd1', mine: 'd1', reply: 'ok' },
    { id: 'd2', mine: 'a2\nsecond', reply: 'ok' },
  ])
  await expect(page.getByText('d0', { exact: true })).toBeVisible()
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(el.value.length, el.value.length))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('a2\nsecond')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBeLessThan(3)
})

test('a reply arriving in the same conversation keeps active recall working', async ({ openFake }) => {
  const page = await openFake(world(0))
  await setTurns(page, [
    { id: 'a1', mine: 'First', reply: 'ok' },
    { id: 'a2', mine: 'Second', reply: null },
  ])
  await expect(page.getByText('Second', { exact: true })).toBeVisible()
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Second')
  await reply(page, 'Done')
  await expect(page.getByText('Done', { exact: true })).toBeVisible()
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('First')
})
