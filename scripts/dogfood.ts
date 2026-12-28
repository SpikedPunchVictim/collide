// `node scripts/dogfood.ts [--root <dir>] [--since <yyyy-mm-dd>]` (ts-0320-zv): the runs of the daemon's store as a
// markdown table, one row for each run, for the dogfood ledger. It opens the store read-only and starts no daemon.
// The root is the daemon's folder; the default is the person's own.
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { parseArgs } from 'node:util'

const { values } = parseArgs({ options: { root: { type: 'string' }, since: { type: 'string' } } })
// As `DaemonPaths::for_home` (host/src/daemon.rs) names it.
const DATA: Partial<Record<NodeJS.Platform, string[]>> = {
  win32: ['AppData', 'Local', 'Collide'],
  linux: ['.local', 'share', 'collide'],
}
const root = values.root ?? join(homedir(), ...(DATA[process.platform] ?? ['Library', 'Application Support', 'Collide']))
const file = join(root, 'store', 'store.db')
const since = values.since === undefined ? 0 : new Date(`${values.since}T00:00:00`).getTime()

if (!existsSync(file) || Number.isNaN(since)) {
  console.error(Number.isNaN(since) ? `dogfood: not a date: ${values.since}` : `dogfood: no store at ${file}`)
  process.exit(1)
}

// Cost and tokens are the rows that are a model call of their own, as `usage_totals` (host/src/metrics.rs) sums them:
// a `step` or a `running_total` counts the same tokens again. Work is each phase's time without the part of its waits
// that falls inside it (`recorded_phases`, host/src/run_record.rs). Waits are whole, including those before a phase.
const CALLS = "u.run = r.run AND u.scope IN ('turn', 'compaction', 'other_calls')"
// The time of each phase span that its own waits cover: each wait is clipped to the span, and overlaps count once.
const COVERED = `
  SELECT sum(max(0, b - max(a, coalesce(prev, a)))) FROM (
    SELECT a, b, max(b) OVER (PARTITION BY id ORDER BY a ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS prev
    FROM (
      SELECT p.id, max(w.started_ns, p.started_ns) AS a, min(w.ended_ns, p.ended_ns) AS b
      FROM spans p JOIN spans w ON w.run = p.run AND w.phase = p.phase AND w.kind = 'wait'
      WHERE p.run = r.run AND p.kind = 'phase'
    ) WHERE a < b
  )`
const RUNS = `
  SELECT r.run, r.workflow, r.started_ms, r.ended_ms, r.state,
    (SELECT group_concat(task, ' ') FROM run_tasks t WHERE t.run = r.run) AS tasks,
    (SELECT count(*) FROM spans s WHERE s.run = r.run AND s.kind = 'phase') AS phases,
    (SELECT sum(ended_ns - started_ns) FROM spans s WHERE s.run = r.run AND s.kind = 'phase') / 1e6 AS phase_ms,
    (SELECT sum(ended_ns - started_ns) FROM spans s
      WHERE s.run = r.run AND s.kind = 'wait' AND s.phase IS NOT NULL) / 1e6 AS wait_ms,
    (${COVERED}) / 1e6 AS covered_ms,
    (SELECT min(started_wall_ms) FROM spans s WHERE s.run = r.run AND s.kind = 'phase') - r.started_ms AS setup_ms,
    (SELECT sum(cost_amount) FROM usage_rows u WHERE ${CALLS} AND cost_currency = 'USD') AS cost,
    (SELECT sum(input) FROM usage_rows u WHERE ${CALLS}) AS input,
    (SELECT sum(output) FROM usage_rows u WHERE ${CALLS}) AS output,
    (SELECT sum(cache_read) FROM usage_rows u WHERE ${CALLS}) AS cache_read,
    (SELECT sum(cache_write) FROM usage_rows u WHERE ${CALLS}) AS cache_write,
    (SELECT count(*) FROM cold_returns c WHERE c.run = r.run) AS cold
  FROM runs r WHERE r.started_ms >= ? ORDER BY r.opened_seq`

type Row = Record<string, string | number | null>
const known = (value: Row[string] | undefined): value is number => typeof value === 'number'
const time = (ms: Row[string] | undefined) => (known(ms) ? `${(ms / 60_000).toFixed(1)} m` : '–')
const count = (n: Row[string] | undefined) => (known(n) ? n.toLocaleString('en-US') : '–')

const HEAD = [
  'Run', 'Task', 'Workflow', 'Ended as', 'Wall', 'Setup', 'Phases', 'Work', 'Waits',
  'Cost', 'Input', 'Output', 'Cache read', 'Cache write', 'Cold returns', 'Accepted?', 'What was awkward',
]
const line = (cells: readonly string[]) => `| ${cells.join(' | ')} |`

const db = new DatabaseSync(file, { readOnly: true })
const rows = db.prepare(RUNS).all(since) as Row[]
db.close()
console.log(line(HEAD))
console.log(line(HEAD.map(() => '---')))
for (const row of rows) {
  const state = JSON.parse(String(row.state)) as { state: string; outcome?: string }
  const wall = known(row.ended_ms) && known(row.started_ms) ? row.ended_ms - row.started_ms : null
  const work = known(row.phase_ms) ? row.phase_ms - (known(row.covered_ms) ? row.covered_ms : 0) : null
  console.log(
    line([
      String(row.run), String(row.tasks ?? '–'), String(row.workflow || '–'),
      state.outcome === undefined ? state.state : `${state.state}: ${state.outcome}`,
      time(wall), time(row.setup_ms), count(row.phases), time(work), time(row.wait_ms ?? 0),
      known(row.cost) ? `$${row.cost.toFixed(4)}` : '–',
      count(row.input), count(row.output), count(row.cache_read), count(row.cache_write), count(row.cold), '', '',
    ]),
  )
}
