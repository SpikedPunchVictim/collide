// Whether a task's author is trusted, and the words that say so (0.9, Untrusted input; note 109 of the board mock).
// The rule is core's `trust_of`: only OWNER, MEMBER and COLLABORATOR are trusted, and a task with no association, or
// an unknown one, is not. The words never name a person.
import type { Task } from './types.ts'

/** The author associations that make a task trusted: the same three as core's `trust_of` (0.9, Trust). */
const TRUSTED_ASSOCIATIONS = ['OWNER', 'MEMBER', 'COLLABORATOR']

/** Whether a task came from someone trusted. A task with no provenance, or no association, is not. */
export function trustedOf(task: Task): boolean {
  const association = task.provenance?.association
  return association !== undefined && association !== null && TRUSTED_ASSOCIATIONS.includes(association)
}

/** What a reader is told of the text of an untrusted task, after why it is untrusted (0.9). */
const FENCED = 'Its text reaches an agent only fenced as untrusted, and a run on it asks before every command.'

/** The repo an issue's key names: `github:acme/shop#7` is `acme/shop`. A key that names none gives null. */
function repoOf(key: string): string | null {
  return /^github:([^#/]+\/[^#/]+)#/.exec(key)?.[1] ?? null
}

/**
 * Why a task is untrusted, in the words of the card's title, the drawer's header and its line under the title; null
 * when it is trusted, or when its source reports no author at all, as the plan's files do. A draft item has no author
 * association, and an issue is untrusted unless its association is one of the three. The words never name a person.
 */
export function untrustWhy(task: Task): string | null {
  const draft = task.kind === 'draft'
  if (!draft && task.provenance == null) return null
  if (trustedOf(task)) return null
  const why = draft
    ? 'A draft item in a project has no author on record.'
    : `Opened by someone outside ${repoOf(task.key) ?? 'this repo'}.`
  return `${why} ${FENCED}`
}
