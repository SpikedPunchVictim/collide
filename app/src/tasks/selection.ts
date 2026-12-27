// Multi-task selection and group-build preview helpers (ts-0558-ms).

export interface SelectableTask {
  readonly key: string
  readonly title: string
  readonly category: 'backlog' | 'ready' | 'active' | 'review' | 'done' | 'dropped'
  readonly blockedBy: readonly string[]
}

export interface GroupPreview {
  /** Ready tasks in topological run order. */
  readonly ordered: readonly SelectableTask[]
  /** Tasks left out because they are not ready (e.g. done or active). */
  readonly leftOut: readonly SelectableTask[]
  /** Ready blockers that selected tasks wait on but that are not themselves selected. */
  readonly missingBlockers: readonly string[]
}

/** Command/Control-click toggle for a single task key. */
export function toggleSelection(selected: ReadonlySet<string>, key: string): Set<string> {
  const next = new Set(selected)
  if (!next.delete(key)) next.add(key)
  return next
}

/** Shift-click range selection across `orderedKeys` from `anchor` to `target`. */
export function rangeSelection(
  orderedKeys: readonly string[],
  selected: ReadonlySet<string>,
  anchor: string | null,
  target: string,
): Set<string> {
  const next = new Set(selected)
  const end = orderedKeys.indexOf(target)
  const start = anchor === null ? end : orderedKeys.indexOf(anchor)
  if (end < 0 || start < 0) {
    next.add(target)
    return next
  }
  const [lo, hi] = start <= end ? [start, end] : [end, start]
  for (let i = lo; i <= hi; i++) next.add(orderedKeys[i]!)
  return next
}

/**
 * Separates selected tasks into launchable ready tasks (topologically ordered) and left-out tasks, and lists any
 * unselected blockers the window should offer to add.
 */
export function buildGroupPreview(
  selectedKeys: ReadonlySet<string>,
  allTasks: readonly SelectableTask[],
): GroupPreview {
  const byKey = new Map(allTasks.map((t) => [t.key, t]))
  const leftOut: SelectableTask[] = []
  const ready: SelectableTask[] = []
  for (const key of selectedKeys) {
    const task = byKey.get(key)
    if (task === undefined) continue
    if (task.category === 'ready') ready.push(task)
    else leftOut.push(task)
  }

  const readyKeys = new Set(ready.map((t) => t.key))
  const missingSet = new Set<string>()
  const indegree = new Map<string, number>()
  const dependents = new Map<string, string[]>()

  for (const task of ready) {
    indegree.set(task.key, indegree.get(task.key) ?? 0)
    for (const dep of task.blockedBy) {
      if (readyKeys.has(dep)) {
        indegree.set(task.key, (indegree.get(task.key) ?? 0) + 1)
        const list = dependents.get(dep) ?? []
        list.push(task.key)
        dependents.set(dep, list)
      } else {
        const depTask = byKey.get(dep)
        if (depTask !== undefined && depTask.category !== 'done' && depTask.category !== 'dropped') {
          missingSet.add(dep)
        }
      }
    }
  }

  const queue = ready.filter((t) => (indegree.get(t.key) ?? 0) === 0).map((t) => t.key)
  const ordered: SelectableTask[] = []
  while (queue.length > 0) {
    const key = queue.shift()!
    ordered.push(byKey.get(key)!)
    for (const next of dependents.get(key) ?? []) {
      const count = (indegree.get(next) ?? 1) - 1
      indegree.set(next, count)
      if (count === 0) queue.push(next)
    }
  }
  // Keep any cyclic tasks visible at the end so the dialog can report them.
  const seen = new Set(ordered.map((t) => t.key))
  for (const task of ready) {
    if (!seen.has(task.key)) ordered.push(task)
  }

  return {
    ordered,
    leftOut,
    missingBlockers: [...missingSet],
  }
}
