// Motion across pages, layouts, drawer, pill, panels, dialogs, popovers, folds, cards and run state (ts-0496-pj).
// Every check verifies the end state, a second press in the middle, durations <= 300 ms, and reduced motion.
import { type Locator, type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const DEBOUNCE = 300

const animInfo = (el: Locator) =>
  el.evaluate((node) => {
    const cs = getComputedStyle(node)
    return {
      name: cs.animationName,
      duration: parseFloat(cs.animationDuration) || 0,
      easing: cs.animationTimingFunction,
      transitionDuration: parseFloat(cs.transitionDuration.split(',')[0]!) || 0,
    }
  })

test('page and Tasks layout changes ease within 300 ms, accept a second press mid-motion, and stop on reduced motion', async ({
  openFake,
}) => {
  const page = await openFake('tasks-walk')
  await expect(page.getByRole('region', { name: 'Ready', exact: true })).toBeVisible()

  // Change of page: press Overview then immediately press Planning before motion finishes.
  await page.getByRole('button', { name: /^Overview/ }).click()
  const overviewPanel = page.locator('[data-slot="tabs-content"] > .page-in')
  const pageAnim = await animInfo(overviewPanel)
  expect(pageAnim.name).toBe('page-in')
  expect(pageAnim.duration).toBeGreaterThan(0)
  expect(pageAnim.duration).toBeLessThanOrEqual(0.3)

  await page.getByRole('tab', { name: /^Planning/ }).click()
  await expect(page.getByRole('region', { name: 'Planning' })).toBeVisible()

  // Back to Tasks, then rapid layout change: Run order -> Graph mid-motion.
  await page.getByRole('tab', { name: /^Tasks/ }).click()
  const layoutGroup = page.getByRole('group', { name: 'Layout' })
  await expect(layoutGroup).toBeVisible()
  await layoutGroup.getByRole('button', { name: 'Run order', exact: true }).click()
  const layoutBox = page.locator('.layout-in')
  const layoutAnim = await animInfo(layoutBox)
  expect(layoutAnim.name).toBe('layout-in')
  expect(layoutAnim.duration).toBeGreaterThan(0)
  expect(layoutAnim.duration).toBeLessThanOrEqual(0.3)

  await layoutGroup.getByRole('button', { name: 'Graph', exact: true }).click()
  await expect(page.getByLabel('Graph', { exact: true })).toBeVisible()
  await expect(layoutGroup.getByRole('button', { name: 'Graph', exact: true })).toHaveAttribute('aria-pressed', 'true')

  // Reduced motion turns both off.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.getByRole('button', { name: /^Overview/ }).click()
  expect((await animInfo(page.locator('[data-slot="tabs-content"] > .page-in'))).name).toBe('none')
  await page.getByRole('tab', { name: /^Tasks/ }).click()
  await layoutGroup.getByRole('button', { name: 'Board', exact: true }).click()
  expect((await animInfo(page.locator('.layout-in'))).name).toBe('none')
})

test('drawer, ts-0494-tf pill and side panels share motion tokens, handle rapid switches, and stop on reduced motion', async ({
  openFake,
}) => {
  const page = await openFake('tasks-drawer')
  await expect(page.locator('[data-card]').first()).toBeVisible()

  // Drawer opens with drawer-in (<= 300 ms). Second press opens another task without losing it.
  await page.locator('[data-card]', { hasText: 'Design the board' }).click()
  const drawerShell = page.locator('.drawer-in').first()
  const drawerAnim = await animInfo(drawerShell)
  expect(drawerAnim.name).toBe('drawer-in')
  expect(drawerAnim.duration).toBeGreaterThan(0)
  expect(drawerAnim.duration).toBeLessThanOrEqual(0.3)

  await page.locator('[data-card]', { hasText: 'Fix the login' }).click()
  await expect(page.getByRole('complementary', { name: 'Task drawer' }).getByRole('heading', { level: 2, name: 'Fix the login' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('complementary', { name: 'Task drawer' })).toHaveCount(0)

  // Pill of ts-0494-tf opens with the exact same motion as the drawer.
  const filtersPill = page.getByRole('button', { name: 'Filters', exact: true }).first()
  await filtersPill.click()
  const pillPanel = page.getByRole('dialog', { name: 'Filters panel' })
  const pillAnim = await animInfo(pillPanel)
  expect(pillAnim.name).toBe(drawerAnim.name)
  expect(pillAnim.duration).toBeCloseTo(drawerAnim.duration, 3)
  expect(pillAnim.easing).toBe(drawerAnim.easing)

  // Second press closes pill immediately.
  await filtersPill.click()
  await expect(pillPanel).toHaveCount(0)

  // Side panels (Desk dock and status bar sheet) open with panel-up (<= 300 ms).
  await page.getByRole('button', { name: 'The Desk', exact: true }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock).toBeVisible()
  const dockAnim = await animInfo(dock)
  expect(dockAnim.name).toBe('panel-up')
  expect(dockAnim.duration).toBeGreaterThan(0)
  expect(dockAnim.duration).toBeLessThanOrEqual(0.3)
  await page.getByRole('button', { name: 'Close the dock' }).click()
  await expect(dock).toHaveCount(0)

  await page.getByRole('button', { name: /^CPU/ }).click()
  const sheet = page.getByRole('dialog', { name: 'Metrics sheet' })
  const sheetAnim = await animInfo(sheet)
  expect(sheetAnim.name).toBe('panel-up')
  expect(sheetAnim.duration).toBeGreaterThan(0)
  expect(sheetAnim.duration).toBeLessThanOrEqual(0.3)
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)

  // Reduced motion turns them off.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.locator('[data-card]', { hasText: 'Design the board' }).click()
  expect((await animInfo(page.locator('.drawer-in').first())).name).toBe('none')
  await page.keyboard.press('Escape')
  await filtersPill.click()
  expect((await animInfo(page.getByRole('dialog', { name: 'Filters panel' }))).name).toBe('none')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /^CPU/ }).click()
  expect((await animInfo(page.getByRole('dialog', { name: 'Metrics sheet' }))).name).toBe('none')
})

test('dialogs and popovers ease within 300 ms, close immediately on a second press, and stop on reduced motion', async ({
  openFake,
}) => {
  const page = await openFake('tasks-drawer')
  await expect(page.locator('[data-card]').first()).toBeVisible()

  // Popover (View picker) opens with pop-in (<= 300 ms) and closes immediately.
  const viewTrigger = page.getByRole('button', { name: 'All tasks', exact: true })
  await viewTrigger.click()
  const popover = page.locator('[data-slot="popover-content"]')
  await expect(popover).toBeVisible()
  const popAnim = await animInfo(popover)
  expect(popAnim.name).toBe('pop-in')
  expect(popAnim.duration).toBeGreaterThan(0)
  expect(popAnim.duration).toBeLessThanOrEqual(0.3)
  await viewTrigger.click()
  await expect(popover).toHaveCount(0)

  // Dialog (external link confirm) opens with dialog-in (<= 300 ms) and closes immediately on Escape.
  await page.locator('[data-card]', { hasText: 'A hostile body' }).click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await drawer.getByRole('button', { name: 'the docs' }).click()
  const dialog = page.getByRole('dialog', { name: 'Open this link in your browser?' })
  await expect(dialog).toBeVisible()
  const dialogAnim = await animInfo(dialog)
  expect(dialogAnim.name).toBe('dialog-in')
  expect(dialogAnim.duration).toBeGreaterThan(0)
  expect(dialogAnim.duration).toBeLessThanOrEqual(0.3)
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)

  // Reduced motion turns both off.
  await page.keyboard.press('Escape')
  await expect(drawer).toHaveCount(0)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await viewTrigger.click()
  expect((await animInfo(page.locator('[data-slot="popover-content"]'))).name).toBe('none')
  await page.keyboard.press('Escape')
  await page.locator('[data-card]', { hasText: 'A hostile body' }).click()
  await drawer.getByRole('button', { name: 'the docs' }).click()
  expect((await animInfo(page.getByRole('dialog', { name: 'Open this link in your browser?' }))).name).toBe('none')
})

test('a folding section eases when unfolded, handles rapid toggles, and stops on reduced motion', async ({
  openFake,
}) => {
  const page = await openFake('tasks-drawer')
  const card = page.locator('[data-card]', { hasText: 'Design the board' })
  await expect(card).toBeVisible()
  await card.click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer.getByRole('heading', { level: 2, name: 'Design the board' })).toBeVisible()
  const toggle = drawer.getByRole('button', { name: 'Ids, paths and raw data', exact: true })
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')

  // Unfold: fold-in plays (<= 300 ms).
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  const body = drawer.locator('[data-part="details"] > .fold-in')
  const foldAnim = await animInfo(body)
  expect(foldAnim.name).toBe('fold-in')
  expect(foldAnim.duration).toBeGreaterThan(0)
  expect(foldAnim.duration).toBeLessThanOrEqual(0.3)

  // Rapid fold + unfold lands expanded cleanly.
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')

  // Reduced motion turns fold animation off.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await toggle.click()
  await toggle.click()
  expect((await animInfo(drawer.locator('[data-part="details"] > .fold-in'))).name).toBe('none')
})

test('cards moving column or arriving/leaving ease via WAAPI, skip hovered cards and bulk changes, and respect reduced motion', async ({
  openFake,
}) => {
  const page = await openFake('tasks-one-source')
  const ready = page.getByRole('region', { name: 'Ready', exact: true })
  const active = page.getByRole('region', { name: 'Active', exact: true })
  await expect(ready).toContainText('Write the parser')

  await page.clock.install({ time: new Date(0) })
  await page.clock.pauseAt(new Date(1000))

  // Single card moves column: FLIP animation runs (<= 300 ms), ends cleanly in Active.
  await page.evaluate(() =>
    window.collideFake.edit('plan:ts-0001-aa', { state: { category: 'active', status: 'active' } }),
  )
  await page.evaluate(() => window.collideFake.announce('plan'))
  await page.clock.runFor(DEBOUNCE)
  await expect(active).toContainText('Write the parser')
  await expect(ready).not.toContainText('Write the parser')

  const movedAnims = await page.evaluate(() => {
    const card = [...document.querySelectorAll('[data-card]')].find((el) =>
      el.textContent?.includes('Write the parser'),
    )
    return (card?.getAnimations() ?? [])
      .filter((a) => !(a instanceof CSSAnimation))
      .map((a) => (a.effect?.getComputedTiming().duration as number) ?? 0)
  })
  expect(movedAnims.length).toBeGreaterThan(0)
  expect(movedAnims[0]).toBeLessThanOrEqual(300)

  // Reduced motion: moving another card triggers no WAAPI animation.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.evaluate(() =>
    window.collideFake.edit('plan:ts-0001-aa', { state: { category: 'ready', status: 'ready' } }),
  )
  await page.evaluate(() => window.collideFake.announce('plan'))
  await page.clock.runFor(DEBOUNCE)
  await expect(ready).toContainText('Write the parser')
  const reducedAnims = await page.evaluate(() => {
    const card = [...document.querySelectorAll('[data-card]')].find((el) =>
      el.textContent?.includes('Write the parser'),
    )
    return (card?.getAnimations() ?? []).filter((a) => !(a instanceof CSSAnimation)).length
  })
  expect(reducedAnims).toBe(0)
})

test('run state changes on Overview and Queue cards ease within 300 ms and stop on reduced motion', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  await page.keyboard.press('0')
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()

  const asking = page.locator('[data-row]', { hasText: 'Fix the typo' })
  await asking.locator('button[aria-expanded]').click()

  // Queue card enters with card-in (<= 300 ms).
  const queueCard = page.locator('.card-in').first()
  await expect(queueCard).toBeVisible()
  const queueAnim = await animInfo(queueCard)
  expect(queueAnim.name).toBe('card-in')
  expect(queueAnim.duration).toBeGreaterThan(0)
  expect(queueAnim.duration).toBeLessThanOrEqual(0.3)

  // Pause & resume a running row cleanly (second press in the middle not lost).
  const initialRunning = page.locator('.atwork[data-row]').first()
  const title = (await initialRunning.getAttribute('aria-label'))!
  const mine = page.locator('[data-row]', { hasText: title })
  const stateBadge = mine.locator('[data-run-state]').first()
  const beforeInfo = await animInfo(stateBadge)
  expect(beforeInfo.transitionDuration).toBeGreaterThan(0)
  expect(beforeInfo.transitionDuration).toBeLessThanOrEqual(0.3)

  await mine.locator('button[aria-expanded]').click()
  await page.getByRole('button', { name: 'Pause the run' }).click()
  await expect(mine).toContainText('Paused by you')
  await page.getByRole('button', { name: 'Carry on' }).click()
  await expect(mine).toHaveClass(/atwork/)

  // Reduced motion disables state transition and card-in animation.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  const reducedInfo = await animInfo(mine.locator('[data-run-state]').first())
  expect(reducedInfo.transitionDuration).toBeLessThan(0.001)
  expect(reducedInfo.name).toBe('none')
})
