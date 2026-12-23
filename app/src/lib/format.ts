// One rule for dates, times and counts (ts-0305-xn, note 105 of the board mock). A date is Today, Yesterday, the
// weekday for two to six days ago, then the day and the short month ("1 Dec"), with the year only when it is not the
// clock's year. A time is on a 24-hour clock ("14:05"). A count of 1,000 or more has a comma, and a count of things
// has its word ("1,204 tasks", "1 task"). The data keeps ISO dates and millisecond stamps; these make the words when
// they are drawn. Every function is pure: the clock is an argument, and no locale is read, so the text is the same on
// every Mac.

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']
const DAY_MS = 86_400_000
const ISO_DAY = /^(\d{4})-(\d{2})-(\d{2})$/
const ISO_DAYS_IN_TEXT = /\d{4}-\d{2}-\d{2}/g

const pad = (n: number) => String(n).padStart(2, '0')

interface Day {
  readonly year: number
  /** 0 for January. */
  readonly month: number
  readonly date: number
}

const dayOfMs = (ms: number): Day => {
  const local = new Date(ms)
  return { year: local.getFullYear(), month: local.getMonth(), date: local.getDate() }
}

/** The local day of an ISO day (`2026-12-04`, that day as it is), a moment's ISO text, or a millisecond stamp. */
function dayOf(when: string | number): Day | null {
  if (typeof when === 'number') return Number.isNaN(when) ? null : dayOfMs(when)
  const iso = ISO_DAY.exec(when)
  if (iso !== null) return { year: Number(iso[1]), month: Number(iso[2]) - 1, date: Number(iso[3]) }
  const moment = Date.parse(when)
  return Number.isNaN(moment) ? null : dayOfMs(moment)
}

/** A day as a count on a line of days with no gaps, so that two days are subtracted without a clock's hours. */
const serialOf = (day: Day) => Date.UTC(day.year, day.month, day.date) / DAY_MS

/**
 * The day of `when` in words, against the clock's own day: `Today`, `Yesterday`, a weekday for two to six days ago,
 * `1 Dec` for older, and `1 Dec 2025` when the year is not the clock's. A day to come is the day and the short month.
 * Text that is no date comes back as it is.
 */
export function dayWords(when: string | number, now: number): string {
  const day = dayOf(when)
  if (day === null) return String(when)
  const today = dayOfMs(now)
  const apart = serialOf(today) - serialOf(day)
  if (apart === 0) return 'Today'
  if (apart === 1) return 'Yesterday'
  if (apart > 1 && apart < 7) return WEEKDAYS[new Date(Date.UTC(day.year, day.month, day.date)).getUTCDay()]!
  return `${day.date} ${MONTHS[day.month]}${day.year === today.year ? '' : ` ${day.year}`}`
}

/** A time of day on a 24-hour clock, in the person's own zone: `14:05`. */
export function clockWords(ms: number): string {
  const local = new Date(ms)
  return `${pad(local.getHours())}:${pad(local.getMinutes())}`
}

/** A moment as the day words and the time: `Yesterday 15:02`, `1 Dec 14:05`. */
export const secondWords = (ms: number): string => `${clockWords(ms)}:${pad(new Date(ms).getSeconds())}`

/** A time as a `datetime-local` field holds it, in the machine's zone. */
export function fieldTime(ms: number): string {
  const local = new Date(ms)
  return `${local.getFullYear()}-${pad(local.getMonth() + 1)}-${pad(local.getDate())}T${secondWords(ms)}`
}

export const whenWords = (ms: number, now: number): string => `${dayWords(ms, now)} ${clockWords(ms)}`

/** A text with each ISO day in it written as day words: `you, 2026-12-04` is `you, Friday`. */
export const datesIn = (text: string, now: number): string =>
  text.replace(ISO_DAYS_IN_TEXT, (day) => dayWords(day, now))

/** A count, with a comma from 1,000. The grouping is fixed, so that the text is the same on every Mac. */
export const countWords = (n: number): string => n.toLocaleString('en-US')

/** A count with its word: `1 task`, `0 tasks`, `1,204 tasks`. `many` is for a word that an s does not make plural. */
export const countOf = (n: number, one: string, many = `${one}s`): string =>
  `${countWords(n)} ${n === 1 ? one : many}`
