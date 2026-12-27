// Launch-time approval dialog for external action grants (ts-0504-sg).
// Lists every external effect a plan requests for this single launch; grants expire when the launch ends, never become
// standing settings, never expose credentials, and never allow force push.
import { useId } from 'react'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import type * as G from '../owner/generated.ts'

export interface GrantApprovalDialogProps {
  readonly launchId: string
  readonly grants: readonly G.ExternalGrantWireInput[]
  readonly busy?: boolean
  readonly problem?: string | null
  readonly onApprove: () => void
  readonly onCancel: () => void
}

const EFFECT_WORDS: Record<G.ExternalGrantWireInput['effect'], string> = {
  push: 'Push branch',
  api_write: 'API write',
  message: 'Send message',
}

export function GrantApprovalDialog({
  launchId,
  grants,
  busy = false,
  problem = null,
  onApprove,
  onCancel,
}: GrantApprovalDialogProps) {
  const titleId = useId()
  return (
    <section
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      className="flex flex-col gap-3 rounded-lg border bg-card p-4 text-sm shadow-pop"
    >
      <div className="flex flex-col gap-1">
        <h2 id={titleId} className="text-base font-semibold">
          Approve external actions for this launch
        </h2>
        <p className="text-xs text-muted-foreground">
          {`These grants apply only to launch ${launchId}. They expire when it ends, never allow force push, and never share sign-in tokens with agents or scripts.`}
        </p>
      </div>
      {grants.length === 0 ? (
        <p className="text-xs text-muted-foreground">This launch requests no external actions.</p>
      ) : (
        <ul aria-label="Requested external grants" className="flex flex-col gap-2">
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
      )}
      {problem === null ? null : (
        <p role="alert" className="text-xs text-destructive">
          {problem}
        </p>
      )}
      <div className="flex items-center justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onClick={onCancel} disabled={busy}>
          Cancel
        </Button>
        <Button type="button" size="sm" onClick={onApprove} disabled={busy}>
          {busy ? 'Starting…' : 'Approve for this launch'}
        </Button>
      </div>
    </section>
  )
}
