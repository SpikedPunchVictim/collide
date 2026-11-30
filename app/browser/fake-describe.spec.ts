// The Describe box in Chrome over a fake owner (ts-0232-fj): a clicked example puts its words in the input before it
// describes, as the Ask box's examples do. The test plays the daemon's side: `ask.start` is answered and nothing more.
// The same box through a real daemon is `bridge-describe.spec.ts`.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const bar = (page: Page) => page.getByRole('region', { name: 'Filters' })
const asks = (page: Page) => page.evaluate(() => window.collideFake.callsTo('ask.start') as { request: string }[])

test('an example puts its words in the input, and the input shows them while the ask runs', async ({ openFake }) => {
  const page = await openFake('field-ask')
  const input = bar(page).getByRole('textbox', { name: 'Describe what to show' })
  await input.fill('words typed before')
  await bar(page).getByRole('button', { name: 'tracker items being worked on' }).click()
  await expect(input).toHaveValue('tracker items being worked on')
  await expect.poll(async () => (await asks(page)).length).toBe(1)
  await expect(bar(page)).toContainText('to write this as a view')
  await expect(input).toHaveValue('tracker items being worked on')
  const sent = await asks(page)
  expect(sent, 'it described once').toHaveLength(1)
  expect(sent[0].request.endsWith('\ntracker items being worked on'), 'the words are the last line').toBe(true)
})
