// The Describe box in Chrome over a fake owner (ts-0232-fj, ts-0233-tq): the examples sit behind a Try button, and a
// chosen example puts its words in the input before it describes, as the Ask box's examples do. The test plays the
// daemon's side: `ask.start` is answered and nothing more.
// The same box through a real daemon is `bridge-describe.spec.ts`.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const bar = (page: Page) => page.getByRole('region', { name: 'Filters' })
const tryButton = (page: Page) => bar(page).getByRole('button', { name: 'Try an example', exact: true })
const examples = (page: Page) => page.getByRole('dialog', { name: 'Examples to try' })
const asks = (page: Page) => page.evaluate(() => window.collideFake.callsTo('ask.start') as { request: string }[])

test('an example puts its words in the input, and the input shows them while the ask runs', async ({ openFake }) => {
  const page = await openFake('field-ask')
  const input = bar(page).getByRole('textbox', { name: 'Describe what to show' })
  await input.fill('words typed before')
  await expect(bar(page).getByRole('button', { name: 'tracker items being worked on' })).toHaveCount(0)
  await tryButton(page).click()
  await expect(tryButton(page)).toHaveAttribute('aria-expanded', 'true')
  await expect(examples(page).getByRole('button')).toHaveCount(4)
  await examples(page).getByRole('button', { name: 'tracker items being worked on' }).click()
  await expect(examples(page)).toHaveCount(0)
  await expect(input).toHaveValue('tracker items being worked on')
  await expect.poll(async () => (await asks(page)).length).toBe(1)
  await expect(bar(page)).toContainText('to write this as a view')
  await expect(input).toHaveValue('tracker items being worked on')
  const sent = await asks(page)
  expect(sent, 'it described once').toHaveLength(1)
  expect(sent[0].request.endsWith('\ntracker items being worked on'), 'the words are the last line').toBe(true)
})

test('Escape closes the examples with nothing asked, and Try has the focus back', async ({ openFake }) => {
  const page = await openFake('field-ask')
  await tryButton(page).click()
  await expect(examples(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(examples(page)).toHaveCount(0)
  await expect(tryButton(page)).toHaveAttribute('aria-expanded', 'false')
  await expect(tryButton(page)).toBeFocused()
  expect(await asks(page), 'nothing was asked').toHaveLength(0)
})

test('a click outside closes the examples with nothing asked', async ({ openFake }) => {
  const page = await openFake('field-ask')
  await tryButton(page).click()
  await expect(examples(page)).toBeVisible()
  await bar(page).getByRole('textbox', { name: 'Describe what to show' }).click()
  await expect(examples(page)).toHaveCount(0)
  expect(await asks(page), 'nothing was asked').toHaveLength(0)
})

/** The properties the open popover's animation moves, read while it plays (slowed so the read cannot miss it). */
async function animatedProperties(page: Page): Promise<string[]> {
  // The page's policy refuses a style tag, and a constructed sheet is not one.
  await page.evaluate(() => {
    const slow = new CSSStyleSheet()
    slow.replaceSync('[data-slot="popover-content"] { animation-duration: 5s !important; }')
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, slow]
  })
  await tryButton(page).click()
  const open = examples(page)
  await expect(open).toBeVisible()
  return open.evaluate((element) => {
    const effects = element.getAnimations().map((each) => each.effect as KeyframeEffect)
    return [...new Set(effects.flatMap((effect) => effect.getKeyframes().flatMap((frame) => Object.keys(frame))))]
  })
}

test('the examples fade and scale in', async ({ openFake }) => {
  const page = await openFake('field-ask')
  expect(await animatedProperties(page)).toEqual(expect.arrayContaining(['opacity', 'transform']))
})

test('with reduced motion the examples only fade in', async ({ openFake }) => {
  const page = await openFake('field-ask')
  await page.emulateMedia({ reducedMotion: 'reduce' })
  const properties = await animatedProperties(page)
  expect(properties).toContain('opacity')
  expect(properties).not.toContain('transform')
})
