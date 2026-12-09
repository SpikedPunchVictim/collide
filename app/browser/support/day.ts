// A page whose clock stands at noon of one local day, so that "Yesterday" and the weekdays read the same on any day.
import { type Page } from '@playwright/test'

/** The `watch` of `openFake`: pins `Date.now()` of the page to noon of the given local day. Timers still run. */
export const onDay = (year: number, month: number, day: number) => async (page: Page) => {
  await page.clock.setFixedTime(new Date(year, month - 1, day, 12, 0))
}
