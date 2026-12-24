// An agent's terminal on the Overview, in Chrome over a fake owner and the built app's content policy (ts-0408-gp). The real
// daemon and shim are `host/tests/phases.rs`.
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

test('a terminal shows its colours under the strict policy, takes keys, and lets the keyboard out', async ({
  openFake,
}) => {
  const page = await openFake('run-terminal')
  const refused: string[] = []
  page.on('console', (message) => {
    if (message.text().includes('Content Security Policy')) refused.push(message.text())
  })
  await showOverview(page)
  await page.locator('[data-step="build"]').click()
  const pane = page.getByRole('region', { name: 'Terminal' })
  const red = pane.getByText('red words')
  await expect(red).toHaveCSS('color', 'rgb(200, 30, 40)')

  await pane.getByRole('textbox').focus()
  await page.keyboard.type('hello')
  await expect(pane.locator('.xterm-rows')).toContainText('> hello')

  await page.keyboard.press('Shift+Escape')
  await expect(pane).toBeFocused()
  await page.screenshot({ path: test.info().outputPath('terminal.png') })
  expect(refused).toEqual([])

  await page.getByRole('tab', { name: /^Tasks/ }).click()
  await expect
    .poll(() => page.evaluate(() => window.collideFake.callsTo('run.detach')))
    .toEqual([{ terminal: 't-1' }])
})
