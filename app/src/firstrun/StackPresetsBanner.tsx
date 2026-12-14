// First-run & Settings auto-detected stack presets summary (ts-0329-fw): makes zero-config defaults transparent and
// clearly states that `.collide/board.yaml` or a pack overrides any value.
import { Badge } from '@/components/ui/badge'

export interface DetectedStackPreset {
  readonly id: string
  readonly name: string
  readonly fastCheck: string
  readonly fullCheck: string
  readonly allowedHosts: readonly string[]
  readonly seedArtifactPaths: readonly string[]
  readonly overriddenByBoard?: boolean
}

export interface StackPresetsBannerProps {
  readonly presets: readonly DetectedStackPreset[]
}

export function StackPresetsBanner({ presets }: StackPresetsBannerProps) {
  if (presets.length === 0) return null
  return (
    <section
      aria-label="Auto-detected stack presets"
      className="flex flex-col gap-2 rounded-lg border bg-muted/30 p-3 text-xs"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-semibold text-foreground">Auto-detected stack presets</span>
        <span className="text-muted-foreground">Overridable in .collide/board.yaml</span>
      </div>
      <ul className="flex flex-col gap-2">
        {presets.map((preset) => (
          <li key={preset.id} className="flex flex-col gap-1 rounded border bg-card p-2.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-medium text-foreground">{preset.name}</span>
              <Badge variant={preset.overriddenByBoard ? 'outline' : 'secondary'} className="text-2xs">
                {preset.overriddenByBoard ? 'Overridden by board.yaml' : 'Built-in preset'}
              </Badge>
            </div>
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-muted-foreground">
              <dt>Fast check</dt>
              <dd className="font-mono text-foreground">{preset.fastCheck}</dd>
              <dt>Full check</dt>
              <dd className="font-mono text-foreground">{preset.fullCheck}</dd>
              {preset.allowedHosts.length > 0 ? (
                <>
                  <dt>Hosts</dt>
                  <dd className="font-mono">{preset.allowedHosts.join(', ')}</dd>
                </>
              ) : null}
              {preset.seedArtifactPaths.length > 0 ? (
                <>
                  <dt>CoW seed dirs</dt>
                  <dd className="font-mono">{preset.seedArtifactPaths.join(', ')}</dd>
                </>
              ) : null}
            </dl>
          </li>
        ))}
      </ul>
    </section>
  )
}
