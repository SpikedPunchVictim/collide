// View tests for PhaseDigest phase cost strip (ts-0442-er).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { PhaseDigest } from '../src/runs/PhasePanel.tsx'

describe('PhaseDigest', () => {
  test('shows API-equivalent cost and active duration, and unknown (never zero) for unrecorded metrics', () => {
    const html = renderToString(
      <PhaseDigest
        phase={{
          name: 'build',
          kind: 'agent',
          round: 1,
          instances: [],
          gate_results: {},
          started_ms: 1_000,
          ended_ms: 13_000,
          spend_usd: 0.42,
        }}
        commands={[]}
        report={null}
        diff={null}
        problem={null}
        onOpenFile={() => {}}
      />,
    )
    expect(html).toContain('aria-label="Phase cost"')
    expect(html).toContain('$0.42 (API-equivalent est.)')
    expect(html).toContain('Wall: </dt><dd class="inline">12s</dd>')
    expect(html).toContain('Active: </dt><dd class="inline">unknown</dd>')
    expect(html).toContain('Tokens: </dt><dd class="inline">unknown</dd>')
    expect(html).toContain('Cache hit: </dt><dd class="inline">unknown</dd>')
    expect(html).toContain('Wait: </dt><dd class="inline">unknown</dd>')
    expect(html).toContain('Memory peak: </dt><dd class="inline">unknown</dd>')
  })
})
