// The output pane on Tracks over a fake owner (ts-0402-zz): an agent's hostile output shows as text and loads, runs and
// opens nothing, and a long log opens at its newest page and loads the older ones on request.
import { ELSEWHERE, PWNED } from '../test/support/hostile.ts'
import { expect, test } from './support/fixtures.ts'
import { showTracks } from './support/pages.ts'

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
  await showTracks(page)
  const output = page.getByRole('list', { name: 'Agent output' })
  const newest = output.getByRole('listitem').last()
  await expect(newest).toContainText(`<script>window.${PWNED} = 'script'</script>`)
  await expect(newest).toContainText('\\u001b[31mred\\u001b[0m')
  await expect(newest).toContainText('\\u202etxt.exe')
  await expect(newest).toContainText('10000000 more bytes not shown')
  await expect(output.locator('a, img, script')).toHaveCount(0)

  await expect(output.getByRole('listitem')).toHaveCount(200)
  const older = page.getByRole('button', { name: 'Load older output' })
  await older.click()
  await expect(output.getByRole('listitem')).toHaveCount(400)
  await older.click()
  await expect(output.getByRole('listitem')).toHaveCount(450)
  await expect(older).toHaveCount(0)

  expect(await page.evaluate((name) => (window as unknown as Record<string, unknown>)[name], PWNED)).toBeUndefined()
  expect(requests.filter((url) => url.startsWith(ELSEWHERE))).toEqual([])
  expect(dialogs).toEqual([])
})
