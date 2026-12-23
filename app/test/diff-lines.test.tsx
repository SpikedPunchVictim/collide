import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { DiffLines } from '../src/drawer/DiffLines.tsx'
import { patchLines } from '../src/drawer/diff.ts'

// The lines both the diff window and the review card draw (ts-0242-dl): one component, so a patch looks the same in
// each. The window's own scroll and views are in `browser/fake-diff.spec.ts`.

const PATCH = [
  'diff --git a/src/a.ts b/src/a.ts',
  '--- a/src/a.ts',
  '+++ b/src/a.ts',
  '@@ -1,3 +1,3 @@',
  ' keep',
  '-old',
  '+new',
  ' tail',
  '',
].join('\n')

const draw = (patch: string, first = -1) =>
  renderToString(<DiffLines lines={patchLines(patch)} first={first} view="changes" />)

/** Each row's attributes and text: the kind, the line number it shows, its mark, and the line. */
function rows(html: string) {
  return [...html.matchAll(/<div data-kind="(\w+)"([^>]*)>(.*?)<\/div>/g)].map((each) => {
    const spans = [...each[3]!.matchAll(/<span[^>]*>([^<]*)<\/span>/g)].map((span) => span[1]!)
    return { kind: each[1]!, attrs: each[2]!, number: spans[0], mark: spans[1], text: spans[2] }
  })
}

describe('a patch drawn as lines', () => {
  const drawn = rows(draw(PATCH))

  test('draws a row for each kind of line, in order', () => {
    expect(drawn.map((row) => row.kind)).toEqual(['meta', 'meta', 'meta', 'hunk', 'ctx', 'del', 'add', 'ctx'])
  })

  test('marks an added line with a plus and a removed line with a minus', () => {
    expect(drawn.filter((row) => row.kind === 'add' || row.kind === 'del').map((row) => row.mark)).toEqual(['−', '+'])
  })

  test('numbers a kept and an added line, and gives a removed line and the headers no number', () => {
    expect(drawn.map((row) => row.number)).toEqual(['', '', '', '', '1', '', '2', '3'])
  })

  test('keeps the file line and the hunk line as git wrote them', () => {
    expect(drawn[0]!.text).toBe('diff --git a/src/a.ts b/src/a.ts')
    expect(drawn[3]!.text).toBe('@@ -1,3 +1,3 @@')
  })

  test('colors an added line as done and a removed line as an error, from the tokens', () => {
    const html = draw(PATCH)
    expect(html).toMatch(/data-kind="add"[^>]*class="[^"]*bg-c-done\/20/)
    expect(html).toMatch(/data-kind="del"[^>]*class="[^"]*bg-destructive\/20/)
    expect(html).toMatch(/data-kind="hunk"[^>]*class="[^"]*bg-muted/)
  })

  test('wraps a long line instead of scrolling the page sideways', () => {
    const html = draw(PATCH)
    expect(html).toMatch(/class="[^"]*min-w-0[^"]*break-all[^"]*whitespace-pre-wrap/)
    expect(html).not.toContain('overflow-x')
  })

  test('says which view it draws, and marks only the first change when it is told which', () => {
    const html = draw(PATCH, 5)
    expect(html).toContain('data-diff="changes"')
    expect(html.match(/data-first-change/g)).toHaveLength(1)
    expect(html).toMatch(/data-kind="del"[^>]*data-first-change/)
  })
})
