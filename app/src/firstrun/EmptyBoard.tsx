// The empty board (ts-0194-qp, ts-0571-eb): shown when the board has no task. Start with a task comes first and takes
// the focus; planning is left out until planning sessions work.
import { ListState } from '../components/list-state.tsx'
import { useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Textarea } from '@/components/ui/textarea'
import type { SourceDecl } from '../tasks/types.ts'

export interface EmptyBoardProps {
  /** The board's folder. */
  readonly folder: string
  readonly sources: readonly SourceDecl[]
  /**
   * The folder's own `origin` is on GitHub, nothing else names repos, and `gh` is signed out, which the github source
   * says quietly (`stale_sources`): its issues are not here yet, and why.
   */
  readonly githubSignedOut?: boolean
  /** The `owner/name` of that origin, as the board's summary names it. Absent from an older daemon: the line says "this
   * folder's GitHub origin" then. */
  readonly githubOrigin?: string
  /** Makes a scratch task of the words. Resolves with the daemon's words when it did not. */
  readonly onScratch: (prompt: string) => Promise<string | null>
  readonly onAddPack: () => void
}

export function EmptyBoard({
  folder,
  sources,
  githubSignedOut = false,
  githubOrigin,
  onScratch,
  onAddPack,
}: EmptyBoardProps) {
  const taskId = useId()
  const taskInput = useRef<HTMLTextAreaElement>(null)
  const [task, setTask] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    taskInput.current?.focus()
  }, [])
  const add = async () => {
    setBusy(true)
    setProblem(null)
    try {
      const failed = await onScratch(task.trim())
      if (failed === null) setTask('')
      else setProblem(failed)
    } finally {
      setBusy(false)
    }
  }
  return (
    <Card aria-label="Empty board" className="mx-auto w-full max-w-3xl px-6">
      <h1 className="text-center text-xl font-semibold">Nothing on this board yet</h1>
      <p className="text-center text-muted-foreground">
        Collide opened <b>{folder}</b> with the built-in packs. Add a first task, or bring in the tasks you already
        keep somewhere else.
      </p>
      {githubSignedOut ? (
        <p className="text-center text-sm text-muted-foreground">
          {`The issues of ${githubOrigin ?? "this folder's GitHub origin"} show here once `}
          <code>gh</code> is signed in.
        </p>
      ) : null}
      <section aria-label="Start with a task" className="flex flex-col gap-2 rounded-lg border border-primary/40 p-4">
        <b>Start with a task</b>
        <label htmlFor={taskId} className="text-sm text-muted-foreground">
          What needs doing? A scratch task stays on your machine until you share it.
        </label>
        <Textarea
          ref={taskInput}
          id={taskId}
          value={task}
          onChange={(event) => setTask(event.target.value)}
          placeholder="For example: the sign-in page forgets where you were going"
        />
        {problem === null ? null : (
          <p role="alert" className="whitespace-pre-wrap text-destructive">
            {problem}
          </p>
        )}
        <div>
          <Button disabled={busy || task.trim() === ''} onClick={() => void add()}>
            Add as a scratch task
          </Button>
        </div>
      </section>
      <div className="grid gap-3 sm:grid-cols-2">
        <section aria-label="Sources Collide found" className="flex flex-col gap-1 rounded-lg bg-muted p-3">
          <b>Sources Collide found</b>
          {sources.length === 0 ? (
            <ListState kind="loading" label="Loading the sources" />
          ) : (
            <ul className="text-sm">
              {sources.map((source) => (
                <li key={source.name}>
                  {source.name}
                  {source.pack == null ? null : <span className="text-muted-foreground">{` · ${source.pack}`}</span>}
                </li>
              ))}
            </ul>
          )}
        </section>
        <section aria-label="Add a pack" className="flex flex-col items-start gap-2 rounded-lg bg-muted p-3">
          <b>Add a pack</b>
          <span className="text-sm text-muted-foreground">
            A pack brings tasks from another place, or a workflow.
          </span>
          <Button variant="outline" size="sm" onClick={onAddPack}>
            Add a pack…
          </Button>
        </section>
      </div>
    </Card>
  )
}
