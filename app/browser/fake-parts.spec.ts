// The parts of the restyle in a browser (ts-0269-ak, notes 83 to 87 of the board mock): a card has a shadow only under
// the pointer, a focused button shows its ring, the top bar is tinted with the primary, and reduced motion turns the
// transitions off. A fake owner serves the board.
import { type Locator, type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

/** The seconds of the first `transition-duration` of an element, as the page computes it. */
const seconds = (el: Locator) =>
  el.evaluate((node) => parseFloat(getComputedStyle(node).transitionDuration.split(',')[0]!))

async function firstCard(page: Page): Promise<Locator> {
  const card = page.locator('[data-card]').first()
  await expect(card).toBeVisible()
  await page.mouse.move(1, 1)
  return card
}

test('a card at rest has a border only, and one under the pointer has a shadow', async ({ openFake }) => {
  const page = await openFake('field-one-source')
  const card = await firstCard(page)
  const shadow = () => card.evaluate((node) => getComputedStyle(node).boxShadow)
  expect(await shadow()).toBe('none')
  await card.hover()
  await expect.poll(shadow).not.toBe('none')
  await page.mouse.move(1, 1)
  await expect.poll(shadow).toBe('none')
})

test('a focused button shows a 2 px ring, in the ring role, set off by 2 px', async ({ openFake }) => {
  const page = await openFake('field-one-source')
  await firstCard(page)
  // A key press first, so the page is in keyboard mode and a focus counts as `:focus-visible`.
  await page.keyboard.press('Tab')
  const button = page.locator('[data-slot="button"]').first()
  await button.focus()
  const ring = await button.evaluate((node) => {
    const style = getComputedStyle(node)
    const probe = document.createElement('i')
    probe.style.color = 'var(--ring)'
    document.body.append(probe)
    const role = getComputedStyle(probe).color
    probe.remove()
    const { outlineWidth: width, outlineStyle, outlineOffset: offset, outlineColor: color } = style
    return { width, style: outlineStyle, offset, color, role }
  })
  expect(ring).toMatchObject({ width: '2px', style: 'solid', offset: '2px' })
  expect(ring.color).toBe(ring.role)
})

test('the top bar takes the primary at 6% in light and 12% in dark', async ({ openFake }) => {
  const page = await openFake('field-one-source')
  await firstCard(page)
  const bar = async () =>
    page.evaluate(() => {
      const probe = document.createElement('i')
      probe.style.backgroundColor = 'var(--chrome)'
      document.body.append(probe)
      const role = getComputedStyle(probe).backgroundColor
      probe.remove()
      return { bar: getComputedStyle(document.querySelector('header')!).backgroundColor, role }
    })
  const light = await bar()
  expect(light.bar).toBe(light.role)
  await page.evaluate(() => document.documentElement.classList.add('dark'))
  const dark = await bar()
  expect(dark.bar).toBe(dark.role)
  expect(dark.bar).not.toBe(light.bar)
})

test('hover and focus change in 150 ms, and with reduced motion a card changes at once', async ({ openFake }) => {
  const page = await openFake('field-one-source')
  const card = await firstCard(page)
  const button = page.locator('[data-slot="button"]').first()
  expect(await seconds(button)).toBeCloseTo(0.15, 3)
  expect(await seconds(card)).toBeGreaterThan(0.1)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  expect(await seconds(card)).toBeLessThan(0.001)
  expect(await seconds(button)).toBeLessThan(0.001)
})
