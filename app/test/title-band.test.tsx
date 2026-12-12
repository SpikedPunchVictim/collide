import { createRef, isValidElement, type ReactElement, type ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TitleBand } from '../src/frame/TitleBand.tsx'

// The title band (ts-0306-ea; note 107 of the board mock): the page's name as its one heading, a line of what the page
// covers, and the main action at the right. It scrolls with the page.

const text = (html: string) => html.replace(/<[^>]*>/g, '|').replace(/\|+/g, '|')

/** Every element of a tree that a component returned, outermost first. The band has no hooks, so it is called. */
function elements(node: ReactNode): ReactElement<Record<string, unknown>>[] {
  if (Array.isArray(node)) return node.flatMap(elements)
  if (!isValidElement<Record<string, unknown>>(node)) return []
  return [node, ...elements(node.props.children as ReactNode)]
}

describe('the title band', () => {
  const action = <button type="button">Back to the board</button>

  test('draws the name as the one level-1 heading', () => {
    const html = renderToString(<TitleBand name="Settings" scope="Choices for alpha" action={action} />)
    expect(html.match(/<h1[ >]/g)).toHaveLength(1)
    expect(html).toMatch(/<h1[^>]*>Settings<\/h1>/)
  })

  test('draws the name, then the scope, then the action', () => {
    const html = renderToString(<TitleBand name="Settings" scope="Choices for alpha" action={action} />)
    expect(text(html)).toMatch(/\|Settings\|Choices for alpha\|+Back to the board\|/)
  })

  test('draws the scope in the muted colour', () => {
    const html = renderToString(<TitleBand name="Settings" scope="Choices for alpha" />)
    expect(html).toMatch(/<span class="[^"]*text-muted-foreground[^"]*">Choices for alpha<\/span>/)
  })

  test('draws no action slot when there is no action', () => {
    const html = renderToString(<TitleBand name="Settings" scope="Choices for alpha" />)
    expect(html).not.toContain('<button')
    expect(html).not.toContain('grow')
  })

  test('passes headingRef to the heading, which the focus can reach', () => {
    const ref = createRef<HTMLHeadingElement>()
    const heading = elements(TitleBand({ name: 'Settings', scope: 'x', headingRef: ref })).find(
      (element) => element.type === 'h1',
    )
    expect(heading?.props.ref).toBe(ref)
    expect(heading?.props.tabIndex).toBe(-1)
  })

  test('is not sticky and not fixed', () => {
    const html = renderToString(<TitleBand name="Settings" scope="x" action={action} />)
    const classes = [...html.matchAll(/class="([^"]*)"/g)].flatMap((hit) => (hit[1] ?? '').split(/\s+/))
    expect(classes.filter((name) => /sticky|fixed|top-0/.test(name))).toEqual([])
  })
})
