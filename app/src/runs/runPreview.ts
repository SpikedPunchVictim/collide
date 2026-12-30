// Pure reducer and view-model builder for `run.preview` (ts-0385-hn; 0.11, 0.3).
// Every shown line comes directly from the daemon's `run.preview` result; the app computes none.
import { type VersionChips, versionChips } from '../loop/words.ts'
import type * as G from '../owner/generated.ts'

export type PreviewBadge = NonNullable<G.RunPreviewResultOutput['badges']>[number]
export type PreviewPhaseKind = G.RunPreviewResultOutput['phases'][number]['kind']

export const PREVIEW_BADGE_LABELS: Record<PreviewBadge, string> = {
  dev_pack: 'dev pack',
  agent_work: 'agentWork',
}

export interface PreviewBadgeItem {
  readonly id: PreviewBadge
  readonly label: string
}

export interface PreviewPhaseItem {
  readonly name: string
  readonly kind: PreviewPhaseKind
  readonly start: string | null
}

export interface PreviewStartFolderItem {
  readonly phase: string
  readonly folder: string
}

export interface PreviewImplementationItem {
  readonly role: string
  readonly name: string
}

export interface PreviewTaskItem {
  readonly key: string
  readonly status: string
  readonly accepted: boolean
  readonly reason: string | null
}

export interface PreviewHookItem {
  readonly phase: string
  readonly name: string
  readonly flags: readonly string[]
}

export interface RunPreviewModel {
  readonly line: string
  readonly workflow: string
  readonly badges: readonly PreviewBadgeItem[]
  readonly phases: readonly PreviewPhaseItem[]
  readonly startFolders: readonly PreviewStartFolderItem[]
  readonly implementations: readonly PreviewImplementationItem[]
  readonly tasks: readonly PreviewTaskItem[]
  readonly userHooks: readonly PreviewHookItem[]
  readonly modelEndpointHost: string | null
  readonly claudeVersions: VersionChips | null
  readonly warnings: readonly string[]
}

export type RunPreviewState =
  | { readonly status: 'loading' }
  | { readonly status: 'error'; readonly message: string }
  | {
      readonly status: 'ready'
      readonly raw: G.RunPreviewResultOutput
      readonly model: RunPreviewModel
    }

export type RunPreviewAction =
  | { readonly type: 'loading' }
  | { readonly type: 'loaded'; readonly result: G.RunPreviewResultOutput; readonly nowMs: number }
  | { readonly type: 'failed'; readonly message: string }

export const INITIAL_RUN_PREVIEW_STATE: RunPreviewState = { status: 'loading' }

export function buildRunPreviewModel(
  result: G.RunPreviewResultOutput,
  nowMs: number,
): RunPreviewModel {
  const badges: PreviewBadgeItem[] = (result.badges ?? []).map((id) => ({
    id,
    label: PREVIEW_BADGE_LABELS[id],
  }))
  const phases: PreviewPhaseItem[] = result.phases.map((phase) => ({
    name: phase.name,
    kind: phase.kind,
    start: phase.start ?? null,
  }))
  const startFolders: PreviewStartFolderItem[] = phases
    .filter((phase): phase is PreviewPhaseItem & { readonly start: string } => phase.start !== null)
    .map((phase) => ({ phase: phase.name, folder: phase.start }))
  const implementations: PreviewImplementationItem[] = Object.entries(result.implementations).map(
    ([role, name]) => ({ role, name }),
  )
  const tasks: PreviewTaskItem[] = result.tasks.map((task) => ({
    key: task.key,
    status: task.status,
    accepted: task.accepted,
    reason: task.accepted ? null : (task.lacks ?? null),
  }))
  const userHooks: PreviewHookItem[] = (result.user_hooks ?? []).map((hook) => ({
    phase: hook.phase,
    name: hook.name,
    flags: hook.flags ?? [],
  }))
  return {
    line: result.line,
    workflow: result.workflow,
    badges,
    phases,
    startFolders,
    implementations,
    tasks,
    userHooks,
    modelEndpointHost: result.model_endpoint_host ?? null,
    claudeVersions: versionChips(result.claude_versions ?? null, nowMs),
    warnings: result.warnings ?? [],
  }
}

export function reduceRunPreview(
  _state: RunPreviewState,
  action: RunPreviewAction,
): RunPreviewState {
  switch (action.type) {
    case 'loading':
      return { status: 'loading' }
    case 'failed':
      return { status: 'error', message: action.message }
    case 'loaded':
      return {
        status: 'ready',
        raw: action.result,
        model: buildRunPreviewModel(action.result, action.nowMs),
      }
  }
}
