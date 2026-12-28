// The build caches offered for the ecosystems a repo shows (ts-0623-ec). `EcosystemBanner` asks once, on the first
// open of a board; `EcosystemSettings` turns each on or off later, on the Storage tab. A read that fails shows nothing:
// the offer is optional.
import { useCallback, useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Callout } from '../components/callout.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type { BoardEcosystemsResultOutput } from '../owner/generated.ts'

interface Props {
  readonly owner: OwnerClient
  readonly boardId: string
}

function useEcosystems({ owner, boardId }: Props) {
  const [state, setState] = useState<BoardEcosystemsResultOutput | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  useEffect(() => {
    let current = true
    setState(null)
    owner.rpc('board.ecosystems', { board: boardId }).then(
      (result) => current && setState(result),
      () => {},
    )
    return () => {
      current = false
    }
  }, [owner, boardId])
  const save = useCallback(
    async (enabled: string[]) => {
      setFailed(null)
      try {
        setState(await owner.rpc('board.set_ecosystems', { board: boardId, enabled }))
      } catch (failure) {
        setFailed(toOwnerError(failure).message)
      }
    },
    [owner, boardId],
  )
  return { state, failed, save }
}

function Choices({
  caches,
  chosen,
  onChange,
}: {
  caches: BoardEcosystemsResultOutput['caches']
  chosen: readonly string[]
  onChange: (chosen: string[]) => void
}) {
  return (
    <ul className="flex flex-col gap-1">
      {caches.map((cache) => (
        <li key={cache.id}>
          <label className="flex items-start gap-2">
            <input
              type="checkbox"
              className="mt-1"
              disabled={cache.unavailable != null}
              checked={cache.unavailable == null && chosen.includes(cache.id)}
              onChange={(event) =>
                onChange(event.target.checked ? [...chosen, cache.id] : chosen.filter((id) => id !== cache.id))
              }
            />
            <span>
              <b>{cache.title}</b>
              <span className="block text-muted-foreground">{cache.unavailable ?? cache.detail}</span>
            </span>
          </label>
        </li>
      ))}
    </ul>
  )
}

// Remember "Skip" across tab switches within this window session (ts-0623-ec r1-A-3).
const skippedBoards = new Set<string>()

export function EcosystemBanner(props: Props) {
  const { state, failed, save } = useEcosystems(props)
  const [, bump] = useState(0)
  if (state === null || state.enabled != null || skippedBoards.has(props.boardId) || state.caches.length === 0) {
    return null
  }
  return (
    <EcosystemOffer
      state={state}
      failed={failed}
      onSave={save}
      onSkip={() => {
        skippedBoards.add(props.boardId)
        bump((n) => n + 1)
      }}
    />
  )
}

export function EcosystemOffer({
  state,
  failed,
  onSave,
  onSkip,
}: {
  state: BoardEcosystemsResultOutput
  failed: string | null
  onSave: (enabled: string[]) => void
  onSkip: () => void
}) {
  const [chosen, setChosen] = useState<string[] | null>(null)
  const available = state.caches.filter((cache) => cache.unavailable == null).map((cache) => cache.id)
  const selected = chosen ?? available
  return (
    <Callout tone="info" role="region" aria-label="Build caches" className="flex flex-col gap-2 px-3.5 py-2.5">
      <span>
        <b>{state.ecosystems.join(', ')}</b> found. Keep build caches for this board, apart from your own and from
        other boards?
      </span>
      <Choices caches={state.caches} chosen={selected} onChange={setChosen} />
      {failed === null ? null : <span role="alert">{failed}</span>}
      <span className="flex flex-wrap gap-2">
        <Button size="sm" disabled={selected.length === 0} onClick={() => onSave(selected)}>
          Enable selected
        </Button>
        <Button size="sm" variant="outline" onClick={onSkip}>
          Skip
        </Button>
        <Button size="sm" variant="ghost" onClick={() => onSave([])}>
          Never ask for this project
        </Button>
      </span>
    </Callout>
  )
}

export function EcosystemSettings(props: Props) {
  const { state, failed, save } = useEcosystems(props)
  if (state === null || state.caches.length === 0) return null
  return (
    <section aria-label="Build caches" className="flex flex-col gap-2">
      <h3 className="text-sm font-semibold">Build caches</h3>
      <Choices caches={state.caches} chosen={state.enabled ?? []} onChange={(enabled) => void save(enabled)} />
      {failed === null ? null : <span role="alert">{failed}</span>}
      <p className="text-muted-foreground">
        They apply to runs started from now. Their size is part of the toolchain cache below, and Clear cache deletes
        them.
      </p>
    </section>
  )
}
