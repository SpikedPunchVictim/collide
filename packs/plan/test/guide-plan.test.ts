import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { connect, fixture } from './helpers.ts'

/**
 * The ops of `collide task <id>` that are about running work, not planning it. `reopen` needs no line: it is
 * `setStatus`. `reject` is named in the line of `defer`.
 */
const NOT_IN_GUIDE = ['claim', 'unclaim', 'wait', 'move', 'fold', 'reid', 'reject', 'addNote']

/** The table that `collide guide plan` prints, which is in the host's source. */
const table = (): string => {
  const source = readFileSync(join(import.meta.dirname, '../../../host/src/plan_session.rs'), 'utf8')
  const found = /PLAN_CLI_COMMANDS[^=]*= \[([\s\S]*?)\n\];/.exec(source)
  if (found === null) throw new Error('PLAN_CLI_COMMANDS was not found in plan_session.rs')
  return found[1]!
}

test('every planning op the plan source declares is in `collide guide plan`', async () => {
  const client = connect()
  const reply = await client.request('initialize', { config: {}, root: fixture('basic') })
  const { ops, kinds } = reply.result as { ops: { name: string }[]; kinds: { ops?: { name: string }[] }[] }
  const declared = [...ops, ...kinds.flatMap((kind) => kind.ops ?? [])].map((op) => op.name)
  expect(declared).toContain('addFeature')

  const guide = table()
  // `create` is a word before the title; every other op is a word after the item's id.
  const listed = (op: string) =>
    op === 'create' ? guide.includes('collide task create ') : new RegExp(`collide task (<\\w+> )?${op}[ "]`).test(guide)
  expect([...new Set(declared)].filter((op) => !NOT_IN_GUIDE.includes(op) && !listed(op))).toEqual([])
})
