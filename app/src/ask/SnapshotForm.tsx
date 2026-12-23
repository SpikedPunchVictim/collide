// Save snapshot (ts-0204-ea; 0.11, A view and a lens are two things; `snapModal` of the board mock): a name, and what a
// snapshot keeps. The name is a file name, so what the daemon would refuse is said here, where it is typed. A name that
// is already a snapshot of the person's says it will be replaced, as Save as a view does.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { snapshotNameProblem, suggestedSnapshotName } from '../tasks/snapshots.ts'
import { countOf } from '../lib/format.ts'
import type { Lens } from '../ui/state.ts'

export interface SnapshotFormProps {
  readonly lens: Lens
  /** The agent's title of the lens, which the name starts as. */
  readonly title: string
  /** The names of the person's snapshots of the board. */
  readonly names: readonly string[]
  /** A test's own start for the name, in place of the title. */
  readonly initial?: string
  /** Writes the snapshot, replacing one of that name if asked. A refusal is the words it throws. */
  readonly onSave: (name: string, overwrite: boolean) => Promise<void>
  /** The snapshot was saved. */
  readonly onDone?: () => void
}

export function SnapshotForm({ lens, title, names, initial, onSave, onDone }: SnapshotFormProps) {
  const [typed, setTyped] = useState(initial ?? suggestedSnapshotName(title))
  const [problem, setProblem] = useState<string | null>(null)
  const refused = snapshotNameProblem(typed)
  const name = typed.trim()
  const replacing = refused === null && names.includes(name)
  const count = lens.groups.length
  const save = async () => {
    try {
      await onSave(name, replacing)
      onDone?.()
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : String(failure))
    }
  }
  return (
    <>
      <label htmlFor="ask-snapshot-name" className="text-sm font-medium">
        Name
      </label>
      <Input
        id="ask-snapshot-name"
        value={typed}
        autoComplete="off"
        onChange={(event) => {
          setTyped(event.target.value)
          setProblem(null)
        }}
      />
      <p className="text-xs text-muted-foreground">
        {`A snapshot keeps these ${countOf(count, 'group')} and the agent's reasons as they are now. ` +
          'It does not follow the tasks: a task that changes stays where the agent put it. It is yours only, kept ' +
          "in this board's data folder, and it is never a view. It lists in the view menu."}
      </p>
      {replacing ? (
        <p className="text-xs text-muted-foreground">
          {`${name} is already your snapshot. Replace it with this lens.`}
        </p>
      ) : null}
      {refused === null ? null : <p className="text-sm text-destructive">{refused}</p>}
      {problem === null ? null : (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
      <div className="flex justify-end">
        <Button size="sm" disabled={refused !== null} onClick={() => void save()}>
          {replacing ? `Replace ${name}` : 'Save snapshot'}
        </Button>
      </div>
    </>
  )
}
