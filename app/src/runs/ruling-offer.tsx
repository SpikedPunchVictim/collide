// The offer to add what a person just decided to the repo's instructions (ts-0398-tb): after they answer a question, or
// drop a follow-up an agent raised. The offer only opens the dialog; nothing is written until the person confirms there.
import { createContext, type ReactNode, useContext, useState } from 'react'
import { Button } from '@/components/ui/button'
import { type OwnerClient, toOwnerError } from '../owner/client.ts'
import { PromoteRulingDialog, type PromoteRulingSubmission } from './PromoteRulingDialog.tsx'

export interface Ruling {
  /** What was decided on, such as a task's id. It is written beside the rule. */
  readonly source: string
  /** The rule line as first offered, which the person edits. */
  readonly rule: string
}

const OfferContext = createContext<(ruling: Ruling) => void>(() => {})

/** Offers to add a ruling to the instructions. Outside a `RulingOffers` it does nothing. */
export const useOfferRuling = () => useContext(OfferContext)

export function RulingOffers({
  owner,
  boardId,
  children,
}: {
  readonly owner: OwnerClient
  readonly boardId: string | null
  readonly children: ReactNode
}) {
  // The board is held with the offer: a switch of boards must not write one repo's ruling into another.
  const [offer, setOffer] = useState<(Ruling & { readonly board: string }) | null>(null)
  const [writing, setWriting] = useState(false)
  const close = () => {
    setOffer(null)
    setWriting(false)
  }
  const confirm = async (board: string, source: string, submission: PromoteRulingSubmission) => {
    try {
      await owner.rpc('board.promote_ruling', {
        board,
        file: submission.targetFile,
        rule: submission.ruleText,
        source,
        commit: submission.commitOnBase,
      })
      return null
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }
  return (
    <OfferContext.Provider
      value={(ruling) => {
        // An open dialog holds the person's edits, so a later ruling does not replace it.
        if (boardId !== null && !writing) setOffer({ ...ruling, board: boardId })
      }}
    >
      {children}
      {offer === null ? null : writing ? (
        <PromoteRulingDialog
          sourceLabel={offer.source}
          initialRule={offer.rule}
          onConfirm={(submission) => confirm(offer.board, offer.source, submission)}
          onClosed={close}
        />
      ) : (
        <aside
          aria-label="Add to instructions"
          className="fixed right-4 bottom-4 z-50 flex max-w-sm flex-col gap-2 rounded-lg border bg-card p-3 text-sm shadow-pop"
        >
          <p className="break-words">{offer.rule}</p>
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={close}>
              Not now
            </Button>
            <Button size="sm" onClick={() => setWriting(true)}>
              Add to instructions
            </Button>
          </div>
        </aside>
      )}
    </OfferContext.Provider>
  )
}
