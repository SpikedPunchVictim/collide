// The path back through the drawer (ts-0284-xk; note 99 of the board mock): the targets the drawer showed before the
// one it shows now, so that a task or an epic opened from the drawer can be left by a crumb or one step back. It is a
// model with no React in it, which the Field page holds in its state.

/** What the drawer shows: a task by its card id, or an epic by its collection id. */
export interface Target {
  readonly kind: 'task' | 'epic'
  readonly id: string
}

export interface Trail {
  /** The earlier targets, the oldest first. The target shown now is not in it. */
  readonly path: readonly Target[]
  /** The fold of the middle crumbs is opened. Any step folds it again. */
  readonly unfolded: boolean
}

export const NO_TRAIL: Trail = { path: [], unfolded: false }

/** The most earlier targets kept. The oldest are dropped past it. */
export const MAX_PATH = 20

/** Past this many earlier targets, the middle ones fold into one crumb. */
export const SHOWN = 3

/** A crumb to draw: one earlier target, or the fold of those from `from` up to, not including, `to`. */
export type Crumb =
  | { readonly type: 'crumb'; readonly index: number }
  | { readonly type: 'fold'; readonly from: number; readonly to: number }

/** Where a step goes: the target to show, and the path that is left. */
export interface Step {
  readonly target: Target
  readonly trail: Trail
}

export const sameTarget = (a: Target, b: Target) => a.kind === b.kind && a.id === b.id

/**
 * A target is opened from the drawer, which shows `here`. The one left joins the path. One already on the path is gone
 * back to instead, dropping it and those after it; the one shown changes nothing.
 */
export function open(trail: Trail, here: Target | null, next: Target): Trail {
  if (here === null) return NO_TRAIL
  if (sameTarget(here, next)) return trail
  const at = trail.path.findIndex((each) => sameTarget(each, next))
  if (at >= 0) return { path: trail.path.slice(0, at), unfolded: false }
  return { path: [...trail.path, here].slice(-MAX_PATH), unfolded: false }
}

/** A crumb is clicked: that target is shown, and it and those after it are dropped. */
export function crumb(trail: Trail, index: number): Step | null {
  const target = trail.path[index]
  if (target === undefined) return null
  return { target, trail: { path: trail.path.slice(0, index), unfolded: false } }
}

/**
 * One step back: the last earlier target still on the board, which `available` says. Those after it are dropped, and so
 * are the ones skipped. Null when there is none.
 */
export function back(trail: Trail, available: (target: Target) => boolean = () => true): Step | null {
  for (let index = trail.path.length - 1; index >= 0; index -= 1) {
    if (available(trail.path[index]!)) return crumb(trail, index)
  }
  return null
}

/** Anything but the drawer opened a target, or the drawer closed: no path. */
export function clear(_trail: Trail): Trail {
  return NO_TRAIL
}

/** The fold is clicked: the whole path shows, in place. */
export function unfold(trail: Trail): Trail {
  return trail.unfolded ? trail : { ...trail, unfolded: true }
}

/** The crumbs in order. Past three earlier targets and folded: the first, the fold, and the last two. */
export function crumbsOf(trail: Trail): readonly Crumb[] {
  const count = trail.path.length
  const each = Array.from({ length: count }, (_, index): Crumb => ({ type: 'crumb', index }))
  if (trail.unfolded || count <= SHOWN) return each
  return [each[0]!, { type: 'fold', from: 1, to: count - 2 }, ...each.slice(-2)]
}
