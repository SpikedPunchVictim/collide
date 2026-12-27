// A host the run wants, in Chrome over a fake owner (ts-0254-dc): the card, Allow for this run and the list of hosts
// it makes, a second request for the same host that makes no card, Revoke and the card that comes back, and a git
// host that has no Allow for this run. The fake plays the daemon's rules (`test/support/loop-world.ts`); the real
// daemon's are the bridge spec's (`bridge-hosts.spec.ts`).
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

const HOST = 'registry.example.test'

async function openQueue(openFake: (world: string) => Promise<Page>) {
  const page = await openFake('host-asks')
  await showOverview(page)
  return page
}

const ask = (page: Page, host: string) => page.evaluate((name) => window.collideFake.hostAsk('r-1', name), host)
const card = (page: Page) => page.getByText('Wants to reach a host', { exact: true })
const allowForRun = (page: Page) => page.getByRole('button', { name: 'Allow for this run' })
const listed = (page: Page) => page.getByRole('heading', { name: 'Hosts you allowed' })
/** What the run is, with the hosts it may reach. */
const openDetails = (page: Page) => page.getByRole('tab', { name: 'Details' }).click()

test('a host request shows a card with the host, its words, and two buttons', async ({ openFake }) => {
  const page = await openQueue(openFake)
  await ask(page, HOST)
  await expect(card(page)).toBeVisible()
  await expect(page.getByText('r-1, build phase · collide/builder role')).toBeVisible()
  await expect(
    page.getByText(`${HOST}, for the collide/builder role, until this run ends. You can revoke it.`),
  ).toBeVisible()
  await expect(page.getByText('Claude is told no, and the run goes on.')).toBeVisible()
  await expect(page.getByText('It is not on the list for this board or its pack.')).toBeVisible()
  await expect(allowForRun(page)).toBeVisible()
  await expect(page.getByRole('button', { name: 'Deny the host' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Allow for this phase' })).toHaveCount(0)
})

test('Allow for this run clears the card and lists the host, and a second request makes no card', async ({
  openFake,
}) => {
  const page = await openQueue(openFake)
  await ask(page, HOST)
  await allowForRun(page).click()
  await expect(card(page)).toHaveCount(0)
  await openDetails(page)
  await expect(listed(page)).toBeVisible()
  await expect(page.getByRole('cell', { name: HOST, exact: true })).toBeVisible()
  await expect(page.getByRole('cell', { name: 'collide/builder role', exact: true })).toBeVisible()
  await expect(page.getByText('It ends when the run ends; Revoke ends it sooner.')).toBeVisible()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('queue.answer'))).toEqual([
    { item: 'q-host-1', answer: { type: 'host', reply: { type: 'allow_run' } } },
  ])

  await ask(page, HOST)
  // The daemon answers a held host, so nothing asks. A request for another host does, which shows the page is live.
  await ask(page, 'cdn.example.test')
  await expect(page.locator('code', { hasText: HOST })).toHaveCount(1) // the row of the list
  // The person stays on the tab they are on.
  await page.getByRole('tab', { name: 'Needs you' }).click()
  await expect(page.getByText('cdn.example.test', { exact: true }).first()).toBeVisible()
  await expect(card(page)).toHaveCount(1)
})

test('Revoke ends the row, says the phase running keeps the host, and the next request shows a card again', async ({
  openFake,
}) => {
  const page = await openQueue(openFake)
  await ask(page, HOST)
  await allowForRun(page).click()
  await openDetails(page)
  await page.getByRole('button', { name: `Revoke ${HOST}` }).click()
  await expect(listed(page)).toHaveCount(0)
  await expect(page.getByText(`Revoked. ${HOST} stays reachable until the current phase ends.`)).toBeVisible()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('run.revoke_host'))).toEqual([
    { run: 'r-1', host: HOST },
  ])

  await ask(page, HOST)
  await page.getByRole('tab', { name: 'Needs you' }).click()
  await expect(card(page)).toBeVisible()
  await expect(allowForRun(page)).toBeVisible()
})

test('a git host has Allow for this phase and Deny, the warning, and no Allow for this run', async ({ openFake }) => {
  const page = await openQueue(openFake)
  await ask(page, 'github.com')
  await expect(card(page)).toBeVisible()
  await expect(page.getByText('A script in this run could push with your saved sign-in.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Allow for this phase' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Deny the host' })).toBeVisible()
  await expect(allowForRun(page)).toHaveCount(0)

  await page.getByRole('button', { name: 'Allow for this phase' }).click()
  await expect(card(page)).toHaveCount(0)
  await openDetails(page)
  await expect(page.getByRole('heading', { name: 'The run' })).toBeVisible()
  await expect(listed(page)).toHaveCount(0)
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('queue.answer'))).toEqual([
    { item: 'q-host-1', answer: { type: 'host', reply: { type: 'allow_phase' } } },
  ])
})

test('Deny clears the card, holds nothing, and says the run goes on', async ({ openFake }) => {
  const page = await openQueue(openFake)
  await ask(page, HOST)
  await page.getByRole('button', { name: 'Deny the host' }).click()
  await expect(card(page)).toHaveCount(0)
  await expect(page.getByText('Denied. r-1 was told no, and goes on.')).toBeVisible()
  await openDetails(page)
  await expect(page.getByRole('heading', { name: 'The run' })).toBeVisible()
  await expect(listed(page)).toHaveCount(0)
})
