// The window that adds an agent (ts-0210-mz; the mock's `addAgentModal`): an ACP agent Collide starts and talks to,
// or a client the person runs. It goes into the person's own settings through `config.set`, whole, so an ACP entry
// has its command from the first write. The daemon's refusal stays in the window in its words. It is the browser's
// own `<dialog>`, as `SecretWindow` is.
import { type FormEvent, useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { WINDOW } from '../frame/LocateWindow.tsx'
import type { NewAgent } from './agents-controller.ts'
import { linesOf } from './agents-model.ts'

export interface AddAgentWindowProps {
  /** Adds the entry. Gives the daemon's words when it was refused, or null when it was added. */
  readonly onAdd: (agent: NewAgent) => Promise<string | null>
  /** The window has closed: by Cancel, by Escape, or once the entry was added. */
  readonly onClosed: () => void
}

export function AddAgentWindow({ onAdd, onClosed }: AddAgentWindowProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const nameId = useId()
  const commandId = useId()
  const argsId = useId()
  const [kind, setKind] = useState<'acp' | 'external'>('acp')
  const [name, setName] = useState('')
  const [command, setCommand] = useState('')
  const [args, setArgs] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    const element = dialog.current
    if (element !== null && !element.open) element.showModal()
  }, [])
  const shut = () => dialog.current?.close()
  const submit = async (event: FormEvent) => {
    event.preventDefault()
    setBusy(true)
    setProblem(null)
    try {
      const refused = await onAdd({ kind, id: name, command, args: linesOf(args) })
      if (refused === null) shut()
      else setProblem(refused)
    } finally {
      setBusy(false)
    }
  }
  return (
    <dialog ref={dialog} aria-labelledby={titleId} onClose={onClosed} className={WINDOW}>
      <form onSubmit={submit} className="flex flex-col gap-3">
        <h2 id={titleId} className="text-base font-semibold">
          Add an agent
        </h2>
        <fieldset className="flex flex-col gap-1">
          <legend className="sr-only">What kind of agent</legend>
          <label className="flex items-start gap-2">
            <input type="radio" name="kind" checked={kind === 'acp'} onChange={() => setKind('acp')} />
            <span>
              <b>ACP agent</b>
              <span className="block text-muted-foreground">Collide starts it and talks to it over ACP.</span>
            </span>
          </label>
          <label className="flex items-start gap-2">
            <input type="radio" name="kind" checked={kind === 'external'} onChange={() => setKind('external')} />
            <span>
              <b>A client you run</b>
              <span className="block text-muted-foreground">Collide starts nothing; it calls the endpoint.</span>
            </span>
          </label>
        </fieldset>
        <label htmlFor={nameId}>Name</label>
        <Input id={nameId} value={name} autoComplete="off" onChange={(event) => setName(event.target.value)} />
        {kind === 'acp' ? (
          <>
            <label htmlFor={commandId}>Command</label>
            <Input
              id={commandId}
              value={command}
              autoComplete="off"
              placeholder="opencode"
              onChange={(event) => setCommand(event.target.value)}
            />
            <label htmlFor={argsId}>Arguments, one on each line</label>
            <Textarea
              id={argsId}
              value={args}
              rows={2}
              placeholder="acp"
              onChange={(event) => setArgs(event.target.value)}
            />
            <p className="text-muted-foreground">
              It may read this board&apos;s folder, with the tools read and search. It goes into your own settings
              file, never this repo&apos;s: a command in a committed file would run on a teammate&apos;s Mac.
            </p>
          </>
        ) : (
          <p className="text-muted-foreground">It goes into your own settings file, never this repo&apos;s.</p>
        )}
        {problem === null ? null : (
          <p role="alert" className="whitespace-pre-wrap text-destructive">
            {problem}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={shut}>
            Cancel
          </Button>
          <Button type="submit" disabled={busy}>
            Add the agent
          </Button>
        </div>
      </form>
    </dialog>
  )
}
