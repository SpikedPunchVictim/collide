// What changed between two copies of an issue, as the `diff` of a `task.changed`. Nothing here talks to GitHub.
import type { TaskInput } from '@collide/pack-sdk'

export type Diff = Record<string, { from: unknown; to: unknown } | { added: unknown[]; removed: unknown[] }>

const sameValue = (a: unknown, b: unknown): boolean => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)

const setOf = (items: string[] | undefined): string[] => items ?? []

/**
 * The fields that differ, by the names core's own diff uses: `status`, `title`, `kind`, `fields.<name>`, and the sets
 * `labels` and `owners` (the assignees) as `{added, removed}`. `body` is the pack's own name: it is no field of core's,
 * so a notice that names it makes core read the task again. `before` null is a new issue: every field is new.
 */
export function diffOf(before: TaskInput | null, after: TaskInput): Diff {
  const diff: Diff = {}
  const field = (name: string, from: unknown, to: unknown): void => {
    if (!sameValue(from, to)) diff[name] = { from: from ?? null, to: to ?? null }
  }
  field('status', before?.state.status, after.state.status)
  field('title', before?.title, after.title)
  field('body', before?.body, after.body)
  field('kind', before?.kind, after.kind)
  const own = (task: TaskInput | null): Record<string, unknown> => task?.fields ?? {}
  for (const name of [...new Set([...Object.keys(own(before)), ...Object.keys(own(after))])].sort()) {
    field(`fields.${name}`, own(before)[name], own(after)[name])
  }
  for (const [name, was, now] of [
    ['labels', setOf(before?.labels), setOf(after.labels)],
    ['owners', setOf(before?.owners), setOf(after.owners)],
  ] as const) {
    const added = now.filter((item) => !was.includes(item))
    const removed = was.filter((item) => !now.includes(item))
    if (added.length > 0 || removed.length > 0) diff[name] = { added, removed }
  }
  return diff
}
