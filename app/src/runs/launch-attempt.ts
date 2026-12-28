import type { LaunchTaskOutcome, LaunchTaskRequest } from '../loop/loop.ts'

/**
 * Asks for the run. After a refusal the preview is fetched again, so the dialog shows what the plan
 * lists now (ts-0504-sg). It never starts again by itself: the person approves by pressing Start.
 */
export async function attemptLaunch(
  onLaunch: (request: LaunchTaskRequest) => Promise<LaunchTaskOutcome>,
  request: LaunchTaskRequest,
  refreshPreview: () => void,
): Promise<LaunchTaskOutcome> {
  const outcome = await onLaunch(request)
  if (outcome.started === null) refreshPreview()
  return outcome
}
