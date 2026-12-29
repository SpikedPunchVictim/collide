// The parts of the restyle that use the colour system (ts-0269-ak, notes 83 to 87 of the board mock): the state colour
// map, the grey hub chip, the plain Queue item and its warning chip, the callouts, and the shadows of what floats. Each
// view is drawn with no browser (`renderToString`); `browser/fake-parts.spec.ts` checks what the browser computes.
import { readFileSync } from 'node:fs'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { Input } from '../src/components/ui/input.tsx'
import { Callout, type CalloutTone } from '../src/components/callout.tsx'
import { CATEGORY_TONE, chipTone } from '../src/tasks/colours.ts'
import { CardButton } from '../src/tasks/CardButton.tsx'
import { CATEGORIES, type Card, type Chip } from '../src/tasks/model.ts'
import type { Category } from '../src/tasks/types.ts'
import { RunPages, type RunActions } from './support/run-pages.tsx'
import { type LoopState, initialLoopState } from '../src/loop/index.ts'
import { INDEX_CSS, schemeVars, type Vars } from './support/scheme.ts'
import { board, hostItem, run } from './support/loop-world.ts'

const css = readFileSync(INDEX_CSS, 'utf8')

/** The scheme role a variable comes to, through the `var()` aliases between them: the last name before a value. */
function leafRole(vars: Vars, name: string): string {
  let at = name
  for (;;) {
    const alias = /^var\((--[\w-]+)\)$/.exec(vars.get(at) ?? '')
    if (alias === null) return at.slice(2)
    at = alias[1]!
  }
}

const cardOf = (category: Category, chips: readonly Chip[]): Card => ({
  id: 'k|',
  key: 'k',
  title: 'A task',
  shortId: 'ts-0001',
  stage: null,
  category,
  chips,
  copy: false,
  slot: 'k|',
})

const draw = (card: Card) =>
  renderToString(<CardButton card={card} selected={false} flash={false} onSelect={() => {}} />)

describe('the state colour map (note 84)', () => {
  const ROLE_OF_TONE = {
    neutral: 'muted-foreground',
    disabled: 'text-disabled',
    info: 'info',
    warning: 'warning',
    success: 'success',
  } as const

  test('Ready is neutral, Active and Review carry a colour, and Done is success', () => {
    expect(CATEGORY_TONE).toEqual({
      backlog: 'neutral',
      ready: 'neutral',
      active: 'info',
      review: 'warning',
      done: 'success',
      dropped: 'disabled',
    })
  })

  const IDS = CATEGORIES.map((each) => each.id)

  test.each(IDS)('the colour of %s in the stylesheet is the role its tone names', (id) => {
    for (const mode of ['light', 'dark'] as const) {
      const vars = schemeVars(css, mode)
      expect(leafRole(vars, `--c-${id}`)).toBe(ROLE_OF_TONE[CATEGORY_TONE[id] as keyof typeof ROLE_OF_TONE])
    }
  })

  test('running is info, waiting on you is warning, red is for faults, blocked is neutral, done is success', () => {
    const vars = schemeVars(css, 'light')
    expect(leafRole(vars, '--working')).toBe('info')
    expect(leafRole(vars, '--waiting')).toBe('warning')
    expect(leafRole(vars, '--failed')).toBe('error')
    expect(leafRole(vars, '--blocked')).toBe('muted-foreground')
    expect(leafRole(vars, '--done')).toBe('success')
  })

  test.each(CATEGORIES.map((each) => each.id))('a %s card writes its state in words beside the colour', (id) => {
    const word = CATEGORIES.find((each) => each.id === id)!.word
    const html = draw(cardOf(id, [{ id: 'status', text: word, category: id }]))
    expect(html).toContain(`>${word}<`)
    expect(html).toContain(`data-tone="${CATEGORY_TONE[id]}"`)
  })
})

describe('hub chips are grey (note 86)', () => {
  test('"Unblocks 14" is a neutral chip, and so is "Waits on 2"', () => {
    expect(chipTone({ id: 'unblocks', text: 'Unblocks 14' })).toBe('neutral')
    expect(chipTone({ id: 'waits', text: 'Waits on 2' })).toBe('neutral')
  })

  test('the chip is drawn with the neutral tone and no colour of a state', () => {
    const html = draw(cardOf('ready', [{ id: 'unblocks', text: 'Unblocks 14' }]))
    const chip = /<span[^>]*data-tone="neutral"[^>]*>Unblocks 14</.exec(html)?.[0] ?? ''
    expect(chip).not.toBe('')
    const HUE = /[\s"](?:text|border|bg)-(?:info|warning|success|error|waiting|destructive|primary)(?:\/\d+)?[\s"]/
    expect(chip).not.toMatch(HUE)
  })

  test('a difference is warning and a collision is error, in words as well', () => {
    expect(chipTone({ id: 'divergence', text: 'In another state elsewhere' })).toBe('warning')
    expect(chipTone({ id: 'collision', text: 'Same id in 2 places' })).toBe('error')
  })
})

describe('the Queue (note 85)', () => {
  const none = async () => {}
  const actions = new Proxy({}, { get: () => none }) as unknown as RunActions
  const state: LoopState = {
    ...initialLoopState(),
    loading: false,
    boards: [board('b-1', '/work/repo')],
    boardId: 'b-1',
    followed: { board: 'b-1', task: 'scratch:1', prompt: 'Fix the typo', run: 'r-1' },
    run: run('r-1', 'scratch:1', { state: { state: 'paused', cause: 'ask_human' } }),
    items: [
      hostItem('q-1', 'r-1', 'scratch:1', 'registry.example.test'),
      hostItem('q-2', 'r-1', 'scratch:1', 'other.example.test'),
    ],
  }
  const html = renderToString(<RunPages state={state} actions={actions} nowMs={10_000_000} />)
  const queue = html.slice(html.indexOf('id="queue-heading"'))
  // A tint is a tone at part strength (`bg-warning/10`) or one of the tint roles. A solid button fill is not a tint.
  const TINT =
    new RegExp(
      '(?:^|[\\s"])(?:[a-z-]+:)*(?:bg|from|to)-' +
        '(?:(?:waiting|warning|info|working|error|destructive|success|done|primary|c-[a-z]+)\\/\\d+' +
        '|[a-z]+-(?:tint|soft))' +
        '(?=[\\s"])',
    )

  test('the pattern for a tint does see one', () => {
    expect(TINT.test('x bg-warning/10 y')).toBe(true)
    expect(TINT.test('x dark:bg-info-tint y')).toBe(true)
    expect(TINT.test('x bg-primary y')).toBe(false)
  })

  /** The class of every card and every row of the list: an item is one of them. A chip inside it is not the item. */
  const ITEM = /<(?:div|li)\b[^>]*?(?:data-slot="card"|class="flex items-center)[^>]*>/g
  const itemClasses = [...queue.matchAll(ITEM)].map((m) => /class="([^"]*)"/.exec(m[0])?.[1] ?? '')

  test('no item is tinted: the open one and the one listed under "Also waiting" are plain cards', () => {
    expect(queue).toContain('registry.example.test')
    expect(queue).toContain('Also waiting')
    expect(itemClasses.length).toBeGreaterThanOrEqual(2)
    for (const classes of itemClasses) expect(TINT.exec(` ${classes} `)?.[0], classes).toBeUndefined()
  })

  test('the "Wants to reach a host" chip carries the warning tone', () => {
    expect(queue).toMatch(/<span[^>]*data-variant="warning"[^>]*>(?:<[^>]*>)*Wants to reach a host</)
  })
})

describe('callouts (note 87)', () => {
  const TONES: readonly CalloutTone[] = ['info', 'warning', 'error']

  // A warning is drawn as the box that waits for the person: ocean, a little stronger than the other tints.
  const ROLE = { info: 'info', warning: 'ask', error: 'error' } as const

  test.each(TONES)('a %s callout has a border and a fill in its tone, and its text stays the body colour', (tone) => {
    const html = renderToString(<Callout tone={tone}>Words</Callout>)
    expect(html).toContain(`data-tone="${tone}"`)
    expect(html).toContain(`border-${ROLE[tone]}-edge`)
    expect(html).toContain(`bg-${ROLE[tone]}-tint`)
    expect(html).not.toMatch(/(?:^|[\s"])(?:[a-z-]+:)*text-(?:info|warning|error|waiting|working|destructive|failed)/)
  })

  test.each(TONES)('the %s fill and edge are roles of the scheme, a mix over the card', (tone) => {
    const role = ROLE[tone]
    const [colour, mix, edge] = role === 'ask' ? ['ocean', 'ask-mix', 60] : [role, 'tint-mix', 55]
    for (const mode of ['light', 'dark'] as const) {
      const vars = schemeVars(css, mode)
      expect(vars.get(`--${role}-tint`)).toBe(`color-mix(in srgb, var(--${colour}) var(--${mix}), var(--card))`)
      expect(vars.get(`--${role}-edge`)).toBe(`color-mix(in srgb, var(--${colour}) ${edge}%, var(--card))`)
    }
    expect(css).toContain(`--color-${role}-tint: var(--${role}-tint)`)
    expect(css).toContain(`--color-${role}-edge: var(--${role}-edge)`)
  })
})

describe('shadows (note 83)', () => {
  test('a shadow of what floats is a role of the scheme, and it differs between light and dark', () => {
    const light = schemeVars(css, 'light')
    const dark = schemeVars(css, 'dark')
    for (const name of ['--shadow-float', '--shadow-dialog']) {
      expect(light.get(name), `${name} in light`).toMatch(/rgb\(/)
      expect(dark.get(name), `${name} in dark`).toMatch(/rgb\(/)
      expect(dark.get(name)).not.toBe(light.get(name))
    }
  })

  test('the derived shadows are written beside the roles, with no colour value of their own', () => {
    const vars = schemeVars(css, 'light')
    expect(vars.get('--shadow-lg')).toBe('var(--shadow-float)')
    expect(vars.get('--shadow-card')).not.toMatch(/#|rgb\(/)
    expect(vars.get('--shadow-card')).toContain('var(--shadow-ink)')
  })

  test('a card of the Tasks page has a border at rest and no shadow class but the one for the pointer', () => {
    const html = draw(cardOf('ready', []))
    expect(html).toContain('hover:shadow-hover')
    expect(html).not.toMatch(/(?:^|[\s"])shadow-(?:xs|sm|md|lg|xl)/)
  })
})

describe('the top bar (note 87)', () => {
  test('takes 6% of the primary in light and 12% in dark, over the page', () => {
    expect(schemeVars(css, 'light').get('--chrome-mix')).toBe('6%')
    expect(schemeVars(css, 'dark').get('--chrome-mix')).toBe('12%')
    expect(schemeVars(css, 'light').get('--chrome')).toBe(
      'color-mix(in srgb, var(--primary) var(--chrome-mix), var(--background))',
    )
  })
})

describe('focus and motion (note 87)', () => {
  test('hover and focus change in 150 ms, the fast duration of the motion tokens', () => {
    expect(schemeVars(css, 'light').get('--dur-fast')).toBe('150ms')
  })

  test('reduced motion turns every transition and animation off, once, for the whole page', () => {
    const media = /@media \(prefers-reduced-motion: reduce\)\s*\{([\s\S]*?)\n\}\n/.exec(css)
    expect(media).not.toBeNull()
    const rules = media![1]!
    expect(rules).toMatch(/\*,\s*\*::before,\s*\*::after(?:,\s*::backdrop)?\s*\{[^}]*transition-duration:\s*0\.01ms\s*!important/)
    expect(rules).toMatch(/animation-iteration-count:\s*1\s*!important/)
    expect(rules).toMatch(/animation-duration:\s*0\.01ms\s*!important/)
  })

  test('the two animations with a reduced form of their own keep it: a flash still lights, a popover fades', () => {
    const media = /@media \(prefers-reduced-motion: reduce\)\s*\{([\s\S]*?)\n\}\n/.exec(css)![1]!
    expect(media).toContain(':not(.tasks-flash, .try-pop)')
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{\s*@keyframes tasks-flash/)
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{\s*@keyframes try-pop/)
  })
})

describe('focus on a field (note 87)', () => {
  test('a field shows a 3 px glow of the focus role, and a border in the primary', () => {
    const html = renderToString(<Input />)
    expect(html).toContain('focus-visible:ring-3')
    expect(html).toContain('focus-visible:ring-focus-glow')
    expect(html).toContain('focus-visible:border-primary')
    expect(html).not.toContain('shadow-xs')
  })
})
