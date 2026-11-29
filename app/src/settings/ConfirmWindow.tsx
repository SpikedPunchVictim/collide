// A window that asks a yes before a change that is hard to see (ts-0210-mz): the Agents page's Acknowledge and Remove.
// It is the browser's own `<dialog>`, as `SecretWindow` is, so it holds the focus and closes on Escape. `onConfirm`
// answers the daemon's words when it was refused, which stay in the window, or null, which closes it.
import { type ReactNode, useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { WINDOW } from '../frame/LocateWindow.tsx'

export interface ConfirmWindowProps {
  readonly title: string
  readonly children: ReactNode
  readonly confirm: string
  readonly onConfirm: () => Promise<string | null>
  /** The window has closed: by Cancel, by Escape, or once the change was made. */
  readonly onClosed: () => void
}

export function ConfirmWindow({ title, children, confirm, onConfirm, onClosed }: ConfirmWindowProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    const element = dialog.current
    if (element !== null && !element.open) element.showModal()
  }, [])
  const shut = () => dialog.current?.close()
  const go = async () => {
    setBusy(true)
    setProblem(null)
    try {
      const refused = await onConfirm()
      if (refused === null) shut()
      else setProblem(refused)
    } finally {
      setBusy(false)
    }
  }
  return (
    <dialog ref={dialog} aria-labelledby={titleId} onClose={onClosed} className={WINDOW}>
      <div className="flex flex-col gap-3">
        <h2 id={titleId} className="text-base font-semibold">
          {title}
        </h2>
        {children}
        {problem === null ? null : (
          <p role="alert" className="whitespace-pre-wrap text-destructive">
            {problem}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={shut}>
            Cancel
          </Button>
          <Button type="button" disabled={busy} onClick={() => void go()}>
            {confirm}
          </Button>
        </div>
      </div>
    </dialog>
  )
}
