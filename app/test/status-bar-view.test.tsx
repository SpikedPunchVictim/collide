// View tests for StatusBar (ts-0564-sb).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { StatusBar } from '../src/frame/StatusBar.tsx'

describe('StatusBar', () => {
  test('renders working/waiting counts, branch, and missing hardware readings (never zero)', () => {
    const html = renderToString(
      <StatusBar
        data={{
          workingCount: 2,
          waitingCount: 1,
          branch: 'main',
        }}
      />,
    )
    expect(html).toContain('2 working · 1 waiting')
    expect(html).toContain('main')
    expect(html).toContain('CPU missing')
    expect(html).toContain('RAM missing')
    expect(html).toContain('Disk missing')
    expect(html).toContain('Ports missing')
  })

  test('highlights nearly full memory in words as well as colour', () => {
    const html = renderToString(
      <StatusBar
        data={{
          workingCount: 1,
          waitingCount: 0,
          ramUsedBytes: 15_000_000_000,
          ramTotalBytes: 16_000_000_000,
        }}
      />,
    )
    expect(html).toContain('RAM 94% (nearly full)')
  })
})
