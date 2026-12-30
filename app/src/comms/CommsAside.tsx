// Right-hand aside for a session in Comms (ts-0412-vj; 0.11, Comms): holds the person's "What it is for",
// pinned replies (copied so they survive `/compact`), free Markdown notes saved locally on this machine, and
// the "End this session…" confirmation offering to delete the session's pins (ticked by default).
import { useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { WINDOW } from '../frame/LocateWindow.tsx'
import { clockWords } from '../lib/format.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import type { SessionNote, SessionPin } from './kept.ts'

const WIDE_WINDOW = [
  'dialog-in m-auto w-[min(56rem,calc(100vw-2rem))] max-h-[calc(100vh-3rem)] rounded-lg border bg-card p-5',
  'text-sm text-card-foreground shadow-modal backdrop:bg-overlay overflow-y-auto',
].join(' ')

export interface CommsAsideProps {
  readonly title: string
  readonly note: SessionNote
  readonly pins: readonly SessionPin[]
  /** True when the session is a live run that the person can end from here. */
  readonly canEnd: boolean
  readonly onSavePurpose: (purpose: string) => void
  readonly onSaveBody: (body: string) => void
  readonly onUnpin: (pinId: string) => void
  readonly onEndSession: (deletePins: boolean) => Promise<string | null>
}

function copyText(text: string): void {
  if (typeof navigator !== 'undefined' && navigator.clipboard !== undefined) {
    void navigator.clipboard.writeText(text).catch(() => {})
  }
}

export function CommsAside({
  title,
  note,
  pins,
  canEnd,
  onSavePurpose,
  onSaveBody,
  onUnpin,
  onEndSession,
}: CommsAsideProps) {
  const purposeId = useId()
  const [notesOpen, setNotesOpen] = useState(false)
  const [openPin, setOpenPin] = useState<SessionPin | null>(null)
  const [endingOpen, setEndingOpen] = useState(false)

  const savedStamp =
    note.savedAt > 0
      ? `Saved on this machine at ${clockWords(note.savedAt)}. Only you see them.`
      : 'Saved on this machine. Only you see them.'

  return (
    <aside aria-label="Kept from this session" className="flex min-w-0 flex-col gap-4 rounded-lg border bg-card p-3">
      <div className="flex flex-col gap-1.5">
        <label htmlFor={purposeId} className="text-xs font-semibold">
          What it is for
        </label>
        <Textarea
          id={purposeId}
          rows={2}
          className="min-h-14 text-sm"
          placeholder="One line you will recognise next week"
          value={note.purpose}
          onChange={(event) => onSavePurpose(event.target.value)}
        />
      </div>

      <div className="flex flex-col gap-2">
        <h3 className="text-xs font-semibold">Pinned replies</h3>
        {pins.length === 0 ? (
          <p className="text-xs text-muted-foreground">
            Pin a reply to keep it here, however long the chat grows.
          </p>
        ) : (
          <ul className="flex flex-col gap-2">
            {pins.map((pin) => (
              <li key={pin.id} className="flex flex-col gap-1.5 rounded-md border bg-background p-2">
                <div className="text-2xs text-muted-foreground">
                  {pin.turnAt !== undefined
                    ? `From the reply at ${pin.turnAt} · pinned ${clockWords(pin.pinnedAt)}`
                    : `Pinned at ${clockWords(pin.pinnedAt)}`}
                </div>
                <div className="max-h-24 overflow-hidden text-xs">
                  <Markdown text={pin.text} />
                </div>
                <div className="flex flex-wrap gap-1">
                  <Button variant="ghost" size="xs" onClick={() => setOpenPin(pin)}>
                    Open
                  </Button>
                  <Button variant="ghost" size="xs" onClick={() => copyText(pin.text)}>
                    Copy
                  </Button>
                  <Button variant="ghost" size="xs" onClick={() => onUnpin(pin.id)}>
                    Unpin
                  </Button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-xs font-semibold">Notes</h3>
          <Button variant="ghost" size="xs" onClick={() => setNotesOpen(true)}>
            Open the notes
          </Button>
        </div>
        <button
          type="button"
          onClick={() => setNotesOpen(true)}
          title="Open the notes"
          className="max-h-36 w-full cursor-pointer overflow-hidden rounded-md border bg-background p-2 text-left text-xs hover:bg-accent/40"
        >
          {note.body.trim() === '' ? (
            <span className="text-muted-foreground">Write down anything worth keeping.</span>
          ) : (
            <Markdown text={note.body} />
          )}
        </button>
        <p className="text-2xs text-muted-foreground">{savedStamp}</p>
      </div>

      {canEnd ? (
        <div className="border-t pt-3">
          <Button variant="outline" size="sm" onClick={() => setEndingOpen(true)}>
            End this session…
          </Button>
        </div>
      ) : null}

      {notesOpen ? (
        <NotesDialog
          title={title}
          body={note.body}
          savedStamp={savedStamp}
          onChange={onSaveBody}
          onClosed={() => setNotesOpen(false)}
        />
      ) : null}

      {openPin !== null ? (
        <PinDialog
          title={title}
          pin={openPin}
          onUnpin={() => {
            onUnpin(openPin.id)
            setOpenPin(null)
          }}
          onClosed={() => setOpenPin(null)}
        />
      ) : null}

      {endingOpen ? (
        <EndSessionDialog
          title={title}
          pinCount={pins.length}
          onConfirm={onEndSession}
          onClosed={() => setEndingOpen(false)}
        />
      ) : null}
    </aside>
  )
}

function NotesDialog({
  title,
  body,
  savedStamp,
  onChange,
  onClosed,
}: {
  readonly title: string
  readonly body: string
  readonly savedStamp: string
  readonly onChange: (body: string) => void
  readonly onClosed: () => void
}) {
  const dialogRef = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const writeId = useId()

  useEffect(() => {
    const el = dialogRef.current
    if (el !== null && !el.open && typeof el.showModal === 'function') el.showModal()
  }, [])

  return (
    <dialog ref={dialogRef} aria-labelledby={titleId} onClose={onClosed} className={WIDE_WINDOW}>
      <div className="flex flex-col gap-3">
        <h2 id={titleId} className="text-base font-semibold">
          {`Notes · ${title}`}
        </h2>
        <div className="grid gap-3 md:grid-cols-2">
          <div className="flex flex-col gap-1">
            <label htmlFor={writeId} className="text-xs font-medium text-muted-foreground">
              Write, in Markdown
            </label>
            <Textarea
              id={writeId}
              autoFocus
              rows={12}
              className="min-h-64 font-mono text-xs"
              placeholder="What you tried, what to do next, anything to keep."
              value={body}
              onChange={(event) => onChange(event.target.value)}
            />
          </div>
          <div className="flex flex-col gap-1">
            <span className="text-xs font-medium text-muted-foreground">Preview</span>
            <div className="min-h-64 overflow-y-auto rounded-md border bg-background p-3 text-sm">
              {body.trim() === '' ? (
                <p className="text-xs text-muted-foreground">Nothing written yet.</p>
              ) : (
                <Markdown text={body} />
              )}
            </div>
          </div>
        </div>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="text-xs text-muted-foreground">{savedStamp}</span>
          <Button onClick={() => dialogRef.current?.close()}>Done</Button>
        </div>
      </div>
    </dialog>
  )
}

function PinDialog({
  title,
  pin,
  onUnpin,
  onClosed,
}: {
  readonly title: string
  readonly pin: SessionPin
  readonly onUnpin: () => void
  readonly onClosed: () => void
}) {
  const dialogRef = useRef<HTMLDialogElement>(null)
  const titleId = useId()

  useEffect(() => {
    const el = dialogRef.current
    if (el !== null && !el.open && typeof el.showModal === 'function') el.showModal()
  }, [])

  return (
    <dialog ref={dialogRef} aria-labelledby={titleId} onClose={onClosed} className={WIDE_WINDOW}>
      <div className="flex flex-col gap-3">
        <h2 id={titleId} className="text-base font-semibold">
          {`Pinned from ${title}`}
        </h2>
        <p className="text-xs text-muted-foreground">
          A pin is a copy: it stays when the conversation is compacted.
        </p>
        <div className="max-h-96 overflow-y-auto rounded-md border bg-background p-3 text-sm">
          <Markdown text={pin.text} />
        </div>
        <div className="flex flex-wrap justify-end gap-2">
          <Button variant="outline" onClick={onUnpin}>
            Unpin
          </Button>
          <Button variant="outline" onClick={() => copyText(pin.text)}>
            Copy
          </Button>
          <Button onClick={() => dialogRef.current?.close()}>Close</Button>
        </div>
      </div>
    </dialog>
  )
}

function EndSessionDialog({
  title,
  pinCount,
  onConfirm,
  onClosed,
}: {
  readonly title: string
  readonly pinCount: number
  readonly onConfirm: (deletePins: boolean) => Promise<string | null>
  readonly onClosed: () => void
}) {
  const dialogRef = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const [deletePins, setDeletePins] = useState(true)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    const el = dialogRef.current
    if (el !== null && !el.open && typeof el.showModal === 'function') el.showModal()
  }, [])

  const confirm = async () => {
    setBusy(true)
    setError(null)
    const problem = await onConfirm(deletePins)
    setBusy(false)
    if (problem !== null) {
      setError(problem)
      return
    }
    dialogRef.current?.close()
  }

  return (
    <dialog ref={dialogRef} aria-labelledby={titleId} onClose={onClosed} className={WINDOW}>
      <div className="flex flex-col gap-3">
        <h2 id={titleId} className="text-base font-semibold">
          {`End "${title}"?`}
        </h2>
        <p className="text-sm text-muted-foreground">
          The agent stops. The session stays in the list with its notes.
        </p>
        {pinCount > 0 ? (
          <label className="flex cursor-pointer items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={deletePins}
              onChange={(event) => setDeletePins(event.target.checked)}
            />
            <span>{`Delete its ${pinCount} pin${pinCount === 1 ? '' : 's'}`}</span>
          </label>
        ) : null}
        {error === null ? null : (
          <p role="alert" className="text-xs text-destructive">
            {error}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={() => dialogRef.current?.close()} disabled={busy}>
            Cancel
          </Button>
          <Button onClick={() => void confirm()} disabled={busy}>
            End the session
          </Button>
        </div>
      </div>
    </dialog>
  )
}
