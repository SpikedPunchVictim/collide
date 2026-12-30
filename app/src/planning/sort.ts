// Sort for features (0.11; revision 14): turns a `show_groups` lens over `features` into move, rename and merge
// chips, captures the reverse writes for Undo (restoring exact file order and removing a newly created empty heading
// for a move chip), and builds the `renameSection` calls for merging near-duplicate sections. Pure functions over
// data, so every rule is tested with no model and no browser.
import { boardOf, distinct } from '../epics/model.ts'
import { sourceOf, tailOf } from '../tasks/model.ts'
import type { TasksData } from '../tasks/types.ts'
import type { Lens } from '../ui/state.ts'
import { type FeatureRow, type Sections, UNSORTED } from './model.ts'

/** What the Sort button asks the ask agent to send (0.11, revision 14). */
export const SORT_REQUEST =
  'Sort the features into sections. Call query with subject "features" first, then answer with show_groups on ' +
  'surface "features" with one group per section you suggest and a reason for each. Reuse existing section names ' +
  'first (at most 40 characters, no #; avoid near-duplicates; use Unsorted when none fits).'

const sectionKey = (name: string) => name.trim().toLowerCase()
const isUnsortedName = (name: string) => {
  const key = sectionKey(name)
  return key === '' || key === 'unsorted'
}
const wantedSectionKey = (name: string) => (isUnsortedName(name) ? 'unsorted' : sectionKey(name))

interface HeadingLine {
  readonly name: string
  readonly key: string
}

function sectionHeadingsOf(body: string): HeadingLine[] {
  const lines = body.split('\n').map((line) => (line.endsWith('\r') ? line.slice(0, -1) : line))
  const found: HeadingLine[] = []
  let inPart = false
  let fence: { readonly char: string; readonly length: number } | null = null
  for (const line of lines) {
    if (inPart && line.startsWith('## ')) break
    if (fence !== null) {
      const trimmed = line.trim()
      if (trimmed.length >= fence.length && [...trimmed].every((ch) => ch === fence!.char)) fence = null
      continue
    }
    const opened = /^(`{3,}|~{3,})/.exec(line.trimStart())
    if (opened !== null) {
      fence = { char: opened[1]![0]!, length: opened[1]!.length }
      continue
    }
    if (!inPart) {
      if (/^## Features[ \t]*$/.test(line)) inPart = true
      continue
    }
    const heading = /^###[ \t]+(.+?)[ \t]*$/.exec(line)
    if (heading !== null) {
      const name = heading[1]!.trim()
      found.push({ name, key: sectionKey(name) })
    }
  }
  return found
}

/**
 * Whether a proposal body's `## Features` part already contains a `### <section>` heading (matching case-insensitively
 * after trimming; empty section maps to `Unsorted`).
 */
export function hasSectionHeading(body: string, section: string): boolean {
  const target = wantedSectionKey(section)
  return sectionHeadingsOf(body).some((heading) => heading.key === target)
}

/**
 * The name of the first `### <section>` heading after the first heading matching `section` (with a different section
 * key), or undefined if `section` is missing or last.
 */
export function nextSectionHeadingAfter(body: string, section: string): string | undefined {
  const target = wantedSectionKey(section)
  const headings = sectionHeadingsOf(body)
  const at = headings.findIndex((heading) => heading.key === target)
  if (at < 0) return undefined
  return headings.slice(at + 1).find((heading) => heading.key !== target)?.name
}

export interface MoveChip {
  readonly id: string
  readonly kind: 'move'
  readonly op: 'moveFeature'
  readonly featureId: string
  readonly proposalKey: string
  readonly shortFeatureId: string
  readonly title: string
  readonly from: string
  readonly fromSection: string
  readonly to: string
  readonly section: string
  readonly reason: string
}

export interface SectionChip {
  readonly id: string
  readonly kind: 'rename' | 'merge'
  readonly op: 'renameSection'
  readonly from: string
  readonly to: string
  readonly source: string
  readonly featureIds: readonly string[]
  readonly reason: string
}

export type SortChip = MoveChip | SectionChip

export type UndoWrite =
  | {
      readonly op: 'moveFeature'
      readonly id: string
      readonly args: {
        readonly feature: string
        readonly section: string
        readonly before?: string
        readonly beforeSection?: string
        readonly pruneEmpty?: boolean
      }
    }
  | {
      readonly op: 'renameSection'
      readonly source: string
      readonly args: {
        readonly from: string
        readonly to: string
        readonly ids?: readonly string[]
      }
    }

/**
 * Computes the chips needed to turn the current sections of `features` into the groups of a `show_groups` lens.
 * - If two or more whole non-empty sections land in one group, or one whole section lands in a group whose target
 *   section already holds features, emit `merge` chips (`renameSection`).
 * - If one whole non-empty section lands in a group whose target name is new (and not Unsorted), emit a `rename`
 *   chip (`renameSection`).
 * - Any remaining feature whose current section differs from the group's section emits a `move` chip (`moveFeature`).
 */
export function sortChipsOf(lens: Lens, features: readonly FeatureRow[]): SortChip[] {
  const byId = new Map(features.map((row) => [row.id, row]))
  const bySection = new Map<string, FeatureRow[]>()
  for (const row of features) {
    const key = row.unsorted ? '' : sectionKey(row.section)
    bySection.set(key, [...(bySection.get(key) ?? []), row])
  }

  const chips: SortChip[] = []
  for (const group of lens.groups) {
    const rawTarget = group.name.trim()
    const targetUnsorted = isUnsortedName(rawTarget)
    const targetKey = targetUnsorted ? '' : sectionKey(rawTarget)
    const targetArg = targetUnsorted ? '' : rawTarget
    const targetDisplay = targetUnsorted ? UNSORTED : rawTarget
    const members = group.ids.flatMap((id) => {
      const row = byId.get(id)
      return row === undefined ? [] : [row]
    })
    const memberIds = new Set(members.map((row) => row.id))
    const sourceKeys = [...new Set(members.map((row) => (row.unsorted ? '' : sectionKey(row.section))))]
    const wholeSources = sourceKeys.filter((srcKey) => {
      if (srcKey === '' || srcKey === targetKey) return false
      const allInSection = bySection.get(srcKey) ?? []
      return allInSection.length > 0 && allInSection.every((row) => memberIds.has(row.id))
    })

    const targetExists = targetKey !== '' && (bySection.get(targetKey)?.length ?? 0) > 0
    const handled = new Set<string>()

    if (!targetUnsorted && wholeSources.length > 0) {
      const kind: 'rename' | 'merge' = wholeSources.length >= 2 || targetExists ? 'merge' : 'rename'
      for (const srcKey of wholeSources) {
        const rowsInSource = bySection.get(srcKey) ?? []
        const first = rowsInSource[0]
        if (first === undefined) continue
        chips.push({
          id: `${kind}:${first.section}->${targetDisplay}`,
          kind,
          op: 'renameSection',
          from: first.section,
          to: targetDisplay,
          source: sourceOf(first.proposalKey),
          featureIds: rowsInSource.map((row) => row.id),
          reason: group.reason,
        })
        for (const row of rowsInSource) handled.add(row.id)
      }
    }

    for (const member of members) {
      if (handled.has(member.id)) continue
      const fromKey = member.unsorted ? '' : sectionKey(member.section)
      if (fromKey === targetKey) continue
      const fromSection = member.unsorted ? '' : member.section
      chips.push({
        id: `move:${member.id}->${targetKey}`,
        kind: 'move',
        op: 'moveFeature',
        featureId: member.id,
        proposalKey: member.proposalKey,
        shortFeatureId: member.featureId,
        title: member.title,
        from: member.section,
        fromSection,
        to: targetDisplay,
        section: targetArg,
        reason: group.reason,
      })
    }
  }
  return chips
}

/**
 * The reverse `moveFeature` write that restores a proposal's file byte for byte after applying `chip`: captures the
 * next feature in the same section (for exact position) and whether the target section heading did not yet exist in
 * the proposal body (so Undo removes only a heading `moveFeature` created, never a pre-existing empty heading).
 */
export function undoWritesForMove(chip: MoveChip, data: TasksData, body?: string | null): UndoWrite[] {
  const proposal = distinct(boardOf(data)).find((task) => task.key === chip.proposalKey)
  const list = proposal?.features ?? []
  const index = list.findIndex((each) => each.id === chip.shortFeatureId)
  const fromKey = sectionKey(chip.fromSection)
  const nextInSection =
    index < 0 ? undefined : list.slice(index + 1).find((each) => sectionKey(each.section) === fromKey)
  const targetExisted =
    typeof body === 'string'
      ? hasSectionHeading(body, chip.section)
      : list.some((each) => sectionKey(each.section) === sectionKey(chip.section))
  return [
    {
      op: 'moveFeature',
      id: chip.proposalKey,
      args: {
        feature: chip.shortFeatureId,
        section: chip.fromSection,
        ...(nextInSection === undefined ? {} : { before: nextInSection.id }),
        ...(targetExisted ? {} : { pruneEmpty: true }),
      },
    },
  ]
}

/**
 * The reverse writes for a `rename` or `merge` chip. For a `merge` chip, proposals that only held `### <from>` (and
 * were renamed in place to `### <to>`) are reversed via a scoped `renameSection` (`to` -> `from`, `ids`) so their
 * heading returns to its original position with no dangling empty `### <to>` and without touching other proposals.
 * Proposals that held both `### <from>` and `### <to>` restore their features via `moveFeature` (using `before` and
 * `beforeSection`, without `pruneEmpty`).
 */
export function undoWritesForSectionChip(
  chip: SectionChip,
  data: TasksData,
  bodies?: ReadonlyMap<string, string | null>,
): UndoWrite[] {
  if (chip.kind === 'rename') {
    return [{ op: 'renameSection', source: chip.source, args: { from: chip.to, to: chip.from } }]
  }
  const board = distinct(boardOf(data))
  const byProposal = new Map<string, Set<string>>()
  for (const id of chip.featureIds) {
    const hash = id.lastIndexOf('#')
    if (hash < 0) continue
    const proposalKey = id.slice(0, hash)
    const feature = id.slice(hash + 1)
    const set = byProposal.get(proposalKey) ?? new Set<string>()
    set.add(feature)
    byProposal.set(proposalKey, set)
  }

  const fromKey = sectionKey(chip.from)
  const toKey = sectionKey(chip.to)
  const onlyFromIds: string[] = []
  const moveWrites: UndoWrite[] = []

  for (const [proposalKey, featureSet] of byProposal) {
    const proposal = board.find((each) => each.key === proposalKey)
    const list = proposal?.features ?? []
    const body = bodies?.get(proposalKey)
    const hadTo =
      typeof body === 'string'
        ? hasSectionHeading(body, chip.to)
        : list.some((each) => sectionKey(each.section) === toKey)
    if (!hadTo) {
      onlyFromIds.push(tailOf(proposalKey))
      continue
    }
    const beforeSection = typeof body === 'string' ? nextSectionHeadingAfter(body, chip.from) : undefined
    const inProposal = list.filter((each) => featureSet.has(each.id))
    for (const moved of [...inProposal].reverse()) {
      const index = list.findIndex((each) => each.id === moved.id)
      const nextInSection =
        index < 0 ? undefined : list.slice(index + 1).find((each) => sectionKey(each.section) === fromKey)
      moveWrites.push({
        op: 'moveFeature',
        id: proposalKey,
        args: {
          feature: moved.id,
          section: chip.from,
          ...(nextInSection === undefined
            ? beforeSection === undefined
              ? {}
              : { beforeSection }
            : { before: nextInSection.id }),
        },
      })
    }
  }

  const writes: UndoWrite[] = []
  if (onlyFromIds.length > 0) {
    writes.push({
      op: 'renameSection',
      source: chip.source,
      args: { from: chip.to, to: chip.from, ids: onlyFromIds },
    })
  }
  writes.push(...moveWrites)
  return writes
}

/** The near-duplicate section groups that can be merged (two or more names). */
export function nearDuplicateGroupsOf(sections: Sections | null): readonly (readonly string[])[] {
  return (sections?.nearDuplicates ?? []).map((group) => group.names).filter((names) => names.length >= 2)
}

/** The `renameSection` calls that merge every other name in `names` into `keep`. */
export function mergeWritesOf(
  names: readonly string[],
  keep: string,
  source: string,
): { readonly op: 'renameSection'; readonly source: string; readonly args: { readonly from: string; readonly to: string } }[] {
  return names
    .filter((name) => name !== keep)
    .map((from) => ({ op: 'renameSection', source, args: { from, to: keep } }))
}
