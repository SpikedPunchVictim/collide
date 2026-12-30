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

test('dock and comms cover attachments, newest output page, paused/integrating end, notes link click, session switch reset, and phase filtering', async ({
  openFake,
}) => {
  const page = await openFake('comms-sessions')

  // F1: Attachment-only message in the dock encodes and sends attachments via run.intervene.
  await page.getByRole('button', { name: 'Dock', exact: true }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock.getByRole('combobox', { name: 'Session in the dock' })).toHaveValue('r-new')

  const dockInput = dock.getByRole('textbox', { name: /Dock chat with scratch:new/ })
  await dockInput.evaluate((el) => {
    const dt = new DataTransfer()
    dt.items.add(new File(['hello dock'], 'dock-note.txt', { type: 'text/plain' }))
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }))
  })
  await expect(dock).toContainText('dock-note.txt')
  await dockInput.press('Enter')
  await expect
    .poll(() => page.evaluate(() => window.collideFake.callsTo('run.intervene')))
    .toEqual([
      expect.objectContaining({
        run: 'r-new',
        phase: 'build',
        note: '',
        attachments: [
          expect.objectContaining({
            name: 'dock-note.txt',
            mime_type: 'text/plain',
            data_base64: Buffer.from('hello dock').toString('base64'),
          }),
        ],
      }),
    ])

  // F6 (Dock): live run.output notification for a different phase of the same run is ignored.
  await page.evaluate(() => {
    window.collideFake.push('run.output', {
      run: 'r-new',
      phase: 'plan',
      entry: { index: 99, wall_ms: Date.now(), event: { type: 'message', text: 'WRONG_PHASE_DOCK' } },
    })
  })
  await expect(dock).not.toContainText('WRONG_PHASE_DOCK')

  // F5 + F2 (Dock): typing a draft and switching to r-old (>200 entries) resets draft and loads the newest page.
  await dockInput.fill('Unsent draft on r-new')
  await dock.getByRole('combobox', { name: 'Session in the dock' }).selectOption('r-old')
  await expect(dock.getByRole('textbox', { name: /Dock chat with scratch:old/ })).toHaveValue('')
  await expect(dock).toContainText('Older branch looks clean.')
  await expect(dock).not.toContainText('Old turn 0')
  await expect(dock).not.toContainText('The backoff resets on timeout')

  const oldDockCalls = await page.evaluate(() =>
    window.collideFake.callsTo('run.output').filter((c) => (c as { run?: string }).run === 'r-old'),
  )
  expect(oldDockCalls.length).toBeGreaterThan(0)
  expect(oldDockCalls.at(-1)).toMatchObject({ run: 'r-old', phase: 'build', before: Number.MAX_SAFE_INTEGER })

  // F2 + F6 (Comms): open r-old in Comms and confirm newest page, then verify different-phase notice is ignored.
  await dock.getByRole('button', { name: 'Open in Comms' }).click()
  const commsLog = page.getByRole('log', { name: 'Session chat' })
  await expect(commsLog).toContainText('Older branch looks clean.')
  await expect(commsLog).not.toContainText('Old turn 0')

  await page.evaluate(() => {
    window.collideFake.push('run.output', {
      run: 'r-old',
      phase: 'plan',
      entry: { index: 500, wall_ms: Date.now(), event: { type: 'message', text: 'WRONG_PHASE_COMMS' } },
    })
  })
  await expect(commsLog).not.toContainText('WRONG_PHASE_COMMS')

  // F3: paused and integrating sessions offer "End this session…".
  const sessionsNav = page.getByRole('navigation', { name: 'Sessions' })
  const aside = page.getByRole('complementary', { name: 'Kept from this session' })
  await sessionsNav.getByRole('button', { name: /scratch:paused/ }).click()
  await expect(aside.getByRole('button', { name: 'End this session…' })).toBeVisible()
  await sessionsNav.getByRole('button', { name: /scratch:integrating/ }).click()
  await expect(aside.getByRole('button', { name: 'End this session…' })).toBeVisible()

  // F4: clicking a Markdown link inside Notes preview does NOT open NotesDialog.
  await aside.getByRole('button', { name: 'Open the notes' }).click()
  const notesDialog = page.getByRole('dialog', { name: /Notes/ })
  await notesDialog.getByLabel('Write, in Markdown').fill('See [docs](https://example.com)')
  await notesDialog.getByRole('button', { name: 'Done' }).click()
  await expect(notesDialog).toBeHidden()
  await aside.getByRole('button', { name: 'docs' }).click()
  await expect(notesDialog).toBeHidden()
  expect(await aside.locator('button button').count()).toBe(0)
})
