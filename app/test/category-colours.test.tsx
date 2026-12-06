import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TracksPreview } from '../src/frame/TracksPreview.tsx'

// The category colours of the board mock are tokens of `index.css` (Stage 6a, Category colours), and the frame's Tracks
// preview uses them in place of the neutral primary it was drawn with.

const css = readFileSync(join(import.meta.dirname, '..', 'src', 'index.css'), 'utf8')
const CATEGORIES = ['backlog', 'ready', 'active', 'review', 'done', 'dropped']

describe('the category colours', () => {
  test.each(CATEGORIES)('%s has a token, and a colour registered for utilities', (category) => {
    expect(css).toContain(`--c-${category}:`)
    expect(css).toContain(`--color-c-${category}: var(--c-${category})`)
  })

  // The state tones are roles of the scheme (ts-0268-wz): each names a colour, and so follows both themes.
  test.each(['working', 'waiting', 'blocked', 'done'])('the state colour %s is a role of the scheme', (state) => {
    expect(css.match(new RegExp(`--${state}:\\s*var\\(--[\\w-]+\\);`, 'g'))).toHaveLength(1)
    expect(css).toContain(`--color-${state}: var(--${state})`)
  })

  // The mock's map (note 84): a queued task is normal, so Ready is neutral; the colour goes to Active and Review.
  test.each([
    ['backlog', 'blocked'],
    ['ready', 'muted-foreground'],
    ['active', 'working'],
    ['review', 'waiting'],
    ['done', 'done'],
    ['dropped', 'text-disabled'],
  ])('%s is drawn in the role %s', (category, role) => {
    expect(css).toContain(`--c-${category}: var(--${role});`)
  })

  test('the Tracks preview draws its phases and its live dot with them', () => {
    const html = renderToString(<TracksPreview onOpenLoop={() => {}} />)
    expect(html).toContain('bg-c-done')
    expect(html).toContain('bg-c-active')
    expect(html).not.toMatch(/bg-primary\/(15|25)|ring-primary|bg-primary"/)
  })
})
