// A host the run wants, over the real shell, the real daemon and fake Claude (ts-0254-dc): fake Claude's sandbox asks
// for three hosts one after the other, the page answers the first (a git host) with Allow for this phase and the second
// with Allow for this run, the daemon's record gives the page the held host, and Revoke ends it. What the daemon holds
// is read with the owner's protocol through the bridge, never from the page. Nothing launches a real agent.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { answerIs, asksHost, hostsPhase } from './support/recordings.ts'
import { type World } from './support/world.ts'

const GIT = 'github.com'
const HOST = 'registry.distinctive.example'
const LAST = 'cdn.distinctive.example'

const card = (page: Page) => page.getByText('Wants to reach a host', { exact: true })

async function prompted(page: Page, world: World) {
  await page.getByRole('tab', { name: /^Queue/ }).click()
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('button', { name: /Claude version in use/ })).toBeVisible()
  await page.getByLabel('Folder path').fill(world.repo)
  await page.getByRole('button', { name: 'Open folder' }).click()
  await expect(page.getByRole('combobox', { name: 'Repository' })).toBeVisible()
  await page.getByLabel('What should the agent do?').fill('Fetch the crate')
  await page.getByRole('button', { name: 'Start the run', exact: true }).click()
}

/** The hosts the daemon says the run holds, of the run the page shows (its id is in the Details). */
const heldOf = async (world: World, page: Page): Promise<string[]> => {
  const run = (await page.locator('details dd').first().textContent()) ?? ''
  expect(run).not.toBe('')
  const record = await world.rpc<{ held_hosts?: { host: string; role: string }[] }>('run.record', { run })
  return (record.held_hosts ?? []).map((h) => `${h.host} ${h.role}`)
}

test('a git host is allowed for the phase, another for the run, and Revoke ends that one', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld({
    first: hostsPhase([
      ...asksHost('req-01', 'toolu_01', GIT),
      answerIs('req-01', 'allow'),
      ...asksHost('req-02', 'toolu_02', HOST),
      answerIs('req-02', 'allow'),
      ...asksHost('req-03', 'toolu_03', LAST),
      answerIs('req-03', 'deny'),
    ]),
  })
  const page = await openPage(world)
  await prompted(page, world)

  // A git host has Allow for this phase and Deny, with the warning, and no Allow for this run.
  await expect(card(page)).toBeVisible()
  await expect(page.getByText(GIT, { exact: true }).first()).toBeVisible()
  await expect(page.getByText('A script in this run could push with your saved sign-in.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Allow for this run' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Allow for this phase' }).click()

  // Another host has Allow for this run. The daemon holds it for the builder role, and the page lists it.
  await expect(page.getByText(HOST, { exact: true }).first()).toBeVisible()
  await expect(page.getByRole('button', { name: 'Allow for this phase' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Allow for this run' }).click()
  await expect(page.getByRole('heading', { name: 'Hosts you allowed' })).toBeVisible()
  await expect(page.getByRole('cell', { name: HOST, exact: true })).toBeVisible()
  await expect(page.getByRole('cell', { name: 'collide/builder role', exact: true })).toBeVisible()
  expect(await heldOf(world, page)).toEqual([`${HOST} collide/builder`])

  // The third request waits as a card of its own while the run holds the second host. Revoke takes the host away.
  await expect(page.getByText(LAST, { exact: true }).first()).toBeVisible()
  await page.getByRole('button', { name: `Revoke ${HOST}` }).click()
  await expect(page.getByRole('heading', { name: 'Hosts you allowed' })).toHaveCount(0)
  await expect(page.getByText('stays reachable until the current phase ends.')).toBeVisible()
  expect(await heldOf(world, page)).toEqual([])

  // Deny ends the run's waiting; the run goes on to its review.
  await page.getByRole('button', { name: 'Deny the host' }).click()
  await expect(page.getByText(/ready to review/i).first()).toBeVisible()
})
