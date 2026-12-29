// A source's declared ops as forms (ts-0387-wu; 0.11, Task drawer): the fields of an op's JSON Schema, and the `args`
// made of what was typed. The provider checks the rest (lengths, patterns, `oneOf`) and says what it refuses.
import type { OpDecl } from './types.ts'

/** `list` is one string a line. `json` is any shape with no control of its own. */
export type FieldType = 'choice' | 'text' | 'number' | 'integer' | 'boolean' | 'list' | 'json'

export interface Field {
  readonly name: string
  readonly type: FieldType
  readonly required: boolean
  readonly options: readonly string[]
  readonly description: string | null
  /** A required string whose schema takes `""` is sent empty, not reported as missing. */
  readonly mayBeEmpty: boolean
}

type Schema = Readonly<Record<string, unknown>>

const object = (value: unknown): Schema =>
  typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Schema) : {}

const typeOf = (schema: Schema): FieldType => {
  if (Array.isArray(schema.enum)) return 'choice'
  if (schema.type === 'string') return 'text'
  if (schema.type === 'number' || schema.type === 'integer' || schema.type === 'boolean') return schema.type
  if (schema.type === 'array' && object(schema.items).type === 'string') return 'list'
  return 'json'
}

/** The fields of an op, the required ones first, each group in the schema's order. */
export function fieldsOf(op: OpDecl): Field[] {
  const schema = object(op.args)
  const required = Array.isArray(schema.required) ? schema.required : []
  const fields = Object.entries(object(schema.properties)).map(([name, value]): Field => {
    const property = object(value)
    return {
      name,
      type: typeOf(property),
      required: required.includes(name),
      options: Array.isArray(property.enum) ? property.enum.map(String) : [],
      description: typeof property.description === 'string' ? property.description : null,
      mayBeEmpty:
        required.includes(name) && property.type === 'string' && !Array.isArray(property.enum) && !property.minLength,
    }
  })
  return [...fields.filter((field) => field.required), ...fields.filter((field) => !field.required)]
}

function valueOf(field: Field, text: string): unknown {
  switch (field.type) {
    case 'number':
    case 'integer': {
      const number = Number(text)
      if (!Number.isFinite(number) || (field.type === 'integer' && !Number.isInteger(number))) {
        throw new Error(`${field.name} takes ${field.type === 'integer' ? 'a whole number' : 'a number'}.`)
      }
      return number
    }
    case 'boolean':
      return text === 'true'
    case 'list':
      return text.split('\n').filter((line) => line.trim() !== '')
    case 'json':
      try {
        return JSON.parse(text) as unknown
      } catch {
        throw new Error(`${field.name} takes JSON.`)
      }
    default:
      return text
  }
}

/** The `args` of what was typed, or why it cannot be sent. A field left empty is left out. */
export function argsOf(
  fields: readonly Field[],
  typed: Readonly<Record<string, string>>,
): { readonly args: Record<string, unknown> } | { readonly error: string } {
  const args: Record<string, unknown> = {}
  for (const field of fields) {
    const text = typed[field.name] ?? ''
    if (text.trim() === '') {
      if (field.mayBeEmpty) args[field.name] = ''
      else if (field.required) return { error: `${field.name} is required.` }
      continue
    }
    try {
      args[field.name] = valueOf(field, text)
    } catch (failure) {
      return { error: (failure as Error).message }
    }
  }
  return { args }
}

/** Ops that are sent with no item: they make one, or act on the whole source. */
export const takesNoItem = (op: string) => op === 'create' || op === 'renameSection'

/** Ops that are sent with no version of the item. */
export const takesNoVersion = (op: string) => takesNoItem(op) || op === 'reid'
