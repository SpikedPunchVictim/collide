// The status bar and its metrics sheet (ts-0564-sb), in Chrome over a fake owner with a fake sampler.
import { expect, test } from './support/fixtures.ts'

test('the sheet rises over an open task panel, closes three ways, and the choice of items is kept', async ({
  openFake,
}) => {
  const page = await openFake('run-terminal')
  const bar = page.getByRole('contentinfo', { name: 'Status bar' })
  const sheet = page.getByRole('dialog', { name: 'Metrics sheet' })
  await page.getByText('Fetch the crate').first().click()
  const panel = page.locator('.drawer-in')
  await expect(panel).toBeVisible()

  const cpu = bar.getByRole('button', { name: /^CPU/ })
  await cpu.click()
  await expect(sheet).toBeVisible()
  await sheet.getByRole('button', { name: 'Branches' }).click()
  await page.keyboard.press('Escape')
  await expect(sheet).toBeHidden()
  await expect(panel).toBeVisible()

  await cpu.click()
  await cpu.click()
  await expect(sheet).toBeHidden()
  await expect(panel).toBeVisible()

  await cpu.click()
  await page.getByRole('banner').click({ position: { x: 4, y: 4 } })
  await expect(sheet).toBeHidden()
  await expect(panel).toBeVisible()

  await cpu.click()
  await sheet.getByRole('button', { name: 'disk', exact: true }).click()
  await page.reload()
  await expect(bar.getByRole('button', { name: /^CPU/ })).toBeVisible()
  await expect(bar.getByRole('button', { name: /^Disk/ })).toHaveCount(0)
})

test('Usage opens from the bar, takes another range and grouping, and is read by keyboard', async ({ openFake }) => {
  const page = await openFake('run-terminal')
  const bar = page.getByRole('contentinfo', { name: 'Status bar' })
  await bar.getByRole('button', { name: /today/ }).click()
  const sheet = page.getByRole('dialog', { name: 'Metrics sheet' })
  await expect(sheet.getByRole('region', { name: 'Limits' })).toContainText('Claude has reported no limit.')

  await sheet.getByRole('button', { name: '30 days' }).click()
  await sheet.getByRole('button', { name: 'workflow' }).click()
  await expect(sheet.getByRole('cell', { name: 'collide/quick' })).toBeVisible()

  const columns = sheet.getByRole('group', { name: /^Usage over time/ }).getByRole('button')
  await expect(columns).toHaveCount(30)
  await columns.last().focus()
  await page.keyboard.press('ArrowLeft')
  await expect(columns.nth(28)).toBeFocused()
  await expect(columns.nth(28)).toHaveAccessibleName(/\$2\.00/)
})
