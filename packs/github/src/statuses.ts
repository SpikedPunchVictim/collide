// The statuses the source declares: the three of a GitHub issue, and the Status options of the named projects. Nothing
// here talks to GitHub. What GitHub calls an item with no Status value is inferred, to be checked in the owner's live
// run (`ts-0302-kg`).
import type { BoardInfoOutput, InitializeResultInput } from '@collide/pack-sdk'
import { STATUSES } from './issues.ts'
import type { ProjectFound } from './projects.ts'

export type StatusDecl = InitializeResultInput['statuses'][number]
export type Transition = { from: string; to: string }
export type Mapping = NonNullable<BoardInfoOutput['status_mapping']>

/** The status of a project item that has no Status value: in `backlog`, and not `unmapped`. */
export const NO_STATUS = 'No status'

const isStageFive = (name: string): boolean => STATUSES.some((status) => status.name === name)

/** The categories of the mapping by status name, as the board wrote them; a name listed twice keeps its first. */
function mappedCategories(mapping: Mapping | null | undefined): Map<string, StatusDecl['category']> {
  const byName = new Map<string, StatusDecl['category']>()
  for (const [category, names] of Object.entries(mapping?.categories ?? {})) {
    for (const name of names ?? []) {
      if (!byName.has(name)) byName.set(name, category as StatusDecl['category'])
    }
  }
  return byName
}

/** The options of one project that are named like a Stage 5 status: they could not be told apart from it. */
export const collidingOptions = (project: ProjectFound): string[] =>
  project.field.options.map((option) => option.name).filter(isStageFive)

/** The category the mapping gives a status name, else `backlog`: what `declare` does, for a task's own status. */
export const categoryOf = (mapping: Mapping | null | undefined, name: string): StatusDecl['category'] =>
  mappedCategories(mapping).get(name) ?? 'backlog'

/** A status in the category the mapping gives it, else in `backlog` and `unmapped`. Names are compared exactly. */
const declare = (name: string, mapped: Map<string, StatusDecl['category']>): StatusDecl => {
  const category = mapped.get(name)
  return category === undefined ? { name, category: 'backlog', unmapped: true } : { name, category }
}

/**
 * The statuses of a Projects item, after the Stage 5 three: each option of each project once, in the order of the
 * first project that has it, then `No status`. `found` null is a source whose options are unknown (it is stale): then
 * every name the mapping lists is declared, in the mapping's order, so a cached task keeps its category.
 */
export function projectStatuses(mapping: Mapping | null | undefined, found: ProjectFound[] | null): StatusDecl[] {
  const mapped = mappedCategories(mapping)
  const names: string[] =
    found === null
      ? [...mapped.keys()]
      : found.flatMap((project) => project.field.options.map((option) => option.name))
  const declared: StatusDecl[] = []
  for (const name of new Set(names)) {
    if (name === NO_STATUS || isStageFive(name)) continue
    declared.push(declare(name, mapped))
  }
  const noStatus = mapped.get(NO_STATUS)
  declared.push({ name: NO_STATUS, category: noStatus ?? 'backlog' })
  return declared
}

/** A transition from each status to each other: GitHub lets an item go from any state to any other. */
export const anyToAny = (names: string[]): Transition[] =>
  names.flatMap((from) => names.filter((to) => to !== from).map((to) => ({ from, to })))

/** The names of the statuses a declaration holds. */
export const namesOf = (statuses: StatusDecl[]): Set<string> => new Set(statuses.map((status) => status.name))
