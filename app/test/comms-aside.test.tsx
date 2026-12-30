import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { CommsAside } from '../src/comms/CommsAside.tsx'

describe('CommsAside notes preview', () => {
  test('does not nest Markdown link buttons inside an outer button', () => {
    const html = renderToString(
      <CommsAside
        title="scratch:new"
        note={{ purpose: '', body: 'See [docs](https://example.com)', savedAt: 0 }}
        pins={[]}
        canEnd={false}
        onSavePurpose={() => {}}
        onSaveBody={() => {}}
        onUnpin={() => {}}
        onEndSession={async () => null}
      />,
    )

    expect(html).toContain('Open the notes')
    expect(html).toContain('class="md-link"')
    // Ensure no <button> element opens another <button> before closing.
    let depth = 0
    let maxDepth = 0
    for (const match of html.matchAll(/<(\/?)button\b/g)) {
      depth += match[1] === '/' ? -1 : 1
      if (depth > maxDepth) maxDepth = depth
    }
    expect(maxDepth).toBe(1)
  })
})
