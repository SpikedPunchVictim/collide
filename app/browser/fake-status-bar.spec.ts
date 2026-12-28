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

test('models are sorted by speed, one is used for Build, and the launch dialog says so', async ({ openFake }) => {
  const page = await openFake('run-follow-ups')
  const bar = page.getByRole('contentinfo', { name: 'Status bar' })
  await bar.getByRole('button', { name: /today/ }).click()
  const compare = page.getByRole('region', { name: 'Compare models' })

  await compare.getByRole('button', { name: 'Cost a step' }).click()
  await expect(compare.getByRole('row').nth(1)).toContainText('claude-sonnet')
  await compare.getByRole('button', { name: 'Tokens per second' }).click()
  await expect(compare.getByRole('row').nth(1)).toContainText('90 (90 to 90)')

  await compare.getByRole('row', { name: /claude-opus/ }).getByRole('button', { name: 'Use for Build' }).click()
  await expect(compare.getByRole('row', { name: /claude-opus/ })).toContainText('Set for Build')
  await page.keyboard.press('Escape')

  await page.getByText('Document the flags').first().click()
  await page.getByRole('button', { name: 'Launch the task…' }).click()
  await expect(page.getByRole('dialog').filter({ hasText: 'Start run' })).toContainText('build → claude-opus')
})
