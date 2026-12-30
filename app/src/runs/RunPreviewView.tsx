// Renders the `run.preview` summary inside LaunchDialog (ts-0385-hn; 0.11, 0.3).
// Each row is rendered only when the daemon provided it; nothing is defaulted or inferred here.
import { Fragment } from 'react'
import { Badge } from '@/components/ui/badge'
import { Callout } from '@/components/callout'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Chips } from '../loop/Chips.tsx'
import type { PreviewStartFolderItem, RunPreviewState } from './runPreview.ts'

function roleLabel(role: string): string {
  if (role.length === 0) return role
  return `${role[0]!.toUpperCase()}${role.slice(1)}`
}

function StartFolderValue({ items }: { readonly items: readonly PreviewStartFolderItem[] }) {
  const unique = new Set(items.map((item) => item.folder))
  if (unique.size === 1) {
    return <span className="font-mono">{items[0]!.folder}</span>
  }
  return (
    <span className="flex flex-wrap gap-x-3 gap-y-0.5 font-mono">
      {items.map((item) => (
        <span key={`${item.phase}:${item.folder}`}>{`${item.phase}: ${item.folder}`}</span>
      ))}
    </span>
  )
}

export interface RunPreviewViewProps {
  readonly state: RunPreviewState
}

export function RunPreviewView({ state }: RunPreviewViewProps) {
  return (
    <section aria-label="Run preview" className="rounded-md border bg-muted/30 p-3 text-xs">
      {state.status === 'loading' ? (
        <p role="status" className="text-muted-foreground">
          Checking workflow preview…
        </p>
      ) : state.status === 'error' ? (
        <p role="alert" className="text-destructive">
          {state.message}
        </p>
      ) : (
        <div className="flex flex-col gap-2">
          <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1.5">
            <dt className="text-muted-foreground">Branch</dt>
            <dd className="font-mono">{state.model.line}</dd>

            {state.model.badges.length > 0 ? (
              <>
                <dt className="text-muted-foreground">Badges</dt>
                <dd className="flex flex-wrap gap-1">
                  {state.model.badges.map((badge) => (
                    <Badge key={badge.id} variant="outline" className="text-2xs">
                      {badge.label}
                    </Badge>
                  ))}
                </dd>
              </>
            ) : null}

            {state.model.phases.length > 0 ? (
              <>
                <dt className="text-muted-foreground">Phases</dt>
                <dd className="flex flex-wrap gap-1">
                  {state.model.phases.map((phase) => (
                    <Badge key={phase.name} variant="secondary" className="text-2xs">
                      {phase.name}
                    </Badge>
                  ))}
                </dd>
              </>
            ) : null}

            {state.model.startFolders.length > 0 ? (
              <>
                <dt className="text-muted-foreground">Start folder</dt>
                <dd>
                  <StartFolderValue items={state.model.startFolders} />
                </dd>
              </>
            ) : null}

            {state.model.implementations.map((impl) => (
              <Fragment key={impl.role}>
                <dt className="text-muted-foreground">{roleLabel(impl.role)}</dt>
                <dd className="font-mono">{impl.name}</dd>
              </Fragment>
            ))}

            {state.model.tasks.length > 0 ? (
              <>
                <dt className="text-muted-foreground">Tasks</dt>
                <dd className="flex flex-col gap-1">
                  {state.model.tasks.map((task) => (
                    <span
                      key={task.key}
                      className={task.accepted ? 'text-foreground' : 'text-destructive'}
                    >
                      <span className="font-mono">{task.key}</span>
                      {task.accepted
                        ? ` — accepted (${task.status})`
                        : task.reason !== null
                          ? ` — refused: ${task.reason}`
                          : ` — refused (${task.status})`}
                    </span>
                  ))}
                </dd>
              </>
            ) : null}

            {state.model.userHooks.length > 0 ? (
              <>
                <dt className="text-muted-foreground">User hooks</dt>
                <dd className="flex flex-col gap-1">
                  {state.model.userHooks.map((hook, idx) => (
                    <span key={`${hook.phase}:${hook.name}:${idx}`}>
                      <span className="font-mono">{hook.phase}</span>
                      {' · '}
                      <span className="font-mono">{hook.name}</span>
                      {hook.flags.length > 0 ? ` — ${hook.flags.join('; ')}` : null}
                    </span>
                  ))}
                </dd>
              </>
            ) : null}

            {state.model.modelEndpointHost !== null ? (
              <>
                <dt className="text-muted-foreground">Model endpoint</dt>
                <dd className="font-mono">{state.model.modelEndpointHost}</dd>
              </>
            ) : null}

            {state.model.claudeVersions !== null ? (
              <>
                <dt className="text-muted-foreground">Claude versions</dt>
                <dd>
                  <TooltipProvider>
                    <Chips
                      inUse={state.model.claudeVersions.inUse}
                      published={state.model.claudeVersions.published}
                    />
                  </TooltipProvider>
                </dd>
              </>
            ) : null}
          </dl>

          {state.model.warnings.length > 0 ? (
            <Callout tone="warning" className="p-2 text-xs">
              <ul aria-label="Preview warnings" className="flex flex-col gap-1">
                {state.model.warnings.map((warning, idx) => (
                  <li key={idx}>{warning}</li>
                ))}
              </ul>
            </Callout>
          ) : null}
        </div>
      )}
    </section>
  )
}
