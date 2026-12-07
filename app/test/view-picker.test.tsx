import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { ViewPickerBody, ruleOf } from '../src/field/ViewPicker.tsx'
import type { ViewEntry } from '../src/field/types.ts'
import { view } from './support/field-world.ts'

// The view menu's groups (ts-0283-ej; Stage 6d, note 97 of the board mock), drawn to text: the board's own views, then
// the plan pack's under a heading of their own, then any other pack's. What the rule shows on hover and focus, and what
// a click does, is in `browser/fake-filters.spec.ts`.

const noop = () => {}
const PLAN_PACK = { type: 'pack', pack: 'collide/plan' } as const
const LINT_PACK = { type: 'pack', pack: 'acme/lint' } as const

const waiting = view('collide/plan/waiting-on-me', PLAN_PACK, {
  description: 'In review, and waiting on you',
  where: "category == 'review' && fields.waiting == 'person'",
})
const carries = view('collide/plan/done-with-carries', PLAN_PACK, {
  description: 'Done, and work it carries is still open',
  where: "category == 'done'",
})
const own = [view('ready', { type: 'builtin' }), view('mine', { type: 'repo' })]

function menu(views: readonly ViewEntry[], selected: string | null = null) {
  return renderToString(<ViewPickerBody boardName="alpha" views={views} view={selected} onChoose={noop} />)
}

const at = (html: string, text: string) => html.indexOf(text)

describe('the groups of the view menu', () => {
  test('are the board, then the plan pack, each under a heading', () => {
    const html = menu([waiting, ...own, carries])
    expect(html).toContain('Views of alpha')
    expect(html).toContain('From the plan pack')
    expect(at(html, 'Views of alpha')).toBeLessThan(at(html, 'All tasks'))
    expect(at(html, '>mine<')).toBeLessThan(at(html, 'From the plan pack'))
    expect(at(html, 'From the plan pack')).toBeLessThan(at(html, 'Waiting on me'))
  })

  test('keep the board\'s own views out of the pack group, and the pack\'s out of the board group', () => {
    const html = menu([waiting, ...own])
    expect(at(html, 'Waiting on me')).toBeGreaterThan(at(html, 'From the plan pack'))
    expect(at(html, '>ready<')).toBeLessThan(at(html, 'From the plan pack'))
  })

  test('draw no pack group when no view comes from a pack', () => {
    const html = menu(own)
    expect(html).not.toContain('From the')
    expect(html).toContain('Views of alpha')
  })

  test('list the pack views by a title made from the name, with the line of each', () => {
    const html = menu([waiting, carries])
    expect(html).toContain('Waiting on me')
    expect(html).toContain('In review, and waiting on you')
    expect(html).toContain('Done with carries')
    expect(html).toContain('Done, and work it carries is still open')
    expect(html).not.toContain('collide/plan/waiting-on-me')
  })

  test('drop the "from <pack>" line of a pack view, since the heading says it', () => {
    expect(menu([waiting])).not.toContain('from collide/plan')
  })

  test('keep the source line of the board\'s own views', () => {
    const html = menu(own)
    expect(html).toContain('built in')
    expect(html).toContain('in this repo')
  })

  test('give another pack a heading with its own name, after the plan pack', () => {
    const rule = view('acme/lint/stale', LINT_PACK, { description: 'Not touched for a month', where: 'true' })
    const html = menu([rule, waiting])
    expect(html).toContain('From the acme/lint pack')
    expect(at(html, 'From the plan pack')).toBeLessThan(at(html, 'From the acme/lint pack'))
    expect(at(html, 'From the acme/lint pack')).toBeLessThan(at(html, 'Stale'))
  })

  test('draw a pack view with no description as its title alone', () => {
    const bare = view('collide/plan/spikes', PLAN_PACK, { where: "kind == 'spike'" })
    const html = menu([bare])
    expect(html).toContain('Spikes')
    expect(html).not.toContain('kind ==')
    expect(html).not.toContain('from collide/plan')
    const row = html.slice(at(html, 'Spikes'), html.indexOf('</button>', at(html, 'Spikes')))
    expect(row).not.toContain('text-xs')
  })

  test('say that a pack view has an error', () => {
    const broken: ViewEntry = { ...waiting, error: 'where: no such field' }
    expect(menu([broken])).toContain('In review, and waiting on you · has an error')
  })

  test('say that a pack view with no description has an error', () => {
    const broken: ViewEntry = { ...view('collide/plan/spikes', PLAN_PACK), error: 'where: no such field' }
    expect(menu([broken])).toContain('has an error')
  })

  test('mark the selected pack view, and only it', () => {
    const html = menu([waiting, carries], 'collide/plan/waiting-on-me')
    expect(html.match(/aria-current="true"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-current="true"[^>]*>(?:(?!<\/button>)[^])*Waiting on me/)
  })
})

describe('the rule of a pack view', () => {
  test('is its where text', () => {
    expect(ruleOf({ name: 'a', where: "category == 'review'" })).toBe("category == 'review'")
  })

  test('is its where text on one line', () => {
    expect(ruleOf({ name: 'a', where: "category == 'review'\n  && x" })).toBe("category == 'review' && x")
  })

  test('adds the filter and the view it starts from, each named', () => {
    expect(ruleOf({ name: 'a', over: 'ready', filter: "'x' in labels" })).toBe("over: ready · filter: 'x' in labels")
    expect(ruleOf({ name: 'a', where: 'true', filter: 'false' })).toBe('where: true · filter: false')
  })

  test('is empty for a view with no rule text', () => {
    expect(ruleOf({ name: 'a', include: ['plan:ts-0001-aa'] })).toBe('')
  })
})
