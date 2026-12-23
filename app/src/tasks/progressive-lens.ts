// Progressive streaming lens state for Ask-box lens responses (ts-0325-ux): lets lens groups render incrementally
// as tool/stream updates arrive rather than blocking until the entire lens finishes.
import type { ActionSource, Lens, LensGroup } from '../ui/index.ts'

export interface StreamingLens {
  readonly lens: Lens
  readonly streaming: boolean
}

export function startStreamingLens(
  title: string,
  source: ActionSource = { kind: 'agent', agent: 'claude', model: 'fast' },
  at = 'just now',
): StreamingLens {
  return {
    lens: {
      title,
      groups: [],
      rest: 'dim',
      source,
      at,
    },
    streaming: true,
  }
}

/** Appends or replaces a group (by name) as it streams in from the ask agent. */
export function appendStreamingGroup(current: StreamingLens, group: LensGroup): StreamingLens {
  const existingIdx = current.lens.groups.findIndex((g) => g.name === group.name)
  const groups =
    existingIdx === -1
      ? [...current.lens.groups, group]
      : current.lens.groups.map((g, idx) => (idx === existingIdx ? group : g))
  return {
    ...current,
    lens: {
      ...current.lens,
      groups,
    },
  }
}

/** Marks the lens stream complete once the final response lands. */
export function finishStreamingLens(current: StreamingLens): StreamingLens {
  return {
    ...current,
    streaming: false,
  }
}
