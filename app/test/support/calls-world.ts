// A two-phase run with the tool calls `run.calls` gives for it (ts-0404-rf): a slow command, two calls at
// once, a failed one, and the output log that holds each call far enough back to be off its newest page.
import type { OutputEntry } from '../../src/components/types.ts'
import type { Call } from '../../src/runs/breakdown.ts'
import { FieldWorld } from './field-world.ts'
import { run } from './loop-world.ts'

export const AT = Date.UTC(2026, 10, 13, 9, 0, 0)

const call = (
  id: string,
  phase: string,
  tool: string,
  from: number,
  to: number,
  over: Partial<Call> = {},
): Call => ({
  call_id: id,
  phase,
  tool,
  started_ms: AT + from,
  ended_ms: AT + to,
  duration_ms: to - from,
  counted_ms: to - from,
  result: 'ok',
  ...over,
})

export const CALLS: Call[] = [
  call('c1', 'implement', 'Read', 1_000, 1_200),
  call('c2', 'implement', 'Bash', 2_000, 12_000, { command: 'cargo test' }),
  call('c3', 'implement', 'Read', 3_000, 3_400),
  call('c4', 'review', 'Bash', 20_000, 23_000, { command: 'pnpm test', result: 'failed' }),
]

function log(phase: string): OutputEntry[] {
  const own = CALLS.filter((each) => each.phase === phase)
  const events: OutputEntry['event'][] = [
    ...own.map((each) => ({
      type: 'tool_call' as const,
      id: each.call_id,
      tool: each.tool,
      kind: 'execute' as const,
      input: `${phase} call ${each.call_id}`,
    })),
    ...Array.from({ length: 300 }, (_, line) => ({ type: 'message' as const, text: `line ${line}` })),
  ]
  return events.map((event, index) => ({ index, wall_ms: AT + index, event }))
}

export function callsWorld(): FieldWorld {
  const world = new FieldWorld()
  const phase = (name: string) => ({
    name,
    kind: 'agent' as const,
    round: 1,
    instances: [{ id: `r-1-${name}`, session_id: `session-${name}`, state: { state: 'running' as const } }],
    gate_results: {},
  })
  world.seed('b-alpha', 'scratch:1', 'A timed task', run('r-1', 'scratch:1', { phases: [phase('implement'), phase('review')] }))
  world.calls.set('r-1', CALLS)
  // The fake serves one log for all the phases of a run.
  world.outputs.set('r-1', log('implement'))
  return world
}
