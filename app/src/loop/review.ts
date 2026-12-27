// Review summary helpers (ts-0570-rs, ts-0561-lk): parses optional "Look here first" places from the agent's report
// (filtered to files the run actually changed) and orders any checks Collide ran itself so failed or unrun checks come
// first.

export interface LookHerePlace {
  readonly path: string
  readonly line: number | null
  readonly reason: string
}

export interface ReviewCheck {
  readonly name: string
  readonly status: 'passed' | 'failed' | 'not_run'
  readonly detail?: string
}

const HEADING = /^#{1,6}\s+look here first\s*$/i
const BULLET = /^[-*]\s+`?([^`:\s—–-]+(?:\.[^`:\s—–-]+)*)(?::(\d+))?`?\s*(?:[—–:-]\s*(.*))?$/

/**
 * Extracts "Look here first" entries from an agent's report, keeping only entries whose path is in `changedPaths`.
 * Returns an empty list when the report has no such section or no valid changed file matches.
 */
export function parseLookHereFirst(
  report: string | null | undefined,
  changedPaths: ReadonlySet<string>,
): LookHerePlace[] {
  if (!report) return []
  const lines = report.split(/\r?\n/)
  const start = lines.findIndex((line) => HEADING.test(line.trim()))
  if (start < 0) return []
  const out: LookHerePlace[] = []
  for (let i = start + 1; i < lines.length; i++) {
    const trimmed = lines[i]!.trim()
    if (/^#{1,6}\s/.test(trimmed)) break
    if (trimmed === '') continue
    const match = BULLET.exec(trimmed)
    if (match === null) continue
    const path = match[1]!.trim()
    if (!changedPaths.has(path)) continue
    const lineNum = match[2] === undefined ? null : Number(match[2])
    const reason = (match[3] ?? '').trim()
    out.push({
      path,
      line: lineNum !== null && Number.isFinite(lineNum) && lineNum > 0 ? lineNum : null,
      reason,
    })
  }
  return out
}

const RANK: Record<ReviewCheck['status'], number> = {
  failed: 0,
  not_run: 1,
  passed: 2,
}

/** Orders checks so failed and unrun checks appear before passed ones. */
export function sortReviewChecks(checks: readonly ReviewCheck[]): ReviewCheck[] {
  return [...checks].sort((a, b) => RANK[a.status] - RANK[b.status])
}

/** Whether any check failed or did not run (turns Accept into "Accept it anyway"). */
export function hasProblemCheck(checks: readonly ReviewCheck[]): boolean {
  return checks.some((check) => check.status === 'failed' || check.status === 'not_run')
}
