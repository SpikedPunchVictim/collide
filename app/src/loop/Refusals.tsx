// What a run was refused (Stage 9b): the guard's denials (`guard.decision`) and its proxy's (`egress.jsonl`), one row
// for each rule and what it refused, with how often and when last.
import { clockWords, countWords } from '../lib/format.ts'
import type { EgressRecord, RunRecord } from './types.ts'
import {
  DAEMON_SOURCE_WORDS,
  HOST_DENIED_RULE_WORDS,
  NO_RULE_WORDS,
  PERSON_SOURCE_WORDS,
  PROXY_SOURCE_WORDS,
  SANDBOX_SOURCE_WORDS,
} from './words.ts'

type Decision = RunRecord['decisions'][number]

interface Refused {
  readonly source: string
  readonly rule: string
  readonly what: string
  count: number
  lastMs: number
}

/** A person's Revoke is recorded as a denial of no call: it ends an allow and refuses nothing. */
const isRevoke = (d: Decision): boolean => d.layer === 'person' && d.scope === 'run' && d.tool_call_id === ''

/** The end-of-phase ref check records a change it found, of no call, as the harness's denial. Nothing was refused,
 *  and the run's ref findings report it. */
const isRefFinding = (d: Decision): boolean => d.layer === 'harness' && d.tool_call_id === ''

/** Who refused. The proxy's denials come from its own log; a layer not named here is shown as the sandbox's. */
const decisionSource = (d: Decision): string => {
  if (d.layer === 'person') return PERSON_SOURCE_WORDS
  return d.layer === 'harness' ? DAEMON_SOURCE_WORDS : SANDBOX_SOURCE_WORDS
}

/** The proxy names its rule inside the reason, as `(rule: run.hosts)`; without one, the reason says why. */
const egressRule = (reason: string): string => /\(rule: ([^)]+)\)/.exec(reason)?.[1] ?? reason

export function refusalRows(decisions: readonly Decision[], egress: readonly EgressRecord[]): Refused[] {
  const rows = new Map<string, Refused>()
  const add = (source: string, rule: string, what: string, atMs: number) => {
    const key = [source, rule, what].join('\n')
    const row = rows.get(key) ?? { source, rule, what, count: 0, lastMs: atMs }
    row.count += 1
    row.lastMs = Math.max(row.lastMs, atMs)
    rows.set(key, row)
  }
  for (const d of decisions) {
    if (d.verdict !== 'deny' || isRevoke(d) || isRefFinding(d)) continue
    const unnamed = d.layer === 'person' && d.host != null ? HOST_DENIED_RULE_WORDS : NO_RULE_WORDS
    add(decisionSource(d), d.rule ?? unnamed, d.host ?? d.program ?? '—', d.at_ms)
  }
  for (const each of egress) {
    if (!each.allowed) add(PROXY_SOURCE_WORDS, egressRule(each.reason), each.host, each.at_ms)
  }
  return [...rows.values()].sort((a, b) => b.lastMs - a.lastMs)
}

/** Nothing shows for a run that was refused nothing. */
export function Refusals({
  decisions,
  egress = [],
}: {
  readonly decisions: readonly Decision[]
  readonly egress?: readonly EgressRecord[]
}) {
  const rows = refusalRows(decisions, egress)
  if (rows.length === 0) return null
  return (
    <section aria-labelledby="refusals-heading" className="flex flex-col gap-2">
      <h2 id="refusals-heading" className="text-lg font-semibold">
        Refusals
      </h2>
      <div className="overflow-x-auto">
        <table className="w-full text-left text-sm">
          <thead>
            <tr className="text-muted-foreground">
              <th className="py-1 pr-3 font-medium">Rule</th>
              <th className="py-1 pr-3 font-medium">Refused</th>
              <th className="py-1 pr-3 font-medium">Source</th>
              <th className="py-1 pr-3 font-medium">Count</th>
              <th className="py-1 font-medium">Last</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={[row.source, row.rule, row.what].join('\n')}>
                <td className="py-1 pr-3">{row.rule}</td>
                <td className="py-1 pr-3">
                  <code className="font-mono">{row.what}</code>
                </td>
                <td className="py-1 pr-3">{row.source}</td>
                <td className="py-1 pr-3">{countWords(row.count)}</td>
                <td className="py-1">{clockWords(row.lastMs)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  )
}
