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
const setDraft = (page: Page, draft: string) => page.evaluate((next) => window.collideChat.setDraft(next), draft)
const pressBurst = (page: Page, keys: Array<{ key: string; altKey?: boolean }>) =>
  box(page).evaluate((el, items) => {
    return items.map(({ key, altKey = false }) => {
      const event = new KeyboardEvent('keydown', { key, altKey, bubbles: true, cancelable: true })
      el.dispatchEvent(event)
      return event.defaultPrevented
    })
  }, keys)
const pasteText = (page: Page, text: string) =>
  box(page).evaluate((el: HTMLTextAreaElement, value) => {
    el.focus()
    const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain', value)
    const event = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })
    el.dispatchEvent(event)
    // Synthetic paste events do not mutate the textarea when not prevented.
    if (!event.defaultPrevented) document.execCommand('insertText', false, value)
    return event.defaultPrevented
  }, text)
const logLines = (count: number) => Array.from({ length: count }, (_, index) => `line ${index + 1}`).join('\n')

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

test('back-to-back arrow keys step cleanly before React commits draft', async ({ openFake }) => {
  const page = await openFake(world(4))
  await page.setViewportSize({ width: 900, height: 500 })
  await box(page).focus()

  // Two ArrowUp events from an empty box land on Question 3 (second-to-last), not Question 4.
  // A following Alt+ArrowUp sees the pending non-empty draft and does not hop.
  const fromEmpty = await pressBurst(page, [
    { key: 'ArrowUp' },
    { key: 'ArrowUp' },
    { key: 'ArrowUp', altKey: true },
  ])
  expect(fromEmpty).toEqual([true, true, false])
  await expect(box(page)).toHaveValue('Question 3')
  await expect(place(page)).toContainText('4 of 4')

  // Stepping back down with back-to-back ArrowDown events returns cleanly to empty.
  const backDownFromThree = await pressBurst(page, [{ key: 'ArrowDown' }, { key: 'ArrowDown' }])
  expect(backDownFromThree).toEqual([true, true])
  await expect(box(page)).toHaveValue('')

  // Two back-to-back ArrowUp events while recalling the last message keep recall active after commit.
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 4')
  const whileRecalling = await pressBurst(page, [{ key: 'ArrowUp' }, { key: 'ArrowUp' }])
  expect(whileRecalling).toEqual([true, true])
  await expect(box(page)).toHaveValue('Question 2')
  const thirdUp = await pressBurst(page, [{ key: 'ArrowUp' }])
  expect(thirdUp).toEqual([true])
  await expect(box(page)).toHaveValue('Question 1')

  // Three back-to-back ArrowDown events walk forward to Question 4, and a fourth returns to empty.
  const downToLast = await pressBurst(page, [{ key: 'ArrowDown' }, { key: 'ArrowDown' }, { key: 'ArrowDown' }])
  expect(downToLast).toEqual([true, true, true])
  await expect(box(page)).toHaveValue('Question 4')
  const downToEmpty = await pressBurst(page, [{ key: 'ArrowDown' }])
  expect(downToEmpty).toEqual([true])
  await expect(box(page)).toHaveValue('')
})

test('external draft change clears recall', async ({ openFake }) => {
  const page = await openFake(world(3))
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3')

  // External non-empty replacement leaves arrow keys to move the cursor.
  await setDraft(page, 'external\nline')
  await expect(box(page)).toHaveValue('external\nline')
  await box(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(el.value.length, el.value.length))
  expect(await pressBurst(page, [{ key: 'ArrowUp' }])).toEqual([false])
  await expect(box(page)).toHaveValue('external\nline')

  // External clear resets recall so ArrowUp starts again from the last message.
  await box(page).fill('')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3')
  await setDraft(page, '')
  await expect(box(page)).toHaveValue('')
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('Question 3')
})

test('a short paste stays plain text and sends as plain text', async ({ openFake }) => {
  const page = await openFake(world(0))
  const short = logLines(3)
  expect(await pasteText(page, short)).toBe(false)
  await expect(box(page)).toHaveValue(short)
  await expect(page.getByRole('group', { name: /^Pasted / })).toHaveCount(0)
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([short])
  await expect(log(page).getByRole('group', { name: /^Pasted / })).toHaveCount(0)
  await expect(log(page).getByText(short, { exact: true })).toBeVisible()
})

test('a long paste folds into a chip, opens to show the text, and sends the whole text with the same chip', async ({
  openFake,
}) => {
  const page = await openFake(world(0))
  const long = logLines(240)
  expect(await pasteText(page, long)).toBe(true)
  await expect(box(page)).toHaveValue('')

  const chip = page.getByRole('group', { name: 'Pasted 240 lines' })
  await expect(chip).toBeVisible()
  const toggle = chip.getByRole('button', { name: 'Pasted 240 lines' })
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')

  // Opening shows the pasted text; closing hides it again.
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  await expect(chip.locator('pre')).toHaveText(long)
  await toggle.click()
  await expect(chip.locator('pre')).toHaveCount(0)

  // Words around the paste send together with the full log, and the sent message shows the same chip.
  await box(page).fill('Please check this')
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([`${long}\n\nPlease check this`])
  await expect(box(page)).toHaveValue('')
  await expect(box(page)).toBeFocused()
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)

  const sentChip = log(page).getByRole('group', { name: 'Pasted 240 lines' })
  await expect(sentChip).toBeVisible()
  await expect(log(page).getByText('Please check this', { exact: true })).toBeVisible()
  await expect(sentChip.getByRole('button', { name: 'Take out' })).toHaveCount(0)
  await expect(sentChip.getByRole('button', { name: 'Turn back into plain text' })).toHaveCount(0)
  await sentChip.getByRole('button', { name: 'Pasted 240 lines' }).click()
  await expect(sentChip.locator('pre')).toHaveText(long)
})

test('a long paste chip can be taken out or turned back into plain text', async ({ openFake }) => {
  const page = await openFake(world(0))
  const long = logLines(240)
  const sendButton = page.getByRole('button', { name: 'Send the message' })

  // Take out removes the chip and leaves the message empty.
  expect(await pasteText(page, long)).toBe(true)
  const chip = page.getByRole('group', { name: 'Pasted 240 lines' })
  await expect(sendButton).toHaveAttribute('aria-disabled', 'false')
  await chip.getByRole('button', { name: 'Take out' }).click()
  await expect(chip).toHaveCount(0)
  await expect(box(page)).toHaveValue('')
  await expect(sendButton).toHaveAttribute('aria-disabled', 'true')

  // Turn back puts the full text into the box and sends it as plain text with no chip.
  expect(await pasteText(page, long)).toBe(true)
  await page.getByRole('group', { name: 'Pasted 240 lines' }).getByRole('button', { name: 'Turn back into plain text' }).click()
  await expect(page.getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await expect(box(page)).toHaveValue(long)
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([long])
  await expect(log(page).getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await expect(log(page).getByText('line 240')).toBeVisible()
})

test('sending only a long paste sends the whole text and clears the chip', async ({ openFake }) => {
  const page = await openFake(world(1))
  const long = logLines(240)
  expect(await pasteText(page, long)).toBe(true)
  // Arrow recall must not overwrite the box while a paste chip is present.
  await box(page).press('ArrowUp')
  await expect(box(page)).toHaveValue('')
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([long])
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await expect(log(page).getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
})

test('switching sessions with colliding turn ids does not leak chips and still folds a reused id', async ({
  openFake,
}) => {
  const page = await openFake(world(0))
  const longA = logLines(240)
  const longB = Array.from({ length: 120 }, (_, index) => `session-b line ${index + 1}`).join('\n')

  // Session A: send a pasted message landing on turn-2.
  await setTurns(page, [
    { id: 'turn-0', mine: 'Session A start', reply: 'ok' },
    { id: 'turn-1', mine: 'Session A next', reply: 'ok' },
  ])
  await page.evaluate(() => window.collideChat.setNextTurnId('turn-2'))
  expect(await pasteText(page, longA)).toBe(true)
  await box(page).fill('Session A note')
  await box(page).press('Enter')
  await expect(log(page).getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await expect(log(page).getByText('Session A note', { exact: true })).toBeVisible()

  // Switch to Session B which also has turn-2 with different plain text: Session A's chip/body must not leak.
  await setTurns(page, [
    { id: 'turn-0', mine: 'Session B start', reply: 'ok' },
    { id: 'turn-1', mine: 'Session B next', reply: 'ok' },
    { id: 'turn-2', mine: 'Session B plain message', reply: 'ok' },
  ])
  await expect(log(page).getByText('Session B plain message', { exact: true })).toBeVisible()
  await expect(log(page).getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await expect(log(page).getByText('Session A note', { exact: true })).toHaveCount(0)

  // Switch to Session C with no turn-2 yet, then send a new pasted message landing on reused id turn-2.
  await setTurns(page, [
    { id: 'turn-0', mine: 'Session C start', reply: 'ok' },
    { id: 'turn-1', mine: 'Session C next', reply: 'ok' },
  ])
  await page.evaluate(() => window.collideChat.setNextTurnId('turn-2'))
  expect(await pasteText(page, longB)).toBe(true)
  await box(page).fill('Session C note')
  await box(page).press('Enter')
  await expect(log(page).getByRole('group', { name: 'Pasted 120 lines' })).toBeVisible()
  await expect(log(page).getByText('Session C note', { exact: true })).toBeVisible()
})

test('failed sends keep folded paste chips and leave no stale chip match for a later plain-text send', async ({
  openFake,
}) => {
  const page = await openFake(world(0))
  const long = logLines(240)
  const full = `${long}\n\nCheck this`

  expect(await pasteText(page, long)).toBe(true)
  await box(page).fill('Check this')

  // Deferred send keeps the chip visible while in flight, and keeps both text and chip on rejection.
  await page.evaluate(() => window.collideChat.setSendMode('hold'))
  await box(page).press('Enter')
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await expect(box(page)).toHaveValue('Check this')
  await page.evaluate(() => window.collideChat.settlePending(false))
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await expect(box(page)).toHaveValue('Check this')

  // Immediate async rejection also keeps the chip and text.
  await page.evaluate(() => window.collideChat.setSendMode('reject'))
  await box(page).press('Enter')
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await expect(box(page)).toHaveValue('Check this')

  // Synchronous false and resolved false also preserve chips and text.
  await page.evaluate(() => window.collideChat.setSendMode('false'))
  await box(page).press('Enter')
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await expect(box(page)).toHaveValue('Check this')

  await page.evaluate(() => window.collideChat.setSendMode('sync-false'))
  await box(page).press('Enter')
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await expect(box(page)).toHaveValue('Check this')

  // Remove the chip and send the exact same composed text as plain text: no stale pendingSentRef match may fold it.
  await page.locator('.chat-foot').getByRole('button', { name: 'Take out' }).click()
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await page.evaluate(() => window.collideChat.setSendMode('accept'))
  await box(page).fill(full)
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([full])
  await expect(log(page).getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await expect(log(page).getByText('Check this')).toBeVisible()
})

test('a failed paste-only send keeps the chip for retry and succeeds when accepted', async ({ openFake }) => {
  const page = await openFake(world(0))
  const long = logLines(240)

  expect(await pasteText(page, long)).toBe(true)
  await page.evaluate(() => window.collideChat.setSendMode('reject'))
  await box(page).press('Enter')
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()

  // Retry succeeds with deferred acceptance: chip clears only once accepted.
  await page.evaluate(() => window.collideChat.setSendMode('hold'))
  await box(page).press('Enter')
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  await page.evaluate(() => window.collideChat.settlePending(true))
  await expect(page.locator('.chat-foot').getByRole('group', { name: 'Pasted 240 lines' })).toHaveCount(0)
  await expect(log(page).getByRole('group', { name: 'Pasted 240 lines' })).toBeVisible()
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([long])
})

interface SyntheticFile {
  name: string
  type: string
  size?: number
  fillByte?: number
  content?: string
  base64?: string
}

// Valid 1x1 transparent PNG so browser thumbnail decoding reports naturalWidth > 0.
const PNG_1X1_BASE64 =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='

const dropFiles = (page: Page, files: SyntheticFile[]) =>
  log(page).evaluate((el, items) => {
    const dataTransfer = new DataTransfer()
    for (const item of items) {
      const data =
        item.base64 !== undefined
          ? Uint8Array.from(atob(item.base64), (c) => c.charCodeAt(0))
          : item.size !== undefined
            ? new Uint8Array(item.size).fill(item.fillByte ?? 0)
            : (item.content ?? 'sample')
      dataTransfer.items.add(new File([data], item.name, { type: item.type }))
    }
    el.dispatchEvent(new DragEvent('dragenter', { dataTransfer, bubbles: true, cancelable: true }))
    el.dispatchEvent(new DragEvent('dragover', { dataTransfer, bubbles: true, cancelable: true }))
    el.dispatchEvent(new DragEvent('drop', { dataTransfer, bubbles: true, cancelable: true }))
  }, files)

const pasteFiles = (page: Page, files: SyntheticFile[]) =>
  box(page).evaluate((el: HTMLTextAreaElement, items) => {
    el.focus()
    const clipboardData = new DataTransfer()
    for (const item of items) {
      const data =
        item.base64 !== undefined
          ? Uint8Array.from(atob(item.base64), (c) => c.charCodeAt(0))
          : item.size !== undefined
            ? new Uint8Array(item.size)
            : (item.content ?? 'sample')
      clipboardData.items.add(new File([data], item.name, { type: item.type }))
    }
    const event = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })
    el.dispatchEvent(event)
    return event.defaultPrevented
  }, files)

const expectLoadedDataUrlImage = async (img: ReturnType<Page['locator']>) => {
  await expect(img).toBeVisible()
  await expect(img).toHaveAttribute('src', /^data:image\//)
  await expect
    .poll(() => img.evaluate((el) => (el as HTMLImageElement).naturalWidth))
    .toBeGreaterThan(0)
}

test('dropping a file and a picture on the chat shows them with names and sends them', async ({ openFake }) => {
  const page = await openFake(world(0))
  await dropFiles(page, [
    { name: 'screen.png', type: 'image/png', base64: PNG_1X1_BASE64 },
    { name: 'error.log', type: 'text/plain', content: 'boom' },
  ])

  const foot = page.locator('.chat-foot')
  await expect(foot.getByRole('group', { name: 'screen.png' })).toBeVisible()
  await expectLoadedDataUrlImage(foot.getByRole('group', { name: 'screen.png' }).locator('img'))
  await expect(foot.getByRole('group', { name: 'error.log' })).toBeVisible()

  await box(page).fill('Take a look')
  await box(page).press('Enter')

  expect(await page.evaluate(() => window.collideChat.sent())).toEqual(['Take a look'])
  expect(await page.evaluate(() => window.collideChat.sentAttachments())).toEqual([
    [
      { name: 'screen.png', kind: 'image', mimeType: 'image/png', size: 68 },
      { name: 'error.log', kind: 'file', mimeType: 'text/plain', size: 4 },
    ],
  ])
  await expect(foot.getByRole('group', { name: 'screen.png' })).toHaveCount(0)
  await expect(foot.getByRole('group', { name: 'error.log' })).toHaveCount(0)

  const sentImg = log(page).getByRole('group', { name: 'screen.png' })
  const sentFile = log(page).getByRole('group', { name: 'error.log' })
  await expect(sentImg).toBeVisible()
  await expectLoadedDataUrlImage(sentImg.locator('img'))
  await expect(sentImg.getByRole('button', { name: /Take out/ })).toHaveCount(0)
  await expect(sentFile).toBeVisible()
  await expect(log(page).getByText('Take a look', { exact: true })).toBeVisible()
})

test('pasting a picture or a file attaches it and can send with no text', async ({ openFake }) => {
  const page = await openFake(world(0))
  expect(await pasteFiles(page, [{ name: '', type: 'image/png', base64: PNG_1X1_BASE64 }])).toBe(true)

  const foot = page.locator('.chat-foot')
  await expect(foot.getByRole('group', { name: 'pasted-image.png' })).toBeVisible()
  await expectLoadedDataUrlImage(foot.getByRole('group', { name: 'pasted-image.png' }).locator('img'))

  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([''])
  expect(await page.evaluate(() => window.collideChat.sentAttachments())).toEqual([
    [{ name: 'pasted-image.png', kind: 'image', mimeType: 'image/png', size: 68 }],
  ])
  await expect(foot.getByRole('group', { name: 'pasted-image.png' })).toHaveCount(0)
  await expect(log(page).getByRole('group', { name: 'pasted-image.png' })).toBeVisible()
  await expectLoadedDataUrlImage(log(page).getByRole('group', { name: 'pasted-image.png' }).locator('img'))
})

test('an attached file can be taken out before sending', async ({ openFake }) => {
  const page = await openFake(world(0))
  const sendButton = page.getByRole('button', { name: 'Send the message' })

  await dropFiles(page, [
    { name: 'keep.txt', type: 'text/plain', content: 'keep' },
    { name: 'drop-me.txt', type: 'text/plain', content: 'remove' },
  ])
  const foot = page.locator('.chat-foot')
  await expect(sendButton).toHaveAttribute('aria-disabled', 'false')

  await foot.getByRole('button', { name: 'Take out drop-me.txt' }).click()
  await expect(foot.getByRole('group', { name: 'drop-me.txt' })).toHaveCount(0)
  await expect(foot.getByRole('group', { name: 'keep.txt' })).toBeVisible()

  // Sending only sends what was kept.
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sentAttachments())).toEqual([
    [{ name: 'keep.txt', kind: 'file', mimeType: 'text/plain', size: 4 }],
  ])

  // Taking out the only attachment disables Send again.
  await pasteFiles(page, [{ name: 'only.txt', type: 'text/plain', content: 'only' }])
  await expect(sendButton).toHaveAttribute('aria-disabled', 'false')
  await foot.getByRole('button', { name: 'Take out only.txt' }).click()
  await expect(foot.getByRole('group', { name: 'only.txt' })).toHaveCount(0)
  await expect(sendButton).toHaveAttribute('aria-disabled', 'true')
  await expect(box(page)).toBeFocused()
})

test('a refused file or oversized picture is rejected before sending with the reason', async ({ openFake }) => {
  const page = await openFake(world(0))
  const sendButton = page.getByRole('button', { name: 'Send the message' })
  const foot = page.locator('.chat-foot')

  await dropFiles(page, [
    { name: 'clip.mp4', type: 'video/mp4', content: 'video' },
    { name: 'huge.png', type: 'image/png', size: 5 * 1024 * 1024 + 1 },
  ])

  const alert = foot.getByRole('alert')
  await expect(alert).toBeVisible()
  await expect(alert).toContainText('clip.mp4')
  await expect(alert).toContainText('video/mp4')
  await expect(alert).toContainText('huge.png')
  await expect(alert).toContainText('5.0 MB')
  await expect(foot.getByRole('group', { name: 'clip.mp4' })).toHaveCount(0)
  await expect(foot.getByRole('group', { name: 'huge.png' })).toHaveCount(0)
  await expect(sendButton).toHaveAttribute('aria-disabled', 'true')

  // Dismissing clears the refusal notice.
  await alert.getByRole('button', { name: 'Dismiss clip.mp4' }).click()
  await expect(alert).not.toContainText('clip.mp4')
  await expect(alert).toContainText('huge.png')

  // A valid file can still be pasted and sent; refusal is cleared on successful send.
  await pasteFiles(page, [{ name: 'ok.md', type: 'text/markdown', content: '# ok' }])
  await expect(foot.getByRole('group', { name: 'ok.md' })).toBeVisible()
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sentAttachments())).toEqual([
    [{ name: 'ok.md', kind: 'file', mimeType: 'text/markdown', size: 4 }],
  ])
  await expect(alert).toHaveCount(0)
})

test('a failed send keeps attached files in the box for retry', async ({ openFake }) => {
  const page = await openFake(world(0))
  await dropFiles(page, [{ name: 'retry.png', type: 'image/png', content: 'img' }])
  await page.evaluate(() => window.collideChat.setSendMode('reject'))
  await box(page).press('Enter')
  const foot = page.locator('.chat-foot')
  await expect(foot.getByRole('group', { name: 'retry.png' })).toBeVisible()

  await page.evaluate(() => window.collideChat.setSendMode('accept'))
  await box(page).press('Enter')
  await expect(foot.getByRole('group', { name: 'retry.png' })).toHaveCount(0)
  await expect(log(page).getByRole('group', { name: 'retry.png' })).toBeVisible()
})

test('refuses a batch whose combined size exceeds the RPC-safe limit before sending', async ({ openFake }) => {
  const page = await openFake(world(0))
  const foot = page.locator('.chat-foot')

  await dropFiles(page, [
    { name: 'first.txt', type: 'text/plain', size: 3 * 1024 * 1024, fillByte: 0x61 },
    { name: 'second.txt', type: 'text/plain', size: 3 * 1024 * 1024, fillByte: 0x61 },
  ])
  await expect(foot.getByRole('group', { name: 'first.txt' })).toBeVisible()
  await expect(foot.getByRole('group', { name: 'second.txt' })).toHaveCount(0)
  await expect(foot.getByRole('alert')).toContainText('second.txt')
  await expect(foot.getByRole('alert')).toContainText('5.0 MB')
})

test('refuses a disguised binary text file inline on attach and accepts a valid SVG', async ({ openFake }) => {
  const page = await openFake(world(0))
  const foot = page.locator('.chat-foot')
  const sendButton = page.getByRole('button', { name: 'Send the message' })

  await dropFiles(page, [
    { name: 'fake.txt', type: 'text/plain', base64: btoa('abc\0def') },
    { name: 'bad.svg', type: 'image/svg+xml', base64: btoa('<svg>\0</svg>') },
  ])
  const alert = foot.getByRole('alert')
  await expect(alert).toBeVisible()
  await expect(alert).toContainText('fake.txt')
  await expect(alert).toContainText('binary file')
  await expect(alert).toContainText('bad.svg')
  await expect(foot.getByRole('group', { name: 'fake.txt' })).toHaveCount(0)
  await expect(foot.getByRole('group', { name: 'bad.svg' })).toHaveCount(0)
  await expect(sendButton).toHaveAttribute('aria-disabled', 'true')

  // Valid SVG with image/svg+xml MIME type attaches as a text file chip and sends cleanly.
  await dropFiles(page, [{ name: 'icon.svg', type: 'image/svg+xml', content: '<svg></svg>' }])
  await expect(foot.getByRole('group', { name: 'icon.svg' })).toBeVisible()
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sentAttachments())).toEqual([
    [{ name: 'icon.svg', kind: 'file', mimeType: 'image/svg+xml', size: 11 }],
  ])
  await expect(alert).toHaveCount(0)
})

test('daemon-formatted transcript entries match pending chips and hide raw staged paths', async ({ openFake }) => {
  const page = await openFake(world(0))
  await page.evaluate(() => window.collideChat.setFormatNote(true))
  await dropFiles(page, [
    { name: 'shot.png', type: 'image/png', base64: PNG_1X1_BASE64 },
    { name: 'trace.log', type: 'text/plain', content: 'err' },
  ])
  await box(page).fill('Look at this')
  await box(page).press('Enter')

  const sentImg = log(page).getByRole('group', { name: 'shot.png' })
  await expect(sentImg).toBeVisible()
  await expectLoadedDataUrlImage(sentImg.locator('img'))
  await expect(log(page).getByRole('group', { name: 'trace.log' })).toBeVisible()
  await expect(log(page).getByText('Look at this', { exact: true })).toBeVisible()
  await expect(log(page)).not.toContainText('/data/attachments/r1/m1/')
})

test('text-only MessageBox without onSendParts refuses dropped and pasted files', async ({ openFake }) => {
  const page = await openFake('two-boards&chat=0&textonly=1')
  const foot = page.locator('.chat-foot')
  await pasteFiles(page, [{ name: 'notes.txt', type: 'text/plain', content: 'hello' }])
  await expect(foot.getByRole('group', { name: 'notes.txt' })).toHaveCount(0)
  await expect(foot.getByRole('alert')).toContainText('notes.txt')
  await expect(foot.getByRole('alert')).toContainText('only accepts text')
  await expect(page.getByRole('button', { name: 'Send the message' })).toHaveAttribute('aria-disabled', 'true')

  // Dropping a file on a text-only MessageBox is also refused without adding a chip.
  await foot.evaluate((el) => {
    const dataTransfer = new DataTransfer()
    dataTransfer.items.add(new File(['drop'], 'dropped.txt', { type: 'text/plain' }))
    el.dispatchEvent(new DragEvent('dragover', { dataTransfer, bubbles: true, cancelable: true }))
    el.dispatchEvent(new DragEvent('drop', { dataTransfer, bubbles: true, cancelable: true }))
  })
  await expect(foot.getByRole('group', { name: 'dropped.txt' })).toHaveCount(0)
  await expect(foot.getByRole('alert')).toContainText('dropped.txt')
  await expect(page.getByRole('button', { name: 'Send the message' })).toHaveAttribute('aria-disabled', 'true')
})

test('typing @ opens mentions, narrows as typed, picks by keyboard, sends id or path, and opens by name', async ({
  openFake,
}) => {
  const page = await openFake(world(0))
  const list = page.getByRole('listbox', { name: 'Mention a task, run or file' })

  await box(page).click()
  await box(page).pressSequentially('Check @')
  await expect(list).toBeVisible()
  await expect(list.getByRole('option')).toHaveCount(5)

  await box(page).pressSequentially('build')
  await expect(list.getByRole('option')).toHaveCount(1)
  await expect(list.getByRole('option')).toContainText('Build one chat')

  // Enter picks the highlighted mention without sending.
  await box(page).press('Enter')
  await expect(list).toBeHidden()
  await expect(box(page)).toHaveValue('Check @Build one chat ')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([])

  // ArrowDown and Tab pick a second mention (file).
  await box(page).pressSequentially('and @chat')
  await expect(list).toBeVisible()
  await box(page).press('ArrowDown')
  await expect(list.getByRole('option', { selected: true })).toContainText('Chat.tsx')
  await box(page).press('Tab')
  await expect(list).toBeHidden()
  await expect(box(page)).toHaveValue('Check @Build one chat and @Chat.tsx ')

  // Also mention a run with ArrowUp wrapping to the bottom of a narrowed list.
  await box(page).pressSequentially('via @run')
  await expect(list.getByRole('option')).toHaveCount(1)
  await box(page).press('ArrowUp')
  await box(page).press('Enter')
  await expect(box(page)).toHaveValue('Check @Build one chat and @Chat.tsx via @Chat polish run ')

  // Sending gives the agent the ids and path, while showing names in the message that open on press.
  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual([
    'Check ts-0545-ch and app/src/chat/Chat.tsx via run-42',
  ])

  const sentTask = log(page).getByRole('button', { name: 'Open Task: Build one chat' })
  const sentFile = log(page).getByRole('button', { name: 'Open File: Chat.tsx' })
  const sentRun = log(page).getByRole('button', { name: 'Open Run: Chat polish run' })
  await expect(sentTask).toBeVisible()
  await expect(sentFile).toBeVisible()
  await expect(sentRun).toBeVisible()
  await expect(log(page)).not.toContainText('ts-0545-ch')
  await expect(log(page)).not.toContainText('app/src/chat/Chat.tsx')
  await expect(log(page)).not.toContainText('run-42')

  await sentTask.click()
  await sentFile.press('Enter')
  expect(await page.evaluate(() => window.collideChat.openedMentions())).toEqual([
    { kind: 'task', ref: 'ts-0545-ch', name: 'Build one chat', detail: 'ts-0545-ch' },
    { kind: 'file', ref: 'app/src/chat/Chat.tsx', name: 'Chat.tsx', detail: 'app/src/chat/Chat.tsx' },
  ])
})

test('an @ inside an email address opens nothing, and Escape closes mentions without shrinking the large box', async ({
  openFake,
}) => {
  const page = await openFake(world(0))
  const list = page.getByRole('listbox', { name: 'Mention a task, run or file' })

  await box(page).click()
  await box(page).pressSequentially('Mail alice@example.com')
  await expect(list).toBeHidden()

  // Escape closes the mention picker first and leaves the large box open.
  await page.getByRole('button', { name: 'Write in a larger box' }).click()
  await expect(page.locator('.chat-foot')).toHaveAttribute('data-chat', 'large')
  await box(page).pressSequentially(' @chat')
  await expect(list).toBeVisible()
  await box(page).press('Escape')
  await expect(list).toBeHidden()
  await expect(page.locator('.chat-foot')).toHaveAttribute('data-chat', 'large')
  await box(page).press('Escape')
  await expect(page.locator('.chat-foot')).not.toHaveAttribute('data-chat', 'large')
})

test('picking an exact-match mention before whitespace does not leave a stale caret', async ({ openFake }) => {
  const page = await openFake(world(0))
  const list = page.getByRole('listbox', { name: 'Mention a task, run or file' })

  await box(page).click()
  await box(page).pressSequentially('@Chat.tsx ')
  await box(page).press('ArrowLeft')
  await expect(list).toBeVisible()
  await expect(list.getByRole('option', { selected: true })).toContainText('Chat.tsx')

  await box(page).press('Enter')
  await expect(list).toBeHidden()
  await expect(box(page)).toHaveValue('@Chat.tsx ')

  await box(page).press('ArrowRight')
  await box(page).pressSequentially('hi')
  await expect(box(page)).toHaveValue('@Chat.tsx hi')
  expect(await box(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBe('@Chat.tsx hi'.length)

  await box(page).press('Enter')
  expect(await page.evaluate(() => window.collideChat.sent())).toEqual(['app/src/chat/Chat.tsx hi'])
  await expect(log(page).getByRole('button', { name: 'Open File: Chat.tsx' })).toBeVisible()
})

test('clicking the mention picker empty state, padding, or scrollbar keeps it open and focused', async ({
  openFake,
}) => {
  const page = await openFake(world(0))
  const list = page.getByRole('listbox', { name: 'Mention a task, run or file' })

  // Empty-state text and container padding.
  await box(page).click()
  await box(page).pressSequentially('@zzzz-no-match')
  await expect(list).toBeVisible()
  await list.getByText('No matching tasks, runs or files.').click()
  await expect(list).toBeVisible()
  await expect(box(page)).toBeFocused()

  await list.click({ position: { x: 2, y: 2 } })
  await expect(list).toBeVisible()
  await expect(box(page)).toBeFocused()

  // Overflowing list: padding and scrollbar area clicks keep the picker open and textarea focused.
  await page.evaluate(() => {
    window.collideChat.setMentions(
      Array.from({ length: 20 }, (_, i) => ({
        kind: 'file' as const,
        ref: `app/src/file-${i}.ts`,
        name: `file-${i}.ts`,
        detail: `app/src/file-${i}.ts`,
      })),
    )
  })
  await box(page).fill('@')
  await expect(list).toBeVisible()
  await expect.poll(() => list.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true)

  const bounds = (await list.boundingBox())!
  await page.mouse.click(bounds.x + bounds.width - 3, bounds.y + bounds.height / 2)
  await expect(list).toBeVisible()
  await expect(box(page)).toBeFocused()

  await list.evaluate((el) => {
    el.scrollTop = 120
  })
  expect(await list.evaluate((el) => el.scrollTop)).toBeGreaterThan(0)
})
