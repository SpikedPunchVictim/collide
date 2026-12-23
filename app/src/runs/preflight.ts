// Launch preview task quality preflight (ts-0327-bd): catches missing `## Success criteria`, open `blocked-by`
// links, broken links, and detached base branches before spinning up a worktree or spending tokens.

export type PreflightCode =
  | 'missing_criteria'
  | 'open_blockers'
  | 'broken_links'
  | 'detached_branch'

export type PreflightSeverity = 'advisory' | 'blocking'

export interface PreflightWarning {
  readonly code: PreflightCode
  readonly severity: PreflightSeverity
  readonly title: string
  readonly detail: string
}

export interface PreflightLink {
  readonly type: string
  /** `out` when the task itself declares the link, `in` when the other task does. */
  readonly dir: 'out' | 'in'
  readonly to: string
  /** Target category if resolved on the board, or null when target does not exist. */
  readonly targetCategory?: string | null
}

export interface PreflightInput {
  readonly workflow: string
  readonly title: string
  readonly body: string | null | undefined
  readonly links: readonly PreflightLink[]
  readonly branch?: string | null
}

const CRITERIA_HEADING = /^##\s+success\s+criteria\b/im
const NEXT_H2 = /^##\s+/m
const BULLET_LINE = /^\s*[-*+]\s+\S/m

/** True when `body` contains a `## Success criteria` section with at least one non-empty bullet item. */
export function hasSuccessCriteria(body: string | null | undefined): boolean {
  if (body == null || body.trim() === '') return false
  const match = CRITERIA_HEADING.exec(body)
  if (match === null) return false
  const after = body.slice(match.index + match[0].length)
  const nextHeading = NEXT_H2.exec(after)
  const section = nextHeading === null ? after : after.slice(0, nextHeading.index)
  return BULLET_LINE.test(section)
}

/** Runs deterministic task quality checks before launch (ts-0327-bd). */
export function runTaskPreflight(input: PreflightInput): readonly PreflightWarning[] {
  const warnings: PreflightWarning[] = []
  const needsAcceptance = input.workflow !== 'collide/quick'

  if (needsAcceptance && !hasSuccessCriteria(input.body)) {
    warnings.push({
      code: 'missing_criteria',
      severity: 'advisory',
      title: 'Missing ## Success criteria',
      detail:
        'Workflows with an acceptance check always pause for human input when a task has no concrete `## Success criteria` bullets.',
    })
  }

  const openBlockers = input.links
    .filter(
      (link) =>
        link.type === 'blocked-by' &&
        link.dir === 'out' &&
        link.targetCategory != null &&
        link.targetCategory !== 'done' &&
        link.targetCategory !== 'dropped',
    )
    .map((link) => link.to)
  if (openBlockers.length > 0) {
    warnings.push({
      code: 'open_blockers',
      severity: 'advisory',
      title: `Open blocker${openBlockers.length === 1 ? '' : 's'}`,
      detail: `Still waiting on: ${openBlockers.join(', ')}.`,
    })
  }

  const broken = input.links.filter((link) => link.targetCategory === null).map((link) => link.to)
  if (broken.length > 0) {
    warnings.push({
      code: 'broken_links',
      severity: 'advisory',
      title: `Broken link${broken.length === 1 ? '' : 's'}`,
      detail: `Referenced item${broken.length === 1 ? '' : 's'} not found on this board: ${broken.join(', ')}.`,
    })
  }

  if (input.branch === 'HEAD') {
    warnings.push({
      code: 'detached_branch',
      severity: 'blocking',
      title: 'Detached HEAD',
      detail: 'Check out a branch before launching so accepted changes have a branch to merge into.',
    })
  }

  return warnings
}

/** Proposes an editable starter `## Success criteria` block from the task title and goal. */
export function draftSuccessCriteria(title: string, body: string | null | undefined): string {
  const cleanTitle = title.trim() || 'the requested change'
  const goalMatch = body == null ? null : /^##\s+goal\s*\n+([\s\S]*?)(?:\n##\s+|$)/im.exec(body)
  const firstSentence =
    goalMatch?.[1]
      ?.trim()
      .split(/(?<=[.!?])\s+/)[0]
      ?.replace(/\s+/g, ' ') ?? null

  const lines = ['## Success criteria', `- Implements ${cleanTitle} as specified.`]
  if (firstSentence !== null && firstSentence.length > 10) {
    lines.push(`- Satisfies the stated goal: ${firstSentence}`)
  }
  lines.push('- Automated tests and checks pass with no regressions.')
  return lines.join('\n')
}
