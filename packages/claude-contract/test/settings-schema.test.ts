import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { Ajv } from 'ajv'
import { expect, test } from 'vitest'

// The adapter's generated settings.json against Claude's published schema, offline (ts-0068-wx). The Rust test
// `settings_golden` keeps the golden file equal to what the adapter generates; this test validates every golden file.
const fixtures = fileURLToPath(new URL('../../../host/tests/adapters/claude/fixtures/', import.meta.url))
const read = (name: string): unknown => JSON.parse(readFileSync(`${fixtures}${name}`, 'utf8'))

// The schema is draft-07 and names formats and keywords of its own; none of them is needed to accept or refuse a shape.
const validator = () => new Ajv({ strict: false, allErrors: true, validateFormats: false }).compile(read('claude-code-settings.schema.json') as object)

// One golden file per guard mode (ts-0249-zx), and the same for Linux, whose sandbox is told more.
const modes = ['contained', 'ask-everything', 'contained.linux', 'ask-everything.linux']
test.each(modes)('the generated settings.json in %s mode is valid against the published schema', (mode) => {
  const validate = validator()
  const valid = validate(read(`generated-settings.${mode}.golden.json`))
  expect(validate.errors).toBeNull()
  expect(valid).toBe(true)
})

test('a settings file the schema refuses is refused, so the check can fail', () => {
  const validate = validator()
  expect(validate({ autoMemoryEnabled: 'no' })).toBe(false)
  expect(validate({ hooks: { SessionStart: [{ hooks: [{ type: 'command', command: 5 }] }] } })).toBe(false)
  const badHook = { type: 'command', command: 'x', onFailure: 'ignore' }
  expect(validate({ hooks: { PreToolUse: [{ hooks: [badHook] }] } })).toBe(false)
  expect(validate({ sandbox: { enabled: 'yes' } })).toBe(false)
})
