// The model each phase takes from the next run (ts-0563-sp).
import { useCallback, useEffect, useState } from 'react'
import type { OwnerClient } from '../owner/client.ts'

export function usePhaseModels(owner: OwnerClient) {
  const [models, setModels] = useState<Readonly<Record<string, string>>>({})
  const [error, setError] = useState<string | null>(null)
  const take = useCallback(
    (asked: Promise<{ readonly models: Readonly<Record<string, string>> }>) => {
      asked.then(
        (answer) => {
          setModels(answer.models)
          setError(null)
        },
        (failure: unknown) => setError(failure instanceof Error ? failure.message : String(failure)),
      )
    },
    [],
  )
  useEffect(() => take(owner.rpc('workflow.get_phase_models', {})), [owner, take])
  const use = useCallback(
    (phase: string, model: string) => take(owner.rpc('workflow.set_phase_model', { phase, model })),
    [owner, take],
  )
  return { models, error, use }
}
