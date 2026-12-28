// One main way to ask an agent (ts-0572-oa): the four jobs, each from its place, by keyboard only.
import { type Locator } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { askButton } from './support/pages.ts'

async function press(target: Locator) {
  await target.focus()
  await target.press('Enter')
}

test('the Desk, and an ask to change the view, open from the one button of the top bar', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await expect(page.getByRole('button', { name: 'Ask an agent' })).toHaveCount(0)
  await press(page.getByRole('button', { name: /^The Desk/ }))
  await expect(page.getByRole('region', { name: 'The Desk' })).toBeVisible()
  await press(askButton(page))
  const box = page.getByRole('dialog', { name: 'Ask an agent' })
  await expect(box).toBeInViewport({ ratio: 1 })
  await box.getByRole('textbox', { name: 'Ask' }).press('Escape')
  await expect(box).toBeHidden()
})

test('a filter from words is typed beside the filters, with the dock shut', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  const input = page.getByRole('textbox', { name: 'Describe what to show' })
  await input.focus()
  await input.pressSequentially('ready tasks')
  await input.press('Enter')
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ask.start').length)).toBe(1)
})

test('a run is started from a prompt on the Overview, with the dock shut', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await press(page.getByRole('button', { name: /^Overview/ }))
  await press(page.getByRole('button', { name: 'New quick prompt' }).first())
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await press(page.getByRole('button', { name: 'Start the run', exact: true }))
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('run.start').length)).toBe(1)
})
