// The output pane on the Overview over a fake owner (ts-0402-zz): an agent's hostile output shows as text and loads, runs and
// opens nothing, and a long log opens at its newest page and loads the older ones on request.
import { ELSEWHERE, PWNED } from '../test/support/hostile.ts'
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

test('hostile output is text, and the log pages back', async ({ openFake }) => {
  const requests: string[] = []
  const dialogs: string[] = []
  const page = await openFake('hostile-text', (opened) => {
    opened.on('request', (request) => requests.push(request.url()))
    opened.on('dialog', (dialog) => {
      dialogs.push(dialog.message())
      void dialog.dismiss()
    })
  })
  await showOverview(page)
  await page.getByRole('tab', { name: 'Workflow' }).click()
  await page.getByRole('button', { name: 'Tool calls', exact: true }).click()
  const output = page.getByRole('list', { name: 'Agent output' })
  const newest = output.getByRole('listitem').last()
  await expect(newest).toContainText(`<script>window.${PWNED} = 'script'</script>`)
  await expect(newest).toContainText('\\u001b[31mred\\u001b[0m')
  await expect(newest).toContainText('\\u202etxt.exe')
  await expect(newest).toContainText('10000000 more bytes not shown')
  await expect(output.locator('a, img, script')).toHaveCount(0)
  // The long line wraps in its column, and the page is no wider than the window.
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0)

  await expect(output.getByRole('listitem')).toHaveCount(200)
  const older = page.getByRole('button', { name: 'Load older output' })
  await older.click()
  await expect(output.getByRole('listitem')).toHaveCount(391)
  await expect(output.getByText('system/thinking_tokens').first()).toBeHidden()
  await output.getByText('10 status lines').click()
  await expect(output.getByText('system/thinking_tokens')).toHaveCount(10)
  await expect(output.getByText('system/thinking_tokens').first()).toBeVisible()
  await older.click()
  await expect(output.getByRole('listitem')).toHaveCount(441)
  await expect(older).toHaveCount(0)

  expect(await page.evaluate((name) => (window as unknown as Record<string, unknown>)[name], PWNED)).toBeUndefined()
  expect(requests.filter((url) => url.startsWith(ELSEWHERE))).toEqual([])
  expect(dialogs).toEqual([])
})

test('the pane stays at the newest line while the agent writes fast', async ({ openFake }) => {
  const page = await openFake('live-output')
  await showOverview(page)
  await page.getByRole('tab', { name: 'Workflow' }).click()
  await page.getByRole('button', { name: 'Tool calls', exact: true }).click()
  const output = page.getByRole('list', { name: 'Agent output' })
  await expect(output.getByRole('listitem').last()).toContainText('line 599')
  expect(await output.evaluate((list) => list.scrollHeight - list.scrollTop - list.clientHeight)).toBeLessThan(8)
  await expect(page.getByRole('button', { name: 'Jump to the newest output' })).toHaveCount(0)
})

test('a message goes to the working agent, and shows as sent and then as read', async ({ openFake }) => {
  const page = await openFake('talking-agent')
  await showOverview(page)
  await page.getByRole('tab', { name: 'Output' }).click()
  const output = page.getByRole('list', { name: 'Agent output' })
  if (process.env['OV_SHOT']) await page.waitForTimeout(800)
  if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/output.png` })
  await expect(output.getByText('line 119')).toBeInViewport()
  const box = page.getByRole('textbox', { name: 'Message the agent' })
  await expect(box).toBeInViewport()
  await output.evaluate((list) => list.scrollTo({ top: 0 }))
  await expect(page.getByRole('button', { name: 'Jump to the newest output' })).toBeVisible()

  await box.fill('Use the shorter name.')
  await box.press('Enter')
  const unread = page.getByRole('list', { name: 'Messages the agent has not read yet' })
  await expect(unread).toContainText('Use the shorter name.')
  await expect(box).toHaveValue('')
  await page.getByRole('button', { name: 'Jump to the newest output' }).click()
  await expect(output.getByRole('listitem').last()).toContainText('You, read by the agent Use the shorter name.')
  await expect(unread).toHaveCount(0)
  // A message to a working agent decides nothing, so nothing is offered to the instructions.
  await expect(page.getByRole('button', { name: 'Add to instructions' })).toHaveCount(0)

  await box.fill('too late')
  await box.press('Enter')
  await expect(page.getByRole('alert')).toContainText('is over')
  await expect(box).toHaveValue('too late')
})

test('a question answered from the Output tab is offered to the instructions, unless refused', async ({ openFake }) => {
  const page = await openFake('asking-agent')
  await showOverview(page)
  await page.getByRole('tab', { name: 'Output' }).click()
  const box = page.getByRole('textbox', { name: 'Answer the question' })
  const offer = page.getByRole('complementary', { name: 'Add to instructions' })

  await box.fill('too late')
  await box.press('Enter')
  await expect(page.getByRole('alert').filter({ hasText: 'was not sent' })).toBeVisible()
  await expect(offer).toHaveCount(0)

  await box.fill('The shorter one.')
  await box.press('Enter')
  await expect(offer).toContainText('Which name?: The shorter one.')
})
