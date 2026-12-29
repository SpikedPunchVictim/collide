// Dialog to promote an owner ruling or dismissed review finding into repository instructions (ts-0331-jy).
import { type FormEvent, useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { WINDOW } from '../frame/LocateWindow.tsx'

export interface PromoteRulingSubmission {
  readonly targetFile: string
  readonly ruleText: string
  readonly commitOnBase: boolean
}

export interface PromoteRulingDialogProps {
  readonly sourceLabel: string
  readonly initialRule: string
  readonly defaultTargetFile?: string
  readonly onConfirm: (submission: PromoteRulingSubmission) => Promise<string | null>
  readonly onClosed: () => void
}

export function PromoteRulingDialog({
  sourceLabel,
  initialRule,
  defaultTargetFile = 'CLAUDE.md',
  onConfirm,
  onClosed,
}: PromoteRulingDialogProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const targetId = useId()
  const ruleId = useId()
  const [targetFile, setTargetFile] = useState(defaultTargetFile)
  const [ruleText, setRuleText] = useState(initialRule)
  const [commitOnBase, setCommitOnBase] = useState(true)
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    const element = dialog.current
    if (element !== null && !element.open) {
      if (typeof element.showModal === 'function') element.showModal()
      else element.setAttribute('open', '')
    }
  }, [])

  const shut = () => {
    const element = dialog.current
    if (element !== null && typeof element.close === 'function' && element.open) element.close()
    else onClosed()
  }

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (ruleText.trim() === '' || busy) return
    setBusy(true)
    setProblem(null)
    try {
      const err = await onConfirm({
        targetFile: targetFile.trim() || 'CLAUDE.md',
        ruleText: ruleText.trim(),
        commitOnBase,
      })
      if (err !== null) setProblem(err)
      else shut()
    } finally {
      setBusy(false)
    }
  }

  return (
    <dialog ref={dialog} aria-labelledby={titleId} onClose={onClosed} className={WINDOW}>
      <form onSubmit={submit} className="flex flex-col gap-3">
        <div>
          <h2 id={titleId} className="text-base font-semibold">
            Save to repo instructions
          </h2>
          <p className="text-xs text-muted-foreground">
            Promote <span className="font-mono">{sourceLabel}</span> so future runs follow this ruling automatically.
          </p>
        </div>

        <div className="flex flex-col gap-1">
          <label htmlFor={targetId} className="text-xs font-medium text-muted-foreground">
            Target instruction file
          </label>
          <Input id={targetId} value={targetFile} onChange={(e) => setTargetFile(e.target.value)} />
        </div>

        <div className="flex flex-col gap-1">
          <label htmlFor={ruleId} className="text-xs font-medium text-muted-foreground">
            Rule to append under ## Review Rulings
          </label>
          <Textarea id={ruleId} value={ruleText} onChange={(e) => setRuleText(e.target.value)} />
        </div>

        <label className="flex items-center gap-2 text-xs text-muted-foreground">
          <input
            type="checkbox"
            checked={commitOnBase}
            onChange={(e) => setCommitOnBase(e.target.checked)}
          />
          Commit the file now, with any other uncommitted changes in it. Unchecked, the change stays uncommitted.
        </label>

        {problem === null ? null : (
          <p role="alert" className="text-xs text-destructive">
            {problem}
          </p>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <Button type="button" variant="outline" onClick={shut} disabled={busy}>
            Cancel
          </Button>
          <Button type="submit" disabled={busy || ruleText.trim() === ''}>
            {busy ? 'Saving…' : 'Save rule'}
          </Button>
        </div>
      </form>
    </dialog>
  )
}
