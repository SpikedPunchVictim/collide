// View tests for PhaseDigest's cost strips (ts-0442-er).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { PhaseDigest, type PhaseDigestProps } from '../src/runs/PhasePanel.tsx'

const digest = (record: PhaseDigestProps['record']) =>
  renderToString(
    <PhaseDigest
      phase={{
        name: 'build',
        kind: 'agent',
        round: 1,
        instances: [],
        gate_results: {},
        started_ms: 0,
        ended_ms: 120_000,
      }}
      commands={[]}
      report={null}
      diff={null}
      problem={null}
      record={record}
      onOpenFile={() => {}}
    />,
  )

const shows = (name: string, value: string) => `${name}<!-- -->: </dt><dd class="inline">${value}</dd>`

describe('PhaseDigest', () => {
  test('says unknown, never zero, for what was not recorded', () => {
    const html = digest(null)
    for (const name of [
      'Cost (API-equivalent)',
      'Input',
      'Cache hit',
      'Active',
      'Waiting',
      'CPU',
      'Peak memory',
      'Start weight',
      'Peak context',
      'Compactions',
      'Cold returns',
    ]) {
      expect(html).toContain(shows(name, 'unknown'))
    }
    expect(html).toContain(shows('Wall', '2.0 m'))
  })

  test('shows the recorded figures', () => {
    const html = digest({
      calls: [
        {
          phase: 'build',
          scope: 'turn',
          quality: 'exact',
          input: 2000,
          output: 100,
          cache_read: 6000,
          cost: { amount: 0.75, currency: 'USD' },
        },
      ],
      phases: [
        {
          phase: 'build',
          active_ms: 90_000,
          wait_ms: 30_000,
          cpu_ms: 2500,
          max_rss_bytes: 3_145_728,
          context: {
            start_weight: 31_200,
            peak_context: 64_000,
            compactions: [{ trigger: 'auto', tokens_before: 60_000, tokens_after: 25_000, duration_ms: 8_000, mid_task: true, wall_ms: 1 }],
            cold_returns: [{ cause: 'usage_limit', idle_ms: 3_900_000, wall_ms: 2, context_before: 55_000 }],
          },
        },
      ],
    })
    expect(html).toContain(shows('Cost (API-equivalent)', '$0.7500'))
    expect(html).toContain(shows('Input', '2,000'))
    expect(html).toContain(shows('Cache hit', '75%'))
    expect(html).toContain(shows('Active', '1.5 m'))
    expect(html).toContain(shows('Waiting', '0.5 m'))
    expect(html).toContain(shows('CPU', '2.5 s'))
    expect(html).toContain(shows('Peak memory', '3.0 MB'))
    expect(html).toContain(shows('Workspace disk', 'unknown'))
    expect(html).toContain(shows('Start weight', '31,200 tokens (measured)'))
    expect(html).toContain(shows('Peak context', '64,000 tokens (measured)'))
    expect(html).toContain(shows('Compactions', '1 (1 mid-task)'))
    expect(html).toContain(shows('Cold returns', '1 (usage_limit)'))
    expect(html).toContain('aria-label="Context findings"')
    expect(html).toContain('Potential saving (<!-- -->estimated<!-- -->):')
    expect(html).toContain('16,800 tokens per phase start')
  })

  test('shows unknown for context fields when a phase row omits context', () => {
    const html = digest({
      calls: [],
      phases: [{ phase: 'build', active_ms: 90_000, wait_ms: 30_000 }],
    })
    for (const name of ['Start weight', 'Peak context', 'Compactions', 'Cold returns']) {
      expect(html).toContain(shows(name, 'unknown'))
    }
    expect(html).not.toContain('No context waste findings.')
  })
})
