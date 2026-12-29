// The stack presets a folder's top-level files show, on the first-run page (ts-0329-fw, ts-0398-tb), each with the
// files that showed it. Nothing runs a preset's commands, and the text says so.
import { useEffect, useState } from 'react'
import { type OwnerClient, toOwnerError } from '../owner/client.ts'
import type { BoardStackPresetsResultOutput } from '../owner/generated.ts'

type Preset = BoardStackPresetsResultOutput['presets'][number]

export function StackPresetsBanner({ presets }: { readonly presets: readonly Preset[] }) {
  if (presets.length === 0) return null
  return (
    <section aria-label="Detected stack presets" className="flex flex-col gap-2 rounded-lg border bg-muted/30 p-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-semibold text-foreground">Detected stack presets</span>
        <span className="text-muted-foreground">Built-in suggestions. Collide does not run them by itself.</span>
      </div>
      <ul className="flex flex-col gap-2">
        {presets.map((preset) => (
          <li key={preset.id} className="flex flex-col gap-1 rounded border bg-card p-2.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-medium text-foreground">{preset.name}</span>
              <span className="text-muted-foreground">From {preset.source}</span>
            </div>
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-muted-foreground">
              <dt>Fast check</dt>
              <dd className="font-mono text-foreground">{preset.fast_check}</dd>
              <dt>Full check</dt>
              <dd className="font-mono text-foreground">{preset.full_check}</dd>
              {preset.allowed_hosts.length > 0 ? (
                <>
                  <dt>Hosts</dt>
                  <dd className="font-mono">{preset.allowed_hosts.join(', ')}</dd>
                </>
              ) : null}
              {preset.seed_artifact_paths.length > 0 ? (
                <>
                  <dt>Build folders</dt>
                  <dd className="font-mono">{preset.seed_artifact_paths.join(', ')}</dd>
                </>
              ) : null}
            </dl>
          </li>
        ))}
      </ul>
    </section>
  )
}

/** Reads the presets of `folder`, again whenever `stamp` changes (the page's Check again). */
export function FolderPresets({
  owner,
  folder,
  stamp,
}: {
  readonly owner: OwnerClient
  readonly folder: string
  readonly stamp: unknown
}) {
  const [read, setRead] = useState<{ folder: string; presets: readonly Preset[]; problem: string | null } | null>(null)
  useEffect(() => {
    let current = true
    owner.rpc('board.stack_presets', { root: folder }).then(
      ({ presets }) => current && setRead({ folder, presets, problem: null }),
      (failure: unknown) => current && setRead({ folder, presets: [], problem: toOwnerError(failure).message }),
    )
    return () => {
      current = false
    }
  }, [owner, folder, stamp])
  if (read?.folder !== folder) return null
  if (read.problem !== null) {
    return <p className="text-xs text-muted-foreground">{`Collide could not look for stack presets: ${read.problem}`}</p>
  }
  return <StackPresetsBanner presets={read.presets} />
}
