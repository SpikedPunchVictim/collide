// The drawer's operations and Record (ts-0387-wu; 0.11, Task drawer; 0.4, Committing). A source that declares no op
// shows no button. Record names the files it commits, and says why it waits while the root is busy.
import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { toOwnerError, type OwnerClient } from '../owner/client.ts'
import { OpForm } from './OpForm.tsx'
import { takesNoItem, takesNoVersion } from './ops.ts'
import type { OpDecl } from './types.ts'
import type { TaskApplyResultOutput, TaskUnrecordedResultOutput } from '../owner/generated.ts'

export interface OperationsProps {
  readonly owner: OwnerClient
  readonly boardId: string
  /** The task shown, as `source:id`. */
  readonly taskKey: string
  /** The ops of the task's kind, from `task.get`. */
  readonly ops: readonly OpDecl[]
  /** The `create` op of the task's source, when it declares one. */
  readonly create: OpDecl | null
  /** Changes when the board was read again. */
  readonly stamp: number | null
  readonly onOpenTask: (key: string) => void
  readonly onDone?: () => void
}

/** What to say for an answer that applied nothing, or null. */
export function saidOf({ result, queued, confirmation }: TaskApplyResultOutput): string | null {
  if (result?.outcome === 'ok') return null
  if (result?.outcome === 'refused') return result.message
  if (result?.outcome === 'conflict') return 'This task changed. Try again.'
  if (queued != null) return `Waiting: ${queued.reason}`
  return confirmation?.reason ?? 'Nothing was applied.'
}

export function Operations({ owner, boardId, taskKey, ops, create, stamp, onOpenTask, onDone }: OperationsProps) {
  const [open, setOpen] = useState<string | null>(null)
  const [applied, setApplied] = useState(0)
  const all = [...ops.filter((op) => op.name !== 'create'), ...(create === null ? [] : [create])]
  const chosen = all.find((op) => op.name === open)
  const source = taskKey.slice(0, taskKey.indexOf(':'))

  const submit = async (op: OpDecl, args: Record<string, unknown>): Promise<string | null> => {
    try {
      const version = takesNoVersion(op.name)
        ? null
        : (await owner.rpc('task.get', { board: boardId, id: taskKey })).task?.version
      const answer = await owner.rpc('task.apply', {
        board: boardId,
        ...(takesNoItem(op.name) ? { source } : {}),
        apply: {
          op: op.name,
          ...(takesNoItem(op.name) ? {} : { id: taskKey }),
          ...(version ? { version } : {}),
          args,
        },
      })
      const said = saidOf(answer)
      if (said !== null) return said
      setOpen(null)
      setApplied((count) => count + 1)
      onDone?.()
      if (answer.result?.outcome === 'ok' && (op.name === 'create' || op.name === 'reid')) {
        onOpenTask(answer.result.task.key)
      }
      return null
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }

  return (
    <div className="flex flex-col gap-2 px-4 py-3">
      {all.length === 0 ? null : (
        <div role="group" aria-label="Operations" className="flex flex-wrap gap-2">
          {all.map((op) => (
            <Button
              key={op.name}
              variant="outline"
              size="sm"
              aria-expanded={open === op.name}
              onClick={() => setOpen(open === op.name ? null : op.name)}
            >
              {op.name}
            </Button>
          ))}
        </div>
      )}
      {chosen === undefined ? null : (
        <OpForm key={`${taskKey}|${chosen.name}`} op={chosen} onSubmit={(args) => submit(chosen, args)} />
      )}
      <Record owner={owner} boardId={boardId} read={`${stamp}|${applied}`} />
    </div>
  )
}

function Record({ owner, boardId, read }: { owner: OwnerClient; boardId: string; read: string }) {
  const [waiting, setWaiting] = useState<TaskUnrecordedResultOutput | null>(null)
  const [said, setSaid] = useState<string | null>(null)
  const [again, setAgain] = useState(0)
  const [recording, setRecording] = useState(false)
  useEffect(() => {
    let current = true
    owner.rpc('task.unrecorded', { board: boardId }).then(
      (got) => current && setWaiting(got),
      (failure) => current && setSaid(toOwnerError(failure).message),
    )
    return () => {
      current = false
    }
  }, [owner, boardId, read, again])
  const record = async (files: string[]) => {
    setRecording(true)
    setSaid(null)
    try {
      const { commit } = await owner.rpc('task.record', { board: boardId, files })
      setSaid(`Recorded in ${commit}.`)
    } catch (failure) {
      setSaid(toOwnerError(failure).message)
    }
    setRecording(false)
    setAgain((count) => count + 1)
  }
  return <RecordView waiting={waiting} said={said} recording={recording} onRecord={record} onCheck={() => setAgain((n) => n + 1)} />
}

export interface RecordViewProps {
  readonly waiting: TaskUnrecordedResultOutput | null
  readonly said: string | null
  readonly recording: boolean
  readonly onRecord: (files: string[]) => void
  readonly onCheck: () => void
}

export function RecordView({ waiting, said, recording, onRecord, onCheck }: RecordViewProps) {
  const files = waiting?.files ?? []
  return (
    <>
      {files.length === 0 ? null : (
        <section aria-label="Unrecorded edits" className="flex flex-col gap-1">
          <p className="text-sm font-medium">Unrecorded edits</p>
          <ul className="text-sm break-all">
            {files.map((file) => (
              <li key={file}>{file}</li>
            ))}
          </ul>
          {waiting?.waits == null ? null : <p className="text-sm">{waiting.waits}</p>}
          <div className="flex gap-2">
            <Button size="sm" disabled={recording || waiting?.waits != null} onClick={() => onRecord(files)}>
              Record
            </Button>
            {waiting?.waits == null ? null : (
              <Button variant="ghost" size="sm" onClick={onCheck}>
                Check again
              </Button>
            )}
          </div>
        </section>
      )}
      {said === null ? null : (
        <p role="status" className="text-sm break-words">
          {said}
        </p>
      )}
    </>
  )
}
