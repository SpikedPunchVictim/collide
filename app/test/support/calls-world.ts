// A two-phase run with the tool calls `run.calls` gives for it (ts-0404-rf): a slow command, two calls at
// once, a failed one, and the output log that holds each call far enough back to be off its newest page.
import type { OutputEntry } from '../../src/components/types.ts'
import type { Call } from '../../src/runs/breakdown.ts'
import { TasksWorld, task } from './tasks-world.ts'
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

export function callsWorld(): TasksWorld {
  const world = new TasksWorld()
  const phase = (name: string) => ({
    name,
    kind: 'agent' as const,
    round: 1,
    instances: [{ id: `r-1-${name}`, session_id: `session-${name}`, state: { state: 'running' as const } }],
    gate_results: {},
  })
  world.seed('b-alpha', 'scratch:1', 'A timed task', run('r-1', 'scratch:1', { phases: [phase('implement'), phase('review')] }))
  world.listing.push(task('plan:ep-001-aa', 'Build speed', 'ready', 'ready', { kind: 'epic' }))
  let createdCount = 0
  world.owner.handle('task.create', (params) => {
    createdCount += 1
    const suffix = ['aa', 'bb', 'cc', 'dd'][createdCount - 1] ?? 'zz'
    const id = `ts-${String(createdCount).padStart(4, '0')}-${suffix}`
    const key = `plan:${id}`
    const created = task(key, params.title, 'ready', 'ready', {
      kind: params.kind ?? 'task',
      collections: params.epic ? [`plan:${params.epic}`] : [],
      fields: {
        ...(params.root ? { root: params.root } : {}),
        ...(typeof params.args?.run === 'string' ? { run: params.args.run } : {}),
      },
    })
    world.listing.push(created)
    return { result: { outcome: 'ok', task: created, version: 'v2', files: [], items: [] } }
  })
  world.calls.set('r-1', CALLS)
  // The fake serves one log for all the phases of a run.
  world.outputs.set('r-1', log('implement'))
  world.owner.handle('run.optimize', (params) => ({
    optimize_id: 'opt-1',
    agent: 'claude',
    model: 'sonnet',
    budget_usd: params.no_spend_cap ? 0.25 : 0.5,
    budget_from_repo: params.no_spend_cap ? true : false,
    timeout_s: params.no_time_limit ? undefined : 300,
    web_search: params.web_search ?? true,
    facts: `1 call in ${params.run}'s ${params.phase ?? 'whole run'}, 80.0 s in all.`,
  }))
  world.owner.handle('run.optimize_cancel', () => ({}))
  return world
}
