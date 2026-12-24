// The look of the restyle over a fake owner (ts-0268-wz, notes 78 to 82 of the board mock): palette B in both themes,
// the three bundled typefaces loaded from the page's own origin, and the sizes of controls and corners.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

/** The value of a custom property on the root, as the page computes it. */
function rootVar(page: Page, name: string): Promise<string> {
  return page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name)
}

/** The page's own switch for dark is the `dark` class on the root. */
async function setDark(page: Page, dark: boolean): Promise<void> {
  await page.evaluate((on) => document.documentElement.classList.toggle('dark', on), dark)
}

test('--primary is palette B: indigo in light, a paler iris in dark', async ({ openFake }) => {
  const page = await openFake('tasks-one-source')
  await expect(page.getByRole('region', { name: 'Ready', exact: true })).toBeVisible()
  expect(await rootVar(page, '--primary')).toBe('#4f46d8')
  expect(await rootVar(page, '--background')).toBe('#f4f4f6')
  await setDark(page, true)
  expect(await rootVar(page, '--primary')).toBe('#bab6ff')
  expect(await rootVar(page, '--background')).toBe('#16161a')
})

test('the derived roles follow the switch: the page and a selected tint are drawn in the theme that is on', async ({
  openFake,
}) => {
  const page = await openFake('tasks-one-source')
  await expect(page.getByRole('region', { name: 'Ready', exact: true })).toBeVisible()
  const drawn = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor)
  expect(await drawn()).toBe('rgb(244, 244, 246)')
  await setDark(page, true)
  expect(await drawn()).toBe('rgb(22, 22, 26)')
  // `--primary-soft` is a mix of the accent over the card, so it is not the light mix once dark is on.
  const soft = () =>
    page.evaluate(() => {
      const probe = document.createElement('i')
      probe.style.backgroundColor = 'var(--primary-soft)'
      document.body.append(probe)
      const color = getComputedStyle(probe).backgroundColor
      probe.remove()
      return color
    })
  const dark = await soft()
  await setDark(page, false)
  expect(await soft()).not.toBe(dark)
})

test('a waiting box is ocean over the card, in light and in dark, with no orange in it', async ({ openFake }) => {
  const page = await openFake('tasks-one-source')
  const tint = () =>
    page.evaluate(() => {
      const probe = document.createElement('i')
      probe.style.backgroundColor = 'var(--ask-tint)'
      document.body.append(probe)
      // A mix is given back as fractions of one.
      const parts = getComputedStyle(probe).backgroundColor.match(/[\d.]+(?= |\)|,)/g)!.map(Number)
      probe.remove()
      return parts
    })
  for (const dark of [false, true]) {
    await setDark(page, dark)
    const [red, , blue] = await tint()
    expect(blue).toBeGreaterThan(red!)
  }
})

test('a card that asks for an answer is drawn as a waiting box', async ({ openFake }) => {
  const page = await openFake('overview')
  await showOverview(page)
  await page.getByRole('navigation', { name: 'Runs by project' }).getByRole('button', { name: /Fix the typo/ }).click()
  const card = page.locator('[data-slot="card"]', { hasText: 'Wants to run a command' }).first()
  await expect(card).toBeVisible()
  for (const dark of [false, true]) {
    await setDark(page, dark)
    const [drawn, role] = await card.evaluate((el) => {
      const probe = document.createElement('i')
      probe.style.backgroundColor = 'var(--ask-tint)'
      document.body.append(probe)
      const colours = [el, probe].map((each) => getComputedStyle(each).backgroundColor)
      probe.remove()
      return colours
    })
    expect(drawn).toBe(role)
    if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ask-${dark ? 'dark' : 'light'}.png` })
  }
})

test('the board is set in Source Sans 3, loaded from the page itself, with ligatures off', async ({ openFake }) => {
  const foreign: string[] = []
  const page = await openFake('tasks-one-source', (opened) => {
    opened.on('request', (request) => {
      const { hostname } = new URL(request.url())
      if (hostname !== '127.0.0.1') foreign.push(request.url())
    })
  })
  await expect(page.getByRole('region', { name: 'Ready', exact: true })).toBeVisible()
  const body = await page.evaluate(() => {
    const style = getComputedStyle(document.body)
    return { family: style.fontFamily, size: style.fontSize, ligatures: style.fontVariantLigatures }
  })
  expect(body.family.split(',')[0]).toBe('"Source Sans 3 Variable"')
  expect(body.size).toBe('14px')
  expect(body.ligatures).toBe('none')
  const loaded = await page.evaluate(async () => {
    const faces = await Promise.all([
      document.fonts.load('400 14px "Source Sans 3 Variable"'),
      document.fonts.load('600 16px "Space Grotesk Variable"'),
      document.fonts.load('400 13px "JetBrains Mono Variable"'),
    ])
    return {
      loaded: faces.map((list) => list.length > 0),
      check: document.fonts.check('400 14px "Source Sans 3 Variable"'),
    }
  })
  expect(loaded).toEqual({ loaded: [true, true, true], check: true })
  expect(foreign, 'no font, and nothing else, comes from another host').toEqual([])
  // The policy is `font-src 'self'`, which refuses a `data:` font: no face is written as one.
  const inlined = await page.evaluate(() =>
    [...document.styleSheets]
      .flatMap((sheet) => [...sheet.cssRules])
      .filter((rule) => rule instanceof CSSFontFaceRule && rule.cssText.includes('data:'))
      .map((rule) => rule.cssText.slice(0, 80)),
  )
  expect(inlined).toEqual([])
})

test('controls are 32 px high, small buttons 28, and chips and cards have their corners', async ({ openFake }) => {
  const page = await openFake('tasks-one-source')
  await expect(page.getByRole('region', { name: 'Ready', exact: true })).toBeVisible()
  const sizes = await page.evaluate(() => {
    const px = (el: Element | null, prop: 'height' | 'borderTopLeftRadius') =>
      el === null ? null : getComputedStyle(el)[prop]
    return {
      small: px(document.querySelector('[data-slot="button"][data-size="sm"]'), 'height'),
      field: px(document.querySelector('input[data-slot="input"]'), 'height'),
      card: px(document.querySelector('[data-card]'), 'borderTopLeftRadius'),
      chip: px(document.querySelector('button[aria-pressed]'), 'borderTopLeftRadius'),
    }
  })
  expect(sizes.small).toBe('28px')
  expect(sizes.card).toBe('8px')
  expect(sizes.chip).toBe('6px')
  if (sizes.field !== null) expect(sizes.field).toBe('32px')
})
