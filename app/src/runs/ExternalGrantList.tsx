// What a launch asks to do outside the machine (ts-0504-sg), shown in the Launch dialog. Starting the run approves
// the list for that run alone.
import { useId } from 'react'
import { Badge } from '@/components/ui/badge'
import type * as G from '../owner/generated.ts'

const EFFECT_WORDS: Record<G.ExternalGrantWireOutput['effect'], string> = {
  push: 'Push branch',
  api_write: 'API write',
  message: 'Send message',
}

export function ExternalGrantList({ grants }: { readonly grants: readonly G.ExternalGrantWireOutput[] }) {
  const titleId = useId()
  return (
    <section aria-labelledby={titleId} className="flex flex-col gap-2 rounded-lg border p-3">
      <h3 id={titleId} className="text-xs font-semibold">
        Outside this machine
      </h3>
      <p className="text-xs text-muted-foreground">
        Starting the run approves these for this run only. They end with it and never allow force push.
      </p>
      <ul aria-label="Requested external actions" className="flex flex-col gap-2">
        {grants.map((grant, idx) => (
          <li
            key={`${grant.host}:${grant.target}:${grant.effect}:${idx}`}
            className="flex flex-wrap items-center gap-2 rounded-md border px-3 py-2 text-xs"
          >
            <Badge variant="outline">{EFFECT_WORDS[grant.effect]}</Badge>
            <span className="font-mono font-medium">{grant.host}</span>
            <span className="text-muted-foreground">{grant.target}</span>
            <span className="text-muted-foreground">{`sign-in: ${grant.sign_in}`}</span>
            {grant.effect === 'push' ? (
              <span className="text-muted-foreground">
                {grant.branches && grant.branches.length > 0
                  ? `branches: ${grant.branches.join(', ')}`
                  : 'no branches allowed'}
              </span>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  )
}
