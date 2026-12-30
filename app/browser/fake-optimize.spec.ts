// Optimize… dialog over a fake owner (ts-0448-az):
// - Both "No spend cap" and "No time limit" are off at each opening (and reset on reopen).
// - Valid options display with effort, saving, risk, and sources.
// - An answer that does not match the checked shape is shown as such with its reason and raw text.
// - A repo budget stop with "No spend cap" on is displayed clearly.
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

async function openOptimize(page: import('@playwright/test').Page) {
  await page.getByRole('button', { name: 'Tool calls', exact: true }).click()
  await page.getByRole('button', { name: /^Optimize / }).first().click()
  const dialog = page.getByRole('dialog', { name: /^Optimize / })
  await expect(dialog).toBeVisible()
  return dialog
}

test('Optimize checkboxes reset to off on every opening, and show valid options, invalid answers, and budget stops', async ({
  openFake,
}) => {
  const page = await openFake('run-calls')
  await showOverview(page)

  // 1. Both checkboxes start unchecked; checking them and closing resets both when reopened.
  let dialog = await openOptimize(page)
  const capBox = dialog.getByLabel('No spend cap')
  const timeBox = dialog.getByLabel('No time limit')
  await expect(capBox).not.toBeChecked()
  await expect(timeBox).not.toBeChecked()
  await capBox.check()
  await timeBox.check()
  await expect(dialog.getByText("The repo's budget still applies, if it sets one.")).toBeVisible()
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toBeHidden()

  dialog = await openOptimize(page)
  await expect(dialog.getByLabel('No spend cap')).not.toBeChecked()
  await expect(dialog.getByLabel('No time limit')).not.toBeChecked()

  // 2. Start research and receive valid options with effort, saving, risk, and sources.
  await dialog.getByRole('button', { name: 'Start research' }).click()
  await expect(dialog.getByText(/Researching/)).toBeVisible()
  await page.evaluate(() => {
    window.collideFake.push('run.optimize_done', {
      optimize_id: 'opt-1',
      run: 'r-1',
      step: 'Bash · cargo',
      end: {
        type: 'finished',
        answer: {
          summary: 'Most time was rebuilding between test calls.',
          options: [
            {
              id: 'opt-1',
              title: 'Use cargo-nextest',
              how: 'Run each test binary in parallel.',
              effort: 'Medium',
              saving: '2 to 3 min a phase',
              risk: 'Tests sharing temp paths fail.',
              sources: ['https://nexte.st/'],
            },
          ],
          sources: ['https://nexte.st/'],
        },
      },
      cost: { type: 'reported', cost: { amount: 0.12, currency: 'USD' } },
      quality: 'reported',
      duration_ms: 4200,
      files_read: 3,
      web_searches: 1,
      budget_usd: 0.5,
      budget_from_repo: false,
    })
  })
  await expect(dialog.getByText('1. Use cargo-nextest')).toBeVisible()
  await expect(dialog.getByText('Saves 2 to 3 min a phase')).toBeVisible()
  await expect(dialog.getByText('Effort: Medium')).toBeVisible()
  await expect(dialog.getByText('Risk: Tests sharing temp paths fail.')).toBeVisible()
  await expect(dialog.getByRole('link', { name: 'nexte.st' })).toHaveCount(0)
  const sourceButton = dialog.getByRole('button', { name: 'nexte.st' }).first()
  await expect(sourceButton).toBeVisible()
  await sourceButton.click()
  const linkDialog = page.getByRole('dialog', { name: 'Open this link in your browser?' })
  await expect(linkDialog).toBeVisible()
  await expect(linkDialog.getByText('https://nexte.st/')).toBeVisible()
  await linkDialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(linkDialog).toBeHidden()
  expect(await page.evaluate(() => window.collideFake.opened())).toEqual([])

  // 3. Invalid answer is shown explicitly as not fitting the expected shape.
  await dialog.getByRole('button', { name: 'Run again' }).click()
  await expect(dialog.getByLabel('No spend cap')).not.toBeChecked()
  await expect(dialog.getByLabel('No time limit')).not.toBeChecked()
  await dialog.getByRole('button', { name: 'Start research' }).click()
  await page.evaluate(() => {
    window.collideFake.push('run.optimize_done', {
      optimize_id: 'opt-1',
      run: 'r-1',
      step: 'Bash · cargo',
      end: {
        type: 'invalid_answer',
        problem: 'missing field `sources`',
        raw_text: '{"options":[{"title":"Bad"}]}',
      },
      cost: { type: 'not_reported' },
      quality: 'unreported',
      duration_ms: 1200,
      files_read: 1,
      web_searches: 0,
    })
  })
  await expect(dialog.getByText("The agent's answer did not fit the expected shape.")).toBeVisible()
  await expect(dialog.getByText('missing field `sources`')).toBeVisible()
  await expect(dialog.getByText('{"options":[{"title":"Bad"}]}')).toBeVisible()

  // 4. With No spend cap on and a repo budget set, the stop message names the repo's budget.
  await dialog.getByRole('button', { name: 'Run again' }).click()
  await dialog.getByLabel('No spend cap').check()
  await dialog.getByRole('button', { name: 'Start research' }).click()
  await page.evaluate(() => {
    window.collideFake.push('run.optimize_done', {
      optimize_id: 'opt-1',
      run: 'r-1',
      step: 'Bash · cargo',
      end: {
        type: 'stopped_at_budget',
        budget: { amount: 0.25, currency: 'USD' },
      },
      cost: { type: 'reported', cost: { amount: 0.25, currency: 'USD' } },
      quality: 'reported',
      duration_ms: 900,
      files_read: 1,
      web_searches: 0,
      budget_usd: 0.25,
      budget_from_repo: true,
    })
  })
  await expect(dialog.getByText("Stopped at the repo's budget of $0.25.")).toBeVisible()
})

test('Optimize handles run.optimize_done arriving before run.optimize resolves', async ({ openFake }) => {
  const page = await openFake('run-calls')
  await showOverview(page)

  const dialog = await openOptimize(page)
  await page.evaluate(() => window.collideFake.hold('run.optimize', undefined, true))
  await dialog.getByRole('button', { name: 'Start research' }).click()
  await expect(dialog.getByText(/Researching/)).toBeVisible()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('run.optimize').length)).toBe(1)

  await page.evaluate(() => {
    window.collideFake.push('run.optimize_done', {
      optimize_id: 'opt-1',
      run: 'r-1',
      step: 'Bash · cargo',
      end: {
        type: 'failed',
        text: 'claude was not found on PATH',
      },
      cost: { type: 'not_reported' },
      quality: 'unreported',
      duration_ms: 5,
      files_read: 0,
      web_searches: 0,
    })
  })
  // Still awaiting run.optimize response.
  await expect(dialog.getByText(/Researching/)).toBeVisible()

  await page.evaluate(() => window.collideFake.release('run.optimize'))
  await expect(dialog.getByText('claude was not found on PATH')).toBeVisible()
  await expect(dialog.getByText(/Researching/)).toHaveCount(0)
})

test('Optimize cancels a pending run.optimize when closed while starting', async ({ openFake }) => {
  const page = await openFake('run-calls')
  await showOverview(page)

  const dialog = await openOptimize(page)
  await page.evaluate(() => window.collideFake.hold('run.optimize', undefined, true))
  await dialog.getByRole('button', { name: 'Start research' }).click()
  await expect(dialog.getByText(/Researching/)).toBeVisible()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('run.optimize').length)).toBe(1)

  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toBeHidden()
  expect(await page.evaluate(() => window.collideFake.callsTo('run.optimize_cancel'))).toEqual([])

  await page.evaluate(() => window.collideFake.release('run.optimize'))
  await expect
    .poll(() => page.evaluate(() => window.collideFake.callsTo('run.optimize_cancel')))
    .toEqual([{ optimize_id: 'opt-1' }])
})

test('Schedule files two private tasks with research and sources, Discuss opens named Comms session with notes, and Bake-off is absent', async ({
  openFake,
}) => {
  const page = await openFake('run-calls')
  await showOverview(page)

  // Open the phase 'implement' breakdown so the phase name is included in both Schedule and Discuss.
  await page.getByRole('button', { name: /implement/i }).first().click()
  await page.getByRole('button', { name: 'Tool calls', exact: true }).click()
  await page.getByRole('button', { name: /^Optimize / }).first().click()
  const dialog = page.getByRole('dialog', { name: /^Optimize / })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByText(/bake-off/i)).toHaveCount(0)

  await dialog.getByRole('button', { name: 'Start research' }).click()
  await expect(dialog.getByText(/Researching/)).toBeVisible()
  await page.evaluate(() => {
    window.collideFake.push('run.optimize_done', {
      optimize_id: 'opt-1',
      run: 'r-1',
      phase: 'implement',
      step: 'Bash · cargo',
      end: {
        type: 'finished',
        answer: {
          summary: 'Most time was rebuilding between test calls.',
          options: [
            {
              id: 'opt-1',
              title: 'Use cargo-nextest',
              how: 'Run each test binary in parallel.',
              effort: 'Medium',
              saving: '2 to 3 min a phase',
              risk: 'Tests sharing temp paths fail.',
              sources: ['https://nexte.st/'],
            },
            {
              id: 'opt-2',
              title: 'Share target dir via sccache',
              how: 'Cache compiled crates across worktrees.',
              effort: 'Small',
              saving: '1 to 2 min a phase',
              risk: 'Cold cache adds overhead.',
              sources: ['https://github.com/mozilla/sccache'],
            },
          ],
          sources: ['Cargo.toml'],
        },
      },
      cost: { type: 'reported', cost: { amount: 0.18, currency: 'USD' } },
      quality: 'reported',
      duration_ms: 5400,
      files_read: 4,
      web_searches: 2,
      budget_usd: 0.5,
      budget_from_repo: false,
    })
  })

  await expect(dialog.getByText('1. Use cargo-nextest')).toBeVisible()
  await expect(dialog.getByText('2. Share target dir via sccache')).toBeVisible()
  // Bake-off must not be shown before Stage 15.
  await expect(dialog.getByText(/bake-off/i)).toHaveCount(0)
  await expect(dialog.getByRole('button', { name: /bake/i })).toHaveCount(0)

  const scheduleBtn = dialog.getByRole('button', { name: 'Schedule as a task' })
  await expect(scheduleBtn).toBeDisabled()

  // Pick both options and schedule them.
  await dialog.getByLabel('1. Use cargo-nextest').check()
  await dialog.getByLabel('2. Share target dir via sccache').check()
  const scheduleTwoBtn = dialog.getByRole('button', { name: 'Schedule 2 as tasks' })
  await expect(scheduleTwoBtn).toBeEnabled()
  await scheduleTwoBtn.click()

  await expect(dialog.getByText(/Filed 2 tasks in private \(ep-001-aa\):/)).toBeVisible()
  const created = await page.evaluate(() => window.collideFake.callsTo('task.create'))
  expect(created).toHaveLength(2)
  expect(created[0]).toMatchObject({
    board: 'b-alpha',
    kind: 'task',
    root: 'private',
    epic: 'ep-001-aa',
    title: expect.stringContaining('Use cargo-nextest'),
    args: expect.objectContaining({
      goal: expect.stringContaining('Run each test binary in parallel.'),
      notes: expect.stringContaining('https://nexte.st/'),
      run: 'r-1',
    }),
  })
  expect(created[1]).toMatchObject({
    board: 'b-alpha',
    kind: 'task',
    root: 'private',
    epic: 'ep-001-aa',
    title: expect.stringContaining('Share target dir via sccache'),
    args: expect.objectContaining({
      goal: expect.stringContaining('Cache compiled crates across worktrees.'),
      notes: expect.stringContaining('https://github.com/mozilla/sccache'),
      run: 'r-1',
    }),
  })
  // Both also carry the top-level source and what was seen.
  expect((created[0] as { args: { notes: string } }).args.notes).toContain('Cargo.toml')
  expect((created[0] as { args: { notes: string } }).args.notes).toContain('80.0 s in all')
  expect((created[1] as { args: { notes: string } }).args.notes).toContain('Cargo.toml')

  // Discuss opens a Comms session named for the step, run, and phase with what was seen and sources in its notes.
  await dialog.getByRole('button', { name: 'Discuss in Comms' }).click()
  await expect(dialog).toBeHidden()
  await expect(page.getByRole('heading', { name: 'Optimize: Bash · cargo (r-1 · implement)' })).toBeVisible()
  const aside = page.getByLabel('Kept from this session')
  await expect(aside).toContainText('What you saw')
  await expect(aside).toContainText('80.0 s in all')
  await expect(aside).toContainText('nexte.st')
  await expect(aside).toContainText('github.com')
  await expect(aside).toContainText('Cargo.toml')
  await expect(aside.getByText(/bake-off/i)).toHaveCount(0)
})
