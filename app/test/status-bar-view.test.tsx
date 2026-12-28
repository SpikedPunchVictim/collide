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
    expect(html).not.toContain('<progress')
    expect(html).toContain('Disk missing')
    expect(html).toContain('Ports missing')
    expect(html).toContain('Limit missing')
  })

  test('lists the branches in the Branches sheet', () => {
    const html = renderToString(
      <StatusBar
        defaultOpenTab="branches"
        data={{
          workingCount: 0,
          waitingCount: 0,
          branches: [{ name: 'collide', branch: 'feature/x', unpushed: 2 }],
        }}
      />,
    )
    expect(html).toContain('feature/x')
    expect(html).toContain('2 not pushed')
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
    expect(html).toContain('value="94"')
    expect(html).toContain('accent-waiting')
  })

  test('renders progress meters to the left of CPU and RAM values when present', () => {
    const html = renderToString(
      <StatusBar
        data={{
          workingCount: 0,
          waitingCount: 0,
          cpuPercent: 37.4,
          ramUsedBytes: 4_000_000_000,
          ramTotalBytes: 16_000_000_000,
        }}
      />,
    )
    expect(html).toMatch(/<progress[^>]*value="37"[^>]*accent-\[var\(--us3\)\][^>]*><\/progress>CPU 37%/)
    expect(html).toMatch(/<progress[^>]*value="25"[^>]*accent-\[var\(--us2\)\][^>]*><\/progress>RAM 25%/)
  })

  test('renders Compare models and Use for Build button in the Usage sheet', () => {
    const html = renderToString(
      <StatusBar
        defaultOpenTab="usage"
        onUseModel={() => {}}
        data={{
          workingCount: 0,
          waitingCount: 0,
          usage: {
            steps: [
              {
                run: 'r1',
                workflow: 'build',
                phase: 'build',
                model: 'model-a',
                cost_usd: 0.12,
                output_tokens: 500,
                model_ms: 5000,
                speed_tokens: 500,
                accepted: false,
                first_time: false,
                phase_first_time: true,
                at_ms: Date.now(),
              },
            ],
            limits: [],
          },
        }}
      />,
    )
    expect(html).toContain('Compare models')
    expect(html).toContain('model-a')
    expect(html).toContain('100 (100 to 100)')
    expect(html).toContain('missing')
    expect(html).toContain('Use for Build')
    expect(html).toContain('Claude has reported no limit.')
    expect(html).toContain('role="status"')
  })
})
