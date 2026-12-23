// The Appearance choice in Chrome over a fake owner (ts-0534-dm).
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const LIGHT = 'rgb(244, 244, 246)'
const DARK = 'rgb(22, 22, 26)'

const choose = async (page: Page, name: string) => {
  const button = page.getByRole('group', { name: 'Appearance' }).getByRole('button', { name })
  await button.click()
  await expect(button).toHaveAttribute('aria-pressed', 'true')
}

test('the window follows the system until a scheme is picked, and keeps the pick', async ({ openFake }) => {
  const page = await openFake('field-one-source', (opened) => opened.emulateMedia({ colorScheme: 'dark' }))
  const body = page.locator('body')
  await expect(body).toHaveCSS('background-color', DARK)
  await page.emulateMedia({ colorScheme: 'light' })
  await expect(body).toHaveCSS('background-color', LIGHT)

  await page.getByRole('button', { name: 'Settings' }).click()
  await choose(page, 'Always dark')
  await expect(body).toHaveCSS('background-color', DARK)
  // Kept, and drawn by the script of the page's head, before the app is up.
  await page.route('**/*.js', (route) => (route.request().url().endsWith('/appearance.js') ? route.continue() : route.abort()))
  await page.reload()
  await expect(page.locator('html')).toHaveClass(/dark/)
  await page.unroute('**/*.js')
  await page.reload()
  await expect(body).toHaveCSS('background-color', DARK)

  await page.getByRole('button', { name: 'Settings' }).click()
  await choose(page, 'Always light')
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect(body).toHaveCSS('background-color', LIGHT)
  await choose(page, 'Match my system')
  await expect(body).toHaveCSS('background-color', DARK)
})
