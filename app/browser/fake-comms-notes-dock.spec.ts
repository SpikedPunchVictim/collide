// Notes, pins, `/compact` survival, end-session confirmation, and the session dock across two pages and a reload
// in Chrome over a fake owner (ts-0412-vj).
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

test('dock opens on newest live session across two pages; notes and pins survive /compact and reload; end session offers to delete pins ticked', async ({
  openFake,
}) => {
  const page = await openFake('comms-sessions')

  // 1. On Tasks, open the dock and confirm it opens on the newest live session (`scratch:new`, not `scratch:old`).
  await page.getByRole('button', { name: 'Dock', exact: true }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock).toBeVisible()
  await expect(dock.getByRole('combobox', { name: 'Session in the dock' })).toHaveValue('r-new')
  await expect(dock).toContainText('The backoff resets on timeout before checking attempts.')

  // 2. Switch to Overview (a second page): the dock stays open on the same live session.
  await showOverview(page)
  await expect(dock).toBeVisible()
  await expect(dock.getByRole('combobox', { name: 'Session in the dock' })).toHaveValue('r-new')

  // 3. Open the session in Comms: dock hides on Comms, same session is selected.
  await dock.getByRole('button', { name: 'Open in Comms' }).click()
  await expect(dock).toBeHidden()
  const aside = page.getByRole('complementary', { name: 'Kept from this session' })
  await expect(aside).toBeVisible()

  // 4. Pin the reply, write "What it is for" and Markdown notes in the wide modal.
  await page.getByRole('button', { name: 'Pin the reply' }).click()
  await expect(aside).toContainText('The backoff resets on timeout before checking attempts.')
  await aside.getByLabel('What it is for').fill('Investigate retry flake')
  await aside.getByRole('button', { name: 'Open the notes' }).click()
  const notesDialog = page.getByRole('dialog', { name: /Notes/ })
  await expect(notesDialog).toBeVisible()
  await notesDialog.getByLabel('Write, in Markdown').fill('Keep **backoff** monotonic')
  await expect(notesDialog.locator('strong', { hasText: 'backoff' })).toBeVisible()
  await notesDialog.getByRole('button', { name: 'Done' }).click()
  await expect(notesDialog).toBeHidden()

  // 5. Simulate `/compact` replacing the transcript: the pinned reply remains.
  const chatBox = page.getByRole('textbox', { name: 'Session chat' })
  await chatBox.fill('/compact')
  await chatBox.press('Enter')
  await expect(page.getByRole('log', { name: 'Session chat' })).toContainText('Compacted summary only.')
  await expect(aside).toContainText('The backoff resets on timeout before checking attempts.')

  // 6. Reload the app: notes and pins are still there in local storage (none sent to repo RPCs).
  await page.reload()
  await page.getByRole('tab', { name: /^Comms/ }).click()
  await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /scratch:new/ }).click()
  const asideAfter = page.getByRole('complementary', { name: 'Kept from this session' })
  await expect(asideAfter.getByLabel('What it is for')).toHaveValue('Investigate retry flake')
  await expect(asideAfter).toContainText('Keep backoff monotonic')
  await expect(asideAfter).toContainText('The backoff resets on timeout before checking attempts.')

  const storedKeys = await page.evaluate(() =>
    Object.keys(window.localStorage).filter((k) => k.startsWith('collide.comms.')),
  )
  expect(storedKeys).toContain('collide.comms.notes:r-new')
  expect(storedKeys).toContain('collide.comms.pins:r-new')

  // 7. End the session: offers to delete its 1 pin, ticked by default.
  await asideAfter.getByRole('button', { name: 'End this session…' }).click()
  const endDialog = page.getByRole('dialog', { name: /End "scratch:new"\?/ })
  await expect(endDialog).toBeVisible()
  const deletePins = endDialog.getByRole('checkbox', { name: 'Delete its 1 pin' })
  await expect(deletePins).toBeChecked()

  // Cancel keeps the pin.
  await endDialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(asideAfter).toContainText('The backoff resets on timeout before checking attempts.')

  // Confirming deletes the pin while leaving notes intact.
  await asideAfter.getByRole('button', { name: 'End this session…' }).click()
  await expect(endDialog.getByRole('checkbox', { name: 'Delete its 1 pin' })).toBeChecked()
  await endDialog.getByRole('button', { name: 'End the session' }).click()
  await expect(endDialog).toBeHidden()
  await expect(asideAfter).toContainText('Pin a reply to keep it here')
  await expect(asideAfter.getByLabel('What it is for')).toHaveValue('Investigate retry flake')
  await expect(asideAfter).toContainText('Keep backoff monotonic')
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('run.stop').length)).toBe(1)
})
