// One rule for dates, times and counts (ts-0305-xn, note 105 of the board mock). Every time here is a local one, made
// with `new Date(y, m, d, h, min)`, and the clock is an argument: no test reads the real date or the real locale.
import { readFileSync, readdirSync } from 'node:fs'
import { join, relative } from 'node:path'
import { describe, expect, test } from 'vitest'
import { clockWords, countOf, countWords, datesIn, dayWords, whenWords } from '../src/lib/format.ts'

/** A local time: `at(2026, 12, 8, 14, 5)` is 8 December 2026, 14:05, as month 12 is written. */
const at = (year: number, month: number, day: number, hour = 12, minute = 0) =>
  new Date(year, month - 1, day, hour, minute).getTime()

/** Tuesday 8 December 2026, at noon. */
const NOW = at(2026, 12, 8)

describe('dayWords', () => {
  test('says Today for the clock day', () => {
    expect(dayWords(at(2026, 12, 8, 9, 30), NOW)).toBe('Today')
  })

  test('says Yesterday for the day before', () => {
    expect(dayWords(at(2026, 12, 7, 16, 20), NOW)).toBe('Yesterday')
  })

  test.each([
    [6, 'Sunday'],
    [5, 'Saturday'],
    [4, 'Friday'],
    [3, 'Thursday'],
    [2, 'Wednesday'],
  ])('says the weekday for 2026-12-0%i', (day, weekday) => {
    expect(dayWords(at(2026, 12, day), NOW)).toBe(weekday)
  })

  test('says the day and the short month from seven days ago', () => {
    expect(dayWords(at(2026, 12, 1), NOW)).toBe('1 Dec')
    expect(dayWords(at(2026, 11, 28), NOW)).toBe('28 Nov')
  })

  test('adds the year only when it is not the clock year', () => {
    expect(dayWords(at(2025, 12, 1), NOW)).toBe('1 Dec 2025')
    expect(dayWords(at(2026, 1, 1), NOW)).toBe('1 Jan')
    expect(dayWords(at(2025, 12, 31), NOW)).toBe('31 Dec 2025')
  })

  test('reads the day against the clock year, not the real one', () => {
    expect(dayWords(at(2026, 12, 8), at(2027, 1, 3))).toBe('8 Dec 2026')
    expect(dayWords(at(2026, 12, 30), at(2027, 1, 3))).toBe('Wednesday')
  })

  test('counts the days across a month boundary', () => {
    const now = at(2026, 3, 2)
    expect(dayWords(at(2026, 3, 1), now)).toBe('Yesterday')
    expect(dayWords(at(2026, 2, 28), now)).toBe('Saturday')
    expect(dayWords(at(2026, 2, 23), now)).toBe('23 Feb')
  })

  test('counts a leap day', () => {
    expect(dayWords(at(2028, 2, 29), at(2028, 3, 1))).toBe('Yesterday')
    expect(dayWords(at(2028, 2, 29), at(2028, 3, 10))).toBe('29 Feb')
    expect(dayWords(at(2028, 2, 29), at(2029, 2, 28))).toBe('29 Feb 2028')
  })

  test('compares calendar days, not spans of 24 hours', () => {
    expect(dayWords(at(2026, 12, 7, 23, 59), at(2026, 12, 8, 0, 5))).toBe('Yesterday')
    expect(dayWords(at(2026, 12, 8, 0, 5), at(2026, 12, 8, 23, 59))).toBe('Today')
  })

  test('reads an ISO day as that local day, and gives the day a millisecond stamp gives', () => {
    expect(dayWords('2026-12-08', NOW)).toBe('Today')
    expect(dayWords('2026-12-07', NOW)).toBe('Yesterday')
    expect(dayWords('2026-12-04', NOW)).toBe('Friday')
    expect(dayWords('2025-12-01', NOW)).toBe('1 Dec 2025')
    expect(dayWords('2026-12-04', NOW)).toBe(dayWords(at(2026, 12, 4, 0, 0), NOW))
    expect(dayWords('2026-12-04', NOW)).toBe(dayWords(at(2026, 12, 4, 23, 59), NOW))
  })

  test('reads an ISO date with a time as the local day of that moment', () => {
    expect(dayWords(new Date(at(2026, 12, 7, 20, 15)).toISOString(), NOW)).toBe('Yesterday')
  })

  test('says the day and the short month for a day to come, with the year when it is not this one', () => {
    expect(dayWords(at(2026, 12, 20), NOW)).toBe('20 Dec')
    expect(dayWords(at(2027, 1, 2), NOW)).toBe('2 Jan 2027')
    expect(dayWords('2026-12-09', NOW)).toBe('9 Dec')
  })

  test('gives back text that is no date, as it is', () => {
    expect(dayWords('next week', NOW)).toBe('next week')
  })
})

describe('clockWords', () => {
  test.each([
    [0, 5, '00:05'],
    [9, 7, '09:07'],
    [12, 0, '12:00'],
    [14, 5, '14:05'],
    [23, 59, '23:59'],
  ])('writes %i h %i min as %s, on a 24-hour clock', (hour, minute, words) => {
    expect(clockWords(at(2026, 12, 8, hour, minute))).toBe(words)
  })

  test('has no AM or PM, whatever the language of the machine', () => {
    const before = process.env.LANG
    process.env.LANG = 'en_US.UTF-8'
    try {
      expect(clockWords(at(2026, 12, 8, 15, 2))).toBe('15:02')
    } finally {
      if (before === undefined) delete process.env.LANG
      else process.env.LANG = before
    }
  })
})

describe('whenWords', () => {
  test('puts the day words, a space and the time together', () => {
    expect(whenWords(at(2026, 12, 8, 10, 12), NOW)).toBe('Today 10:12')
    expect(whenWords(at(2026, 12, 7, 15, 2), NOW)).toBe('Yesterday 15:02')
    expect(whenWords(at(2026, 12, 3, 8, 30), NOW)).toBe('Thursday 08:30')
    expect(whenWords(at(2026, 12, 1, 14, 5), NOW)).toBe('1 Dec 14:05')
    expect(whenWords(at(2025, 11, 20, 14, 5), NOW)).toBe('20 Nov 2025 14:05')
  })
})

describe('datesIn', () => {
  test('writes each ISO day of a text as day words, and leaves the rest', () => {
    expect(datesIn('you, 2026-12-04', NOW)).toBe('you, Friday')
    expect(datesIn('you, from the review of run R-120, 2026-12-05', NOW)).toBe(
      'you, from the review of run R-120, Saturday',
    )
    expect(datesIn('2026-12-08 and 2025-11-30', NOW)).toBe('Today and 30 Nov 2025')
  })

  test('leaves a text with no date as it is', () => {
    expect(datesIn('run R-123, as it ended', NOW)).toBe('run R-123, as it ended')
  })
})

describe('countWords', () => {
  test.each([
    [0, '0'],
    [1, '1'],
    [999, '999'],
    [1000, '1,000'],
    [1204, '1,204'],
    [1_000_000, '1,000,000'],
  ])('writes %i as %s', (n, words) => {
    expect(countWords(n)).toBe(words)
  })
})

describe('countOf', () => {
  test('puts the count with its word, in the singular for one only', () => {
    expect(countOf(0, 'task')).toBe('0 tasks')
    expect(countOf(1, 'task')).toBe('1 task')
    expect(countOf(2, 'task')).toBe('2 tasks')
  })

  test('puts a comma in the count from 1,000', () => {
    expect(countOf(1204, 'task')).toBe('1,204 tasks')
    expect(countOf(1000, 'task')).toBe('1,000 tasks')
    expect(countOf(999, 'task')).toBe('999 tasks')
  })

  test('takes the plural when the word is not made by an s', () => {
    expect(countOf(1, 'search', 'searches')).toBe('1 search')
    expect(countOf(2, 'search', 'searches')).toBe('2 searches')
    expect(countOf(1204, 'search', 'searches')).toBe('1,204 searches')
  })
})

describe('the app writes no date or time of its own', () => {
  const SRC = join(import.meta.dirname, '..', 'src')
  const sources = (dir: string): string[] =>
    readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
      const path = join(dir, entry.name)
      if (entry.isDirectory()) return sources(path)
      return /\.tsx?$/.test(entry.name) ? [path] : []
    })

  test('no locale clock or date, and no hand-made clock, outside lib/format.ts', () => {
    const own = /toLocale(?:Time|Date)?String|\.getHours\(|\.getMinutes\(/
    const found = sources(SRC)
      .filter((path) => relative(SRC, path) !== join('lib', 'format.ts'))
      .filter((path) => own.test(readFileSync(path, 'utf8')))
      .map((path) => relative(SRC, path))
    expect(found).toEqual([])
  })
})
