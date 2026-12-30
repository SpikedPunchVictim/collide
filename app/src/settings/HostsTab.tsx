// The Hosts tab of Settings (ts-0486-hk): lists `run.hosts` from both of the person's files (every board and this
// board), adds and removes hosts via `config.set`, warns about files with comments, and below the list shows
// "Sites runs have asked for" from recorded `guard.decision` events so one press adds a host with no typing.
import { type FormEvent, useCallback, useEffect, useId, useState } from 'react'
import { Callout } from '@/components/callout'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { ListState } from '../components/list-state.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import {
  COMMENT_RULE_WORDS,
  HOSTS_EXPLANATION,
  type HostsData,
  type RunHostScope,
  SCOPE_WORD,
  askedHostRows,
  hostProblem,
  hostRows,
} from './hosts-model.ts'

export interface HostsTabProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly loadingDelayMs?: number
  readonly onChanged?: () => void
}

export function HostsTab({ owner, boardId, loadingDelayMs, onChanged }: HostsTabProps) {
  const [data, setData] = useState<HostsData | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  const load = useCallback(async () => {
    setFailed(null)
    try {
      setData(await owner.rpc('config.hosts', { board: boardId }))
    } catch (failure) {
      setFailed(toOwnerError(failure).message)
    }
  }, [owner, boardId])

  useEffect(() => {
    void load()
  }, [load])

  const writeList = async (scope: RunHostScope, next: string[], okMessage: string): Promise<string | null> => {
    setBusy(true)
    setRefusal(null)
    setNotice(null)
    try {
      await owner.rpc('config.set', {
        board: scope === 'board' ? boardId : null,
        key: 'run.hosts',
        value: next,
        layer: 'user',
        secret: false,
      })
      setNotice(okMessage)
      await load()
      onChanged?.()
      return null
    } catch (failure) {
      const message = toOwnerError(failure).message
      setRefusal(message)
      return message
    } finally {
      setBusy(false)
    }
  }

  const addHost = async (typed: string, scope: RunHostScope): Promise<string | null> => {
    if (data === null) return null
    const problem = hostProblem(typed, data.git_hosts ?? [])
    if (problem !== null) {
      setRefusal(problem)
      setNotice(null)
      return problem
    }
    const host = typed.trim().toLowerCase()
    const file = data.files.find((each) => each.scope === scope)
    const current = (file?.hosts ?? []).map((each) => each.toLowerCase())
    if (current.includes(host)) {
      const already = `\`${host}\` is already allowed for ${SCOPE_WORD[scope].toLowerCase()}.`
      setRefusal(already)
      setNotice(null)
      return already
    }
    const next = [...current, host].sort()
    return writeList(
      scope,
      next,
      `Added ${host} for ${SCOPE_WORD[scope].toLowerCase()}. It holds from the next phase on.`,
    )
  }

  const removeHost = async (host: string, scope: RunHostScope): Promise<string | null> => {
    if (data === null) return null
    const lower = host.toLowerCase()
    const file = data.files.find((each) => each.scope === scope)
    const current = (file?.hosts ?? []).map((each) => each.toLowerCase())
    const next = current.filter((each) => each !== lower)
    return writeList(
      scope,
      next,
      `Removed ${lower} from ${SCOPE_WORD[scope].toLowerCase()}. It holds from the next phase on.`,
    )
  }

  if (failed !== null) {
    return (
      <div className="p-4">
        <ListState kind="error" title="The hosts could not be read." reason={failed} onRetry={() => void load()} />
      </div>
    )
  }
  if (data === null) {
    return (
      <div className="p-4">
        <ListState kind="loading" label="Loading allowed hosts" delayMs={loadingDelayMs} />
      </div>
    )
  }
  return (
    <HostsPanel
      data={data}
      nowMs={Date.now()}
      busy={busy}
      refusal={refusal}
      notice={notice}
      onAdd={addHost}
      onRemove={removeHost}
    />
  )
}

export interface HostsPanelProps {
  readonly data: HostsData
  readonly nowMs: number
  readonly busy: boolean
  readonly refusal: string | null
  readonly notice: string | null
  readonly onAdd: (host: string, scope: RunHostScope) => Promise<string | null>
  readonly onRemove: (host: string, scope: RunHostScope) => Promise<string | null>
}

export function HostsPanel({ data, nowMs, busy, refusal, notice, onAdd, onRemove }: HostsPanelProps) {
  const rows = hostRows(data)
  const asked = askedHostRows(data, nowMs)
  const commented = data.files.filter((file) => file.has_comment)
  const [typed, setTyped] = useState('')
  const [scope, setScope] = useState<RunHostScope>('board')
  const inputId = useId()
  const scopeId = useId()

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault()
    void onAdd(typed, scope).then((problem) => {
      if (problem === null) setTyped('')
    })
  }

  return (
    <div className="flex flex-col gap-6 p-4 text-sm">
      <section aria-labelledby="run-hosts-heading" className="flex flex-col gap-3">
        <div className="flex flex-col gap-1">
          <h2 id="run-hosts-heading" className="text-base font-semibold">
            Allowed hosts for every run
          </h2>
          <p className="max-w-[75ch] text-muted-foreground">
            {HOSTS_EXPLANATION} Stored in <code className="font-mono text-xs">run.hosts</code>.
          </p>
        </div>

        {commented.length === 0 ? null : (
          <Callout tone="warning" role="note" className="flex flex-col gap-1 p-3 text-xs">
            <strong>{COMMENT_RULE_WORDS}</strong>
            <ul className="list-disc pl-4">
              {commented.map((file) => (
                <li key={file.scope}>
                  {SCOPE_WORD[file.scope]}: <code className="font-mono">{file.path}</code> has a comment.
                </li>
              ))}
            </ul>
          </Callout>
        )}

        {rows.length === 0 ? (
          <p className="text-muted-foreground">
            No hosts are listed yet. Runs ask before reaching any host not listed by their pack.
          </p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left">
              <thead>
                <tr className="border-b text-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Host</th>
                  <th className="py-2 pr-4 font-medium">Applies to</th>
                  <th className="py-2 font-medium">
                    <span className="sr-only">Action</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => (
                  <tr key={`${row.scope}:${row.host}`} className="border-b align-middle">
                    <td className="py-2 pr-4">
                      <code className="font-mono">{row.host}</code>
                    </td>
                    <td className="py-2 pr-4">
                      <Badge variant={row.scope === 'global' ? 'secondary' : 'outline'}>{row.scopeWord}</Badge>
                    </td>
                    <td className="py-2 text-right">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={busy}
                        aria-label={`Remove ${row.host} (${row.scopeWord})`}
                        onClick={() => void onRemove(row.host, row.scope)}
                      >
                        Remove the host
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        <form onSubmit={handleSubmit} className="flex flex-wrap items-end gap-2">
          <div className="flex min-w-56 grow flex-col gap-1">
            <label htmlFor={inputId} className="text-xs text-muted-foreground">
              Host name
            </label>
            <Input
              id={inputId}
              placeholder="registry.npmjs.org"
              value={typed}
              disabled={busy}
              onChange={(event) => setTyped(event.target.value)}
            />
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={scopeId} className="text-xs text-muted-foreground">
              Applies to
            </label>
            <select
              id={scopeId}
              className="h-9 rounded-md border bg-background px-2 text-sm"
              value={scope}
              disabled={busy}
              onChange={(event) => setScope(event.target.value as RunHostScope)}
            >
              <option value="board">{SCOPE_WORD.board}</option>
              <option value="global">{SCOPE_WORD.global}</option>
            </select>
          </div>
          <Button type="submit" disabled={busy}>
            Add the host
          </Button>
        </form>

        {refusal === null ? null : (
          <Callout tone="error" role="alert" className="whitespace-pre-wrap p-3 text-xs">
            {refusal}
          </Callout>
        )}
        {notice === null ? null : (
          <Callout tone="info" role="status" className="p-3 text-xs">
            {notice}
          </Callout>
        )}

        <details className="text-xs text-muted-foreground">
          <summary className="cursor-pointer">Files and comment rule</summary>
          <p className="mt-2 max-w-[75ch]">{COMMENT_RULE_WORDS}</p>
          <dl className="mt-2 grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
            {data.files.map((file) => (
              <div key={file.scope} className="contents">
                <dt>{SCOPE_WORD[file.scope]}</dt>
                <dd>
                  <code className="font-mono">{file.path}</code>
                  {file.exists ? null : ' (no file yet)'}
                  {file.has_comment ? ' (has a comment)' : null}
                </dd>
              </div>
            ))}
          </dl>
        </details>
      </section>

      <section aria-labelledby="asked-hosts-heading" className="flex flex-col gap-3 border-t pt-4">
        <div className="flex flex-col gap-1">
          <h2 id="asked-hosts-heading" className="text-base font-semibold">
            Sites runs have asked for
          </h2>
          <p className="max-w-[75ch] text-muted-foreground">
            Hosts asked for by runs on this board that are not on the list above, including denied ones.
          </p>
        </div>

        {asked.length === 0 ? (
          <p className="text-muted-foreground">No other hosts have been asked for by runs on this board.</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left">
              <thead>
                <tr className="border-b text-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Host</th>
                  <th className="py-2 pr-4 font-medium">Last asked</th>
                  <th className="py-2 pr-4 font-medium">Task</th>
                  <th className="py-2 pr-4 font-medium">Answer</th>
                  <th className="py-2 font-medium">
                    <span className="sr-only">Add</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {asked.map((item) => (
                  <tr key={item.host} className="border-b align-top">
                    <td className="py-2 pr-4">
                      <code className="font-mono">{item.host}</code>
                    </td>
                    <td className="py-2 pr-4 whitespace-nowrap">{item.lastAskedWord}</td>
                    <td className="py-2 pr-4">
                      <code className="font-mono text-xs">{item.task}</code>
                    </td>
                    <td className="py-2 pr-4">{item.answerWord}</td>
                    <td className="py-2 text-right">
                      {item.git ? (
                        <p className="max-w-xs text-left text-xs text-muted-foreground">{item.gitReason}</p>
                      ) : (
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          disabled={busy}
                          aria-label={`Add ${item.host}`}
                          onClick={() => void onAdd(item.host, 'board')}
                        >
                          Add the host
                        </Button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  )
}
