import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { EcosystemOffer } from '../src/settings/EcosystemCaches.tsx'

// The build cache offer, drawn (ts-0623-ec). Clicks need Chrome.

const noop = () => {}

describe('the build cache offer', () => {
  const html = renderToString(
    <EcosystemOffer
      state={{
        ecosystems: ['Go', 'C/C++'],
        caches: [
          { id: 'go', title: 'Go caches', detail: 'd' },
          { id: 'ccache', title: 'ccache', detail: 'd', unavailable: 'ccache is not on your PATH.' },
        ],
      }}
      failed={null}
      onSave={noop}
      onSkip={noop}
    />,
  )

  test('offers the three answers', () => {
    for (const words of ['Enable selected', 'Skip', 'Never ask for this project']) expect(html).toContain(words)
  })

  test('checks what is available and disables what is not, with why', () => {
    const boxes = html.match(/<input[^>]*>/g) ?? []
    expect(boxes.map((box) => [box.includes('checked'), box.includes('disabled')])).toEqual([
      [true, false],
      [false, true],
    ])
    expect(html).toContain('ccache is not on your PATH.')
  })
})
