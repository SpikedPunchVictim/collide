// Export tests for runs as JSONL and CSV (ts-0446-jf): filtered sets, unit and measured/reported provenance,
// JSONL round-trip, CSV formula-cell neutralization, and seeded prompt/reply/tool text exclusion.
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { initialLoopState } from '../src/loop/state.ts'
import type { RunSummary } from '../src/loop/types.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import type * as G from '../src/owner/generated.ts'
import { OverviewPage } from '../src/overview/OverviewPage.tsx'
import {
  EXPORT_METRICS,
  buildExportRows,
  exportRuns,
  parseRunsJsonl,
  runsToCsv,
  runsToJsonl,
  safeCsvCell,
} from '../src/runs/export.ts'
import { runsShown } from '../src/runs/runFilter.ts'
import type { RunActions } from './support/run-pages.tsx'
import { TasksWorld } from './support/tasks-world.ts'

function sampleRun(over: Partial<RunSummary> = {}): RunSummary {
  return {
    id: 'run-1',
    board: 'b-1',
    tasks: [{ key: 'plan:ts-0446-jf', status: 'done' }],
    line: 'main',
    workflow: 'collide/review',
    state: { state: 'ended', outcome: 'done' },
    started_ms: 1_000,
    ended_ms: 121_000,
    phases: [
      {
        name: 'build',
        kind: 'agent',
        round: 1,
        instances: [],
        gate_results: {},
        started_ms: 1_000,
        ended_ms: 91_000,
      },
      {
        name: 'review',
        kind: 'agent',
        round: 1,
        instances: [],
        gate_results: {},
        started_ms: 91_000,
        ended_ms: 121_000,
      },
    ],
    warnings: [],
    ...over,
  }
}

function sampleRecord(run: string, over: Partial<G.RunRecordResultOutput> = {}): G.RunRecordResultOutput {
  return {
    run,
    state: { state: 'ended', outcome: 'done' },
    presence: 'present',
    wall_ms: 120_000,
    tool_calls: 4,
    decisions: [],
    held_hosts: [],
    ref_findings: [],
    allowed_hosts: [],
    allowed_hosts_problems: [],
    env_removed: [],
    env_blanked: [],
    sessions: [],
    egress_decisions: [],
    grant_checks: [],
    warnings: [],
    calls: [
      {
        phase: 'build',
        scope: 'turn',
        quality: 'exact',
        input: 2000,
        output: 100,
        cache_read: 6000,
        cache_write: 400,
        cost: { amount: 0.75, currency: 'USD' },
      },
      {
        phase: 'review',
        scope: 'turn',
        quality: 'exact',
        input: 1000,
        output: 50,
        cache_read: 1000,
        cache_write: 0,
        cost: { amount: 0.25, currency: 'USD' },
      },
    ],
    phases: [
      { phase: 'build', active_ms: 70_000, wait_ms: 20_000, cpu_ms: 2500, max_rss_bytes: 3_145_728, workspace_bytes: 1024 },
      { phase: 'review', active_ms: 25_000, wait_ms: 5_000, cpu_ms: 500, max_rss_bytes: 1_048_576, workspace_bytes: 2048 },
    ],
    ...over,
  }
}

const noopActions = {} as RunActions

describe('runs export', () => {
  test('round-trips JSONL with every shown figure, its unit, measured/reported source, and nulls preserved', async () => {
    const finished = sampleRun({ id: 'run-fin' })
    const running = sampleRun({
      id: 'run-live',
      state: { state: 'running' },
      ended_ms: undefined,
      phases: [{ name: 'build', kind: 'agent', round: 1, instances: [], gate_results: {}, started_ms: 2_000 }],
    })
    const owner = new FakeOwner()
    owner.handle('run.record', ({ run }) =>
      run === 'run-fin'
        ? sampleRecord(run)
        : sampleRecord(run, {
            state: { state: 'running' },
            wall_ms: undefined,
            calls: [{ phase: 'build', scope: 'step', quality: 'partial', input: 7 }],
            phases: [{ phase: 'build', active_ms: 5_000 }],
          }),
    )

    const filtered = runsShown([finished, running], 'all')
    const result = await exportRuns(owner, filtered, 'all', 'jsonl')
    expect(result.filename).toBe('collide-runs-all.jsonl')

    const readBack = parseRunsJsonl(result.content)
    expect(readBack).toEqual(result.rows)
    // run-fin (run + build + review) + run-live (run + build) = 5 rows.
    expect(readBack).toHaveLength(5)

    const finRun = readBack.find((row) => row.run === 'run-fin' && row.scope === 'run')!
    expect(Object.keys(finRun.metrics)).toEqual(EXPORT_METRICS.map((m) => m.key))
    expect(finRun.metrics.cost_usd).toEqual({ value: 1, unit: 'USD', source: 'reported', at_least: false })
    expect(finRun.metrics.input_tokens).toEqual({ value: 3000, unit: 'tokens', source: 'reported', at_least: false })
    expect(finRun.metrics.output_tokens).toEqual({ value: 150, unit: 'tokens', source: 'reported', at_least: false })
    expect(finRun.metrics.cache_read_tokens).toEqual({ value: 7000, unit: 'tokens', source: 'reported', at_least: false })
    expect(finRun.metrics.cache_write_tokens).toEqual({ value: 400, unit: 'tokens', source: 'reported', at_least: false })
    expect(finRun.metrics.cache_hit_rate.unit).toBe('ratio')
    expect(finRun.metrics.cache_hit_rate.source).toBe('reported')
    expect(finRun.metrics.cache_hit_rate.value).toBeCloseTo(7000 / 10_400)
    expect(finRun.metrics.wall_ms).toEqual({ value: 120_000, unit: 'ms', source: 'measured', at_least: false })
    expect(finRun.metrics.active_ms).toEqual({ value: 95_000, unit: 'ms', source: 'measured', at_least: false })
    expect(finRun.metrics.wait_ms).toEqual({ value: 25_000, unit: 'ms', source: 'measured', at_least: false })
    expect(finRun.metrics.cpu_ms).toEqual({ value: 3000, unit: 'ms', source: 'measured', at_least: false })
    expect(finRun.metrics.peak_memory_bytes).toEqual({ value: 3_145_728, unit: 'bytes', source: 'measured', at_least: false })
    expect(finRun.metrics.workspace_bytes).toEqual({ value: 2048, unit: 'bytes', source: 'measured', at_least: false })

    // Missing values stay null, never zero.
    const liveRun = readBack.find((row) => row.run === 'run-live' && row.scope === 'run')!
    expect(liveRun.metrics.cost_usd).toEqual({ value: null, unit: 'USD', source: 'reported', at_least: false })
    expect(liveRun.metrics.wall_ms).toEqual({ value: null, unit: 'ms', source: 'measured', at_least: false })
    expect(liveRun.metrics.cpu_ms).toEqual({ value: null, unit: 'ms', source: 'measured', at_least: false })
    expect(liveRun.metrics.peak_memory_bytes).toEqual({ value: null, unit: 'bytes', source: 'measured', at_least: false })
    expect(liveRun.metrics.workspace_bytes).toEqual({ value: null, unit: 'bytes', source: 'measured', at_least: false })
    expect(liveRun.metrics.input_tokens).toEqual({ value: null, unit: 'tokens', source: 'reported', at_least: false })

    // Filtering to finished excludes run-live.
    const onlyFinished = await exportRuns(owner, runsShown([finished, running], 'finished'), 'finished', 'jsonl')
    expect(new Set(parseRunsJsonl(onlyFinished.content).map((r) => r.run))).toEqual(new Set(['run-fin']))
    expect(onlyFinished.filename).toBe('collide-runs-finished.jsonl')

    // Empty JSONL round-trips cleanly.
    expect(parseRunsJsonl(runsToJsonl([]))).toEqual([])
  })

  test('neutralizes CSV cells that start with a formula character and emits unit and source per figure', () => {
    expect(safeCsvCell('=SUM(A1:A2)')).toBe("'=SUM(A1:A2)")
    expect(safeCsvCell('+cmd|calc')).toBe("'+cmd|calc")
    expect(safeCsvCell('-1+2')).toBe("'-1+2")
    expect(safeCsvCell('@HYPERLINK("x")')).toBe('"\'@HYPERLINK(""x"")"')
    expect(safeCsvCell('\t=1+1')).toBe("'\t=1+1")
    expect(safeCsvCell('\r=1+1')).toBe('"\'\r=1+1"')
    expect(safeCsvCell('  =1+1')).toBe("'  =1+1")
    expect(safeCsvCell('a,b')).toBe('"a,b"')
    expect(safeCsvCell(null)).toBe('')
    expect(safeCsvCell(0)).toBe('0')

    const rows = buildExportRows([
      {
        run: sampleRun({
          id: '=HYPERLINK("https://evil.example")',
          board: '+board',
          workflow: '-workflow',
          line: '@line',
          tasks: [{ key: '=task', status: 'done' }],
          state: { state: 'ended', outcome: '=ok' },
          phases: [
            {
              name: '+build',
              kind: 'agent',
              round: 1,
              instances: [],
              gate_results: {},
              started_ms: 1_000,
              ended_ms: 11_000,
            },
          ],
        }),
        record: sampleRecord('=HYPERLINK("https://evil.example")', {
          calls: [],
          phases: [{ phase: '+build', active_ms: 10_000, wait_ms: 0 }],
        }),
      },
    ])

    const csv = runsToCsv(rows)
    const lines = csv.trimEnd().split('\n')
    expect(lines[0]).toBe(
      'scope,run,board,tasks,workflow,line,state,outcome,phase,started_ms,ended_ms,metric,value,unit,source,at_least',
    )
    expect(lines.length).toBe(1 + rows.length * EXPORT_METRICS.length)

    // Every formula-prefixed string cell is neutralized with a leading apostrophe.
    expect(csv).toContain(`"'=HYPERLINK(""https://evil.example"")"`)
    expect(csv).toContain("'+board")
    expect(csv).toContain("'=task")
    expect(csv).toContain("'-workflow")
    expect(csv).toContain("'@line")
    expect(csv).toContain("'=ok")
    expect(csv).toContain("'+build")

    // Missing metric stays empty, never 0, and carries unit + source.
    expect(lines.some((line) => line.includes(',cost_usd,,USD,reported,false'))).toBe(true)
    expect(lines.some((line) => line.includes(',active_ms,10000,ms,measured,false'))).toBe(true)
    expect(lines.some((line) => line.includes(',cpu_ms,,ms,measured,false'))).toBe(true)
  })

  test('holds no prompt, reply, or tool text across seeded strings', async () => {
    const seeds = {
      prompt: 'SEED_PROMPT_ALPHA_9172',
      reply: 'SEED_REPLY_BETA_4821',
      failureEvidence: 'SEED_STDERR_GAMMA_6309',
      decisionRule: 'SEED_TOOL_RULE_DELTA_1943',
      decisionProgram: 'SEED_TOOL_CMD_EPSILON_5582',
      decisionHost: 'SEED_HOST_ZETA_7710',
      egressReason: 'SEED_EGRESS_ETA_3364',
      warningMessage: 'SEED_WARN_THETA_8825',
      taskFile: 'SEED_TASK_FILE_IOTA_4418',
      workspace: 'SEED_WORKSPACE_KAPPA_2057',
      sessionId: 'SEED_SESSION_LAMBDA_6693',
      extraCallText: 'SEED_TOOL_OUTPUT_MU_1138',
    }

    const run = sampleRun({
      task_file: seeds.taskFile,
      workspace: seeds.workspace,
      warnings: [{ kind: 'instruction_files_changed', phase: 'build', files: [seeds.warningMessage] }],
      phases: [
        {
          name: 'build',
          kind: 'agent',
          round: 1,
          instances: [{ id: 'i-1', session_id: seeds.sessionId, state: { state: 'ended' } }],
          gate_results: { test: 'ok' },
          started_ms: 1_000,
          ended_ms: 61_000,
        },
      ],
    })
    const record = sampleRecord(run.id, {
      report: seeds.reply,
      failure_evidence: seeds.failureEvidence,
      workspace: seeds.workspace,
      decisions: [
        {
          phase: 'build',
          tool_call_id: 'call-1',
          layer: 'hook',
          verdict: 'deny',
          rule: seeds.decisionRule,
          scope: 'run',
          actor: 'agent',
          program: seeds.decisionProgram,
          host: seeds.decisionHost,
          at_ms: 5_000,
        },
      ],
      egress_decisions: [
        { host: seeds.decisionHost, allowed: false, reason: seeds.egressReason, at_ms: 6_000 },
      ],
      warnings: [{ kind: 'instruction_files_changed', phase: 'build', files: [seeds.warningMessage] }],
      calls: [
        {
          phase: 'build',
          scope: 'turn',
          quality: 'exact',
          input: 100,
          output: 20,
          cache_read: 50,
          cost: { amount: 0.1, currency: 'USD' },
          // Simulate an extra text field leaking from a loose source.
          ...({ text: seeds.extraCallText } as object),
        },
      ],
    })
    // Simulate a prompt field attached to the run object at runtime.
    const runWithPrompt = { ...run, prompt: seeds.prompt } as RunSummary

    const owner = new FakeOwner()
    owner.handle('run.record', () => record)

    const jsonl = await exportRuns(owner, [runWithPrompt], 'all', 'jsonl')
    const csv = await exportRuns(owner, [runWithPrompt], 'all', 'csv')

    for (const [label, seed] of Object.entries(seeds)) {
      expect(jsonl.content, `JSONL leaked ${label}`).not.toContain(seed)
      expect(csv.content, `CSV leaked ${label}`).not.toContain(seed)
    }
  })

  test('OverviewPage renders Export JSONL and Export CSV controls', () => {
    const owner = new TasksWorld().owner
    const withRun = renderToString(
      <OverviewPage
        owner={owner}
        state={{ ...initialLoopState(), loading: false, runs: [sampleRun()] }}
        actions={noopActions}
        nowMs={121_000}
        filter="finished"
        onFilter={() => {}}
        onShowTasks={() => {}}
        drawer={null}
      />,
    )
    expect(withRun).toContain('Export JSONL')
    expect(withRun).toContain('Export CSV')
    expect(withRun).not.toMatch(/<button[^>]*disabled=""[^>]*>Export JSONL/)

    const empty = renderToString(
      <OverviewPage
        owner={owner}
        state={{ ...initialLoopState(), loading: false, runs: [sampleRun()] }}
        actions={noopActions}
        nowMs={121_000}
        filter="running"
        onFilter={() => {}}
        onShowTasks={() => {}}
        drawer={null}
      />,
    )
    expect(empty).toMatch(/<button[^>]*disabled=""[^>]*>Export JSONL/)
    expect(empty).toMatch(/<button[^>]*disabled=""[^>]*>Export CSV/)
  })
})
