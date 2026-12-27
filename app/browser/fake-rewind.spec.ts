// Rewind of a paused run from its checkpoints on Tracks, in Chrome over a fake owner (ts-0399-wn). The real daemon's
// rules are its own tests (`host/tests/adapters/claude/pause.rs`).
import { expect, test } from './support/fixtures.ts'
import { openTab, showOverview } from './support/pages.ts'

test('rewind asks first, names what is undone, and then says how to get back', async ({ openFake }) => {
  const page = await openFake('run-rewind')
  await showOverview(page)
  await openTab(page, 'Details')
  await page.getByRole('button', { name: 'Rewind here' }).click()
  const confirm = page.getByRole('group', { name: 'Confirm checkpoint rewind' })
  await expect(confirm).toContainText('the end of plan')
  await expect(confirm).toContainText('the work of build')
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('run.rewind'))).toEqual([])

  await confirm.getByRole('button', { name: 'Confirm rewind' }).click()
  await expect(page.getByText('reset --hard refs/collide/rewind/r-1/1')).toBeVisible()
  await expect
    .poll(() => page.evaluate(() => window.collideFake.callsTo('run.rewind')))
    .toEqual([{ run: 'r-1', commit: '2'.repeat(40) }])
})
