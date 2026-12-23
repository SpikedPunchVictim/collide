import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TooltipProvider } from '../src/components/ui/tooltip.tsx'
import { BreakdownView } from '../src/runs/Breakdown.tsx'
import {
  type CallFilters,
  NO_FILTERS,
  breakdownRows,
  callCel,
  callParams,
  timeline,
} from '../src/runs/breakdown.ts'
import { AT, CALLS, callsWorld } from './support/calls-world.ts'

// The time breakdown (ts-0404-rf), over the calls a scripted `run.calls` gives. A click on a bar is in
// `browser/fake-breakdown.spec.ts`.

async function view(phase: string | null, filters: CallFilters = NO_FILTERS): Promise<string> {
  const { owner } = callsWorld()
  const all = await owner.rpc('run.calls', callParams('r-1', phase, NO_FILTERS))
  const shown = await owner.rpc('run.calls', callParams('r-1', phase, filters))
  return renderToString(
    <TooltipProvider>
      <BreakdownView
        all={all}
        shown={shown}
        phase={phase}
        filters={filters}
        onFilters={() => {}}
        onOpenCall={() => {}}
      />
    </TooltipProvider>,
  )
}

const bars = (html: string) => [...html.matchAll(/aria-label="((?:Bash|Read)[^"]*)"/g)].map((match) => match[1]!)

describe('the whole run and one phase', () => {
  test('the whole run has every call and a Phases column', async () => {
    const html = await view(null)
    expect(bars(html)).toHaveLength(4)
    expect(html).toContain('>Phases</th>')
    expect(html).toContain('No filter: every call shows.')
  })

  test('a phase has its own calls only', async () => {
    const html = await view('review')
    expect(bars(html)).toHaveLength(1)
    expect(html).not.toContain('>Phases</th>')
    expect(html).not.toContain('Bash · cargo')
  })
})

describe('filters', () => {
  test('tool, duration and window cut the table and the timeline, and show as CEL', async () => {
    const filters = { tool: 'Bash', minMs: 2000, fromMs: AT + 15_000, toMs: AT + 30_000 }
    const html = await view(null, filters)
    expect(bars(html)).toHaveLength(1)
    expect(html).toContain('Bash · pnpm')
    expect(html).not.toContain('Bash · cargo')
    expect(callCel(null, filters)).toBe(
      `tool == "Bash" && duration_ms >= 2000 && started_ms <= ${AT + 30_000} && ended_ms >= ${AT + 15_000}`,
    )
    expect(html).toContain('duration_ms &gt;= 2000')
  })

  test('a filter that matches nothing says so', async () => {
    expect(await view(null, { ...NO_FILTERS, minMs: 60_000 })).toContain('No call matches the filter.')
  })
})

describe('a call', () => {
  test('its bar says call k of n and its result, and a failed one is marked', async () => {
    const html = await view(null)
    const [, failed] = bars(html).filter((words) => words.startsWith('Bash'))
    expect(failed).toContain('Call 2 of 2, review')
    expect(failed).toContain('3.0 s, failed')
    expect(html.match(/data-failed="true"/g)).toHaveLength(1)
  })

  test('its number counts the calls the filter hides', () => {
    const all = { calls: CALLS, phases: [], summed_ms: 0, wall_ms: 0, untimed: 0 }
    const [row] = timeline(all, [CALLS[2]!]).rows
    expect(row!.bars[0]!.words[1]).toBe('Call 2 of 2, implement')
  })
})

test('the rows split Bash by executable, take the longest first, and their shares add to one', () => {
  const rows = breakdownRows(CALLS)
  expect(rows.map((row) => [row.name, row.calls, row.totalMs, row.errors])).toEqual([
    ['Bash · cargo', 1, 10_000, 0],
    ['Bash · pnpm', 1, 3_000, 1],
    ['Read', 2, 600, 0],
  ])
  expect(rows[2]!.medianMs).toBe(300)
  expect(rows.reduce((sum, row) => sum + row.share, 0)).toBeCloseTo(1)
})

test('a line of several commands has a row that names each executable once, and its bar tells the whole line', () => {
  const line = { ...CALLS[1]!, command: 'sed -i; pnpm typecheck; grep -E; pnpm test' }
  expect(breakdownRows([line]).map((row) => row.name)).toEqual(['Bash · sed, pnpm, grep'])
  const all = { calls: [line], phases: [], summed_ms: 0, wall_ms: 0, untimed: 0 }
  expect(timeline(all, [line]).rows[0]!.bars[0]!.words[0]).toBe('Bash: sed -i; pnpm typecheck; grep -E; pnpm test')
})
