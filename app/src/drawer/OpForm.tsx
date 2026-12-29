import { useId, useState } from 'react'
import type { FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Textarea } from '@/components/ui/textarea'
import { argsOf, fieldsOf, type Field } from './ops.ts'
import type { OpDecl } from './types.ts'

export interface OpFormProps {
  readonly op: OpDecl
  /** Sends the args. It gives what to say when nothing was applied, and null when it was. */
  readonly onSubmit: (args: Record<string, unknown>) => Promise<string | null>
}

export function OpForm({ op, onSubmit }: OpFormProps) {
  const fields = fieldsOf(op)
  const [typed, setTyped] = useState<Record<string, string>>({})
  const [said, setSaid] = useState<string | null>(null)
  const [sending, setSending] = useState(false)
  const id = useId()
  const submit = async (event: FormEvent) => {
    event.preventDefault()
    const made = argsOf(fields, typed)
    if ('error' in made) return setSaid(made.error)
    setSending(true)
    setSaid(await onSubmit(made.args))
    setSending(false)
  }
  return (
    <form aria-label={op.name} onSubmit={(event) => void submit(event)} className="flex flex-col gap-2">
      {fields.map((field) => (
        <div key={field.name} className="flex flex-col gap-1">
          <label htmlFor={`${id}-${field.name}`} className="text-sm font-medium">
            {field.required ? field.name : `${field.name} (optional)`}
          </label>
          <Control
            id={`${id}-${field.name}`}
            field={field}
            value={typed[field.name] ?? ''}
            onChange={(value) => setTyped((before) => ({ ...before, [field.name]: value }))}
          />
          {field.description === null ? null : (
            <p className="text-xs text-muted-foreground">{field.description}</p>
          )}
        </div>
      ))}
      {said === null ? null : (
        <p role="alert" className="text-sm break-words">
          {said}
        </p>
      )}
      <div>
        <Button type="submit" size="sm" disabled={sending}>
          {`Apply ${op.name}`}
        </Button>
      </div>
    </form>
  )
}

interface ControlProps {
  readonly id: string
  readonly field: Field
  readonly value: string
  readonly onChange: (value: string) => void
}

function Control({ id, field, value, onChange }: ControlProps) {
  if (field.type === 'choice' || field.type === 'boolean') {
    const options = field.type === 'boolean' ? ['true', 'false'] : field.options
    return (
      <NativeSelect id={id} value={value} onChange={(event) => onChange(event.target.value)}>
        <option value="">Choose…</option>
        {options.map((option) => (
          <option key={option} value={option}>
            {option}
          </option>
        ))}
      </NativeSelect>
    )
  }
  if (field.type === 'number' || field.type === 'integer') {
    return <Input id={id} inputMode="decimal" value={value} onChange={(event) => onChange(event.target.value)} />
  }
  return (
    <Textarea
      id={id}
      rows={field.type === 'text' ? 1 : 3}
      placeholder={field.type === 'list' ? 'One a line' : field.type === 'json' ? 'JSON' : undefined}
      value={value}
      onChange={(event) => onChange(event.target.value)}
    />
  )
}
