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
          unpushed: 3,
        }}
      />,
    )
    expect(html).toContain('2 working · 1 waiting')
    expect(html).toContain('main · 3 not pushed')
    expect(html).toContain('CPU missing')
    expect(html).toContain('RAM missing')
    expect(html).toContain('Disk missing')
    expect(html).toContain('Ports missing')
    expect(html).toContain('Limit missing')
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

  test('renders Compare models and Use for Build button in the Usage sheet', () => {
    const html = renderToString(
      <StatusBar
        defaultOpenTab="usage"
        onUseModelForBuild={() => {}}
        data={{
          workingCount: 0,
          waitingCount: 0,
          usageRows: [
            {
              runId: 'r1',
              project: 'alpha',
              epic: null,
              workflow: 'build',
              phase: 'build',
              model: 'model-a',
              costUsd: 0.12,
              outputTokens: 500,
              totalTokens: 600,
              modelTimeMs: 5000,
              waitMs: null,
              accepted: true,
              acceptedFirstTry: true,
              passedFirstTry: true,
              timestampMs: 1_000,
            },
          ],
        }}
      />,
    )
    expect(html).toContain('Compare models (build phase)')
    expect(html).toContain('model-a')
    expect(html).toContain('(&lt;10 steps)')
    expect(html).toContain('100.0')
    expect(html).toContain('Use for Build')
    expect(html).toContain('>cost<')
    expect(html).toContain('role="status"')
  })
})
