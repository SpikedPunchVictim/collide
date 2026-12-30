// Adding an asked-for host for every run from Settings -> Hosts, over the real shell, real daemon and fake Claude
// (ts-0486-hk): fake Claude asks for a host, the person denies it, opens Settings -> Hosts via the card's link, adds
// the host from "Sites runs have asked for" with one press, reloads the page, and finds it persisted.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { openQuickPrompt, openRepository, showOverview } from './support/pages.ts'
import { answerIs, asksHost, hostsPhase } from './support/recordings.ts'
import { type World } from './support/world.ts'

const HOST = 'registry.distinctive.example'

async function prompted(page: Page, world: World) {
  await openRepository(page, world)
  await openQuickPrompt(page)
  await page.getByLabel('What should the agent do?').fill('Install packages')
  await page.getByRole('button', { name: 'Start the run', exact: true }).click()
  await showOverview(page)
}

test('an asked-for host is added with one press from Settings, survives reload, and leaves the asked list', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld({
    first: hostsPhase([...asksHost('req-01', 'toolu_01', HOST), answerIs('req-01', 'deny')]),
  })
  const page = await openPage(world)
  await prompted(page, world)

  // The host card still denies/allows for this run only, and links to Settings -> Hosts.
  await expect(page.getByText('Wants to reach a host', { exact: true })).toBeVisible()
  await expect(page.getByText(HOST, { exact: true }).first()).toBeVisible()
  await page.getByRole('button', { name: 'Deny the host' }).click()
  await expect(page.getByText(/changes are ready to review/i).first()).toBeVisible()

  // Open Settings -> Hosts and find the denied host under "Sites runs have asked for".
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: 'Hosts' }).click()
  const asked = page.getByRole('region', { name: 'Sites runs have asked for' })
  await expect(asked.getByRole('cell', { name: HOST, exact: true })).toBeVisible()
  await expect(asked.getByRole('cell', { name: 'Denied', exact: true })).toBeVisible()

  // One press adds it with no typing.
  await asked.getByRole('button', { name: `Add ${HOST}` }).click()
  const allowed = page.getByRole('region', { name: 'Allowed hosts for every run' })
  await expect(allowed.getByRole('cell', { name: HOST, exact: true })).toBeVisible()
  await expect(asked.getByRole('cell', { name: HOST, exact: true })).toHaveCount(0)

  // Reload and confirm the list is kept on disk.
  await page.reload()
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: 'Hosts' }).click()
  await expect(
    page.getByRole('region', { name: 'Allowed hosts for every run' }).getByRole('cell', { name: HOST, exact: true }),
  ).toBeVisible()
  await expect(
    page.getByRole('region', { name: 'Sites runs have asked for' }).getByRole('cell', { name: HOST, exact: true }),
  ).toHaveCount(0)
})
