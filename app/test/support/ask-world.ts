// The world for the ask box (ts-0203-xn): the filters world (a Field over seven tasks) with the settings the box reads
// to name its agent, and the three methods an ask uses. The test plays the daemon's side: it pushes the ask's events
// and the agent's tool calls (`ui_tools.request`), and reads what the window answered from `ui_tools.reply`.
import { OwnerError } from '../../src/owner/client.ts'
import { filtersWorld } from './field-world.ts'
import type { FieldWorld } from './field-world.ts'

const entry = (key: string, value: unknown) => ({ key, layer: 'default' as const, secret: false, value })

export function askWorld(): FieldWorld {
  const world = filtersWorld()
  world.owner.handle('config.get', ({ key }) => {
    if (key === 'ask.agent') return { entries: [entry('ask.agent', 'claude-haiku')] }
    if (key === 'agents.claude-haiku') {
      const kind = entry('agents.claude-haiku.kind', 'claude-code')
      return { entries: [kind, entry('agents.claude-haiku.model', 'haiku')] }
    }
    throw new OwnerError(-32602, `no setting \`${String(key)}\``)
  })
  world.owner.handle('ask.start', () => ({}))
  world.owner.handle('ask.cancel', () => ({}))
  world.owner.handle('ui_tools.reply', () => ({}))
  return world
}
