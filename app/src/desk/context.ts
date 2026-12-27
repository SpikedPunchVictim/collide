// Screen context shared with the Desk from any page (ts-0498-hb).
// The person sees every included field and can leave it out; private items are dropped when excluded.

export interface ScreenContextInput {
  readonly page: 'overview' | 'tasks' | 'planning' | 'comms' | 'events' | 'settings'
  readonly boardId: string | null
  readonly viewName?: string | null
  readonly visibleTaskKeys?: readonly string[]
  readonly privateTaskKeys?: ReadonlySet<string>
  readonly openTaskKey?: string | null
  readonly openRunId?: string | null
  readonly includeContext: boolean
  readonly includePrivate?: boolean
}

export interface SharedScreenContext {
  readonly page: ScreenContextInput['page']
  readonly boardId: string | null
  readonly viewName: string | null
  readonly visibleTaskKeys: readonly string[]
  readonly openTaskKey: string | null
  readonly openRunId: string | null
}

/** Builds the exact context payload shared with the Desk, or `null` when the person chooses to leave it out. */
export function buildScreenContext(input: ScreenContextInput): SharedScreenContext | null {
  if (!input.includeContext) return null
  const privateSet = input.privateTaskKeys ?? new Set<string>()
  const allowPrivate = input.includePrivate === true
  const visible = (input.visibleTaskKeys ?? []).filter((key) => allowPrivate || !privateSet.has(key))
  const openTaskKey =
    input.openTaskKey != null && (allowPrivate || !privateSet.has(input.openTaskKey))
      ? input.openTaskKey
      : null
  return {
    page: input.page,
    boardId: input.boardId,
    viewName: input.viewName ?? null,
    visibleTaskKeys: visible,
    openTaskKey,
    openRunId: input.openRunId ?? null,
  }
}

/** Human-readable summary of what will be shared with the Desk. */
export function describeSharedContext(ctx: SharedScreenContext | null): string {
  if (ctx === null) return 'Nothing from this screen is shared.'
  const parts: string[] = [`page: ${ctx.page}`]
  if (ctx.viewName !== null) parts.push(`view: ${ctx.viewName}`)
  if (ctx.visibleTaskKeys.length > 0) parts.push(`${ctx.visibleTaskKeys.length} tasks`)
  if (ctx.openTaskKey !== null) parts.push(`open task: ${ctx.openTaskKey}`)
  if (ctx.openRunId !== null) parts.push(`open run: ${ctx.openRunId}`)
  return `Sharing ${parts.join(', ')}.`
}
