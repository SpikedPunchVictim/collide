// The four list states as one part (ts-0309-ga; note 106 of the board mock): each kind draws its parts, the loading
// bars wait about a second on a clock a test moves, the error keeps its rows as of the last read, and denied is never
// an alert.
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { LIST_STATE_DELAY_MS, ListState, LoadingBars, startDelay } from '../src/components/list-state.tsx'
import { FakeClock } from './support/fake-clock.ts'
import { type MiniEl, parse } from './support/mini-dom.ts'

const noop = () => {}
const count = (html: string, part: string) => html.split(part).length - 1
const walk = (el: MiniEl): MiniEl[] => [el, ...el.nodes.flatMap((node) => (typeof node === 'string' ? [] : walk(node)))]
const textOf = (el: MiniEl): string => el.nodes.map((node) => (typeof node === 'string' ? node : textOf(node))).join('')

describe('the loading state', () => {
  test('draws three bars shaped like rows, busy, with hidden words', () => {
    const html = renderToString(<LoadingBars label="Loading the queue" />)
    expect(html).toContain('role="status"')
    expect(html).toContain('aria-busy="true"')
    expect(html).toContain('<span class="sr-only">Loading the queue</span>')
    expect(html).toContain('width:82%')
    expect(html).toContain('width:64%')
    expect(html).toContain('width:72%')
  })

  test('draws nothing before its delay, and the bars at once with no delay', () => {
    expect(renderToString(<ListState kind="loading" label="Loading the queue" />)).toBe('')
    expect(renderToString(<ListState kind="loading" label="Loading the queue" delayMs={0} />)).toContain('aria-busy')
  })

  test('the delay is about a second, on the clock it is given', () => {
    expect(LIST_STATE_DELAY_MS).toBe(1000)
    const clock = new FakeClock()
    let shown = false
    startDelay(clock, LIST_STATE_DELAY_MS, () => (shown = true))
    clock.advance(999)
    expect(shown).toBe(false)
    clock.advance(1)
    expect(shown).toBe(true)
  })

  test('a read that ends before the delay never draws the bars', () => {
    const clock = new FakeClock()
    let shown = false
    const cancel = startDelay(clock, LIST_STATE_DELAY_MS, () => (shown = true))
    clock.advance(400)
    cancel()
    clock.advance(5_000)
    expect(shown).toBe(false)
    expect(clock.pending()).toBe(0)
  })
})

describe('the empty state', () => {
  test('is one bold line and one small line', () => {
    const html = renderToString(<ListState kind="empty" title="Nothing here." hint="A task shows here when it is ready to start." />)
    expect(html).toContain('<b class="font-semibold">Nothing here.</b>')
    expect(html).toContain('<small class="text-xs text-muted-foreground">A task shows here when it is ready to start.</small>')
    expect(html).not.toContain('role=')
  })
})

describe('the error state', () => {
  const at = new Date(2026, 11, 20, 10, 12).getTime()

  test('is a red alert with the words in bold, the reason, and Retry', () => {
    const html = renderToString(
      <ListState kind="error" title="What waits for you could not be read." reason="The daemon did not answer." onRetry={noop} />,
    )
    expect(html).toContain('role="alert"')
    expect(html).toContain('data-tone="error"')
    expect(html).toContain('<b class="font-semibold">What waits for you could not be read.</b>')
    expect(html).toContain('The daemon did not answer.')
    expect(html).toMatch(/<button[^>]*>Retry<\/button>/)
    expect(html).not.toContain('As of')
  })

  test('keeps the rows it was given and marks them as of the last read', () => {
    const html = renderToString(
      <ListState kind="error" title="What waits for you could not be read." reason="No answer." onRetry={noop} asOf={at}>
        <p>card one</p>
      </ListState>,
    )
    expect(html).toContain('As of 10:12')
    expect(html).toContain('<p>card one</p>')
  })

  test('Retry calls its handler once', () => {
    let retried = 0
    const element = ListState({
      kind: 'error',
      title: 'x',
      reason: 'y',
      onRetry: () => (retried += 1),
    })
    const button = findButton(element, 'Retry')
    button.props.onClick()
    expect(retried).toBe(1)
  })
})

describe('the denied state', () => {
  test('is a neutral note, not an alert, with the title, why and its one button', () => {
    const html = renderToString(
      <ListState
        kind="denied"
        title="Design tracker is not trusted"
        why="Its tasks are not read until you trust it."
        action="Review and trust…"
        onAction={noop}
      />,
    )
    expect(html).toContain('role="note"')
    expect(html).toContain('data-tone="info"')
    expect(html).not.toContain('role="alert"')
    expect(html).not.toContain('data-tone="error"')
    expect(html).toContain('<b class="font-semibold">Design tracker is not trusted.</b>')
    expect(html).toContain('Its tasks are not read until you trust it.')
    expect(count(html, '<button')).toBe(1)
    const buttons = walk(parse(html)).filter((el) => el.tag === 'button')
    expect(buttons.map(textOf)).toEqual(['Review and trust…'])
  })
})

// Finds the button with these words in a tree of elements, without a browser.
// biome-ignore lint/suspicious/noExplicitAny: a test walks React elements by hand
function findButton(node: any, words: string): any {
  if (node === null || typeof node !== 'object') return null
  if (Array.isArray(node)) {
    for (const each of node) {
      const found = findButton(each, words)
      if (found !== null) return found
    }
    return null
  }
  const children = node.props?.children
  if (typeof node.props?.onClick === 'function' && (children === words || (Array.isArray(children) && children.includes(words)))) {
    return node
  }
  return findButton(children, words)
}
