// The world for the ask box (ts-0203-xn): the filters world (a Tasks page over seven tasks) with the settings the box
// reads to name its agent, and the three methods an ask uses. The test plays the daemon's side: it pushes the ask's
// events and the agent's tool calls (`ui_tools.request`), and reads what the window answered from `ui_tools.reply`.
import { OwnerError } from '../../src/owner/client.ts'
import { filtersWorld } from './tasks-world.ts'
import type { TasksWorld } from './tasks-world.ts'

const entry = (key: string, value: unknown) => ({ key, layer: 'default' as const, secret: false, value })

/** The probe the agent's last test found, and the date the person acknowledged it, if they did. */
export interface Confinement {
  readonly probe: 'green' | 'red' | 'not tested'
  readonly acknowledgedOn?: string
}

export function askWorld(confinement: Confinement = { probe: 'not tested' }): TasksWorld {
  return withAsk(filtersWorld(), confinement)
}

/** A world that can be asked: the settings the box reads and the three methods an ask uses. */
export function withAsk(world: TasksWorld, confinement: Confinement = { probe: 'not tested' }): TasksWorld {
  world.owner.handle('config.get', ({ key }) => {
    if (key === 'ask.agent') return { entries: [entry('ask.agent', 'claude-haiku')] }
    if (key === 'agents.claude-haiku') {
      const kind = entry('agents.claude-haiku.kind', 'claude-code')
      const entries = [kind, entry('agents.claude-haiku.model', 'haiku')]
      if (confinement.acknowledgedOn !== undefined) {
        entries.push(entry('agents.claude-haiku.acknowledged_unconfined', confinement.acknowledgedOn))
      }
      return { entries }
    }
    throw new OwnerError(-32602, `no setting \`${String(key)}\``)
  })
  world.owner.handle('ask.usage', () => ({
    agents: [
      {
        agent: 'claude-haiku',
        asks_this_week: 0,
        asks: 'always',
        spend_quality: 'unreported',
        test: { probe: confinement.probe },
      },
    ],
  }))
  world.owner.handle('ask.start', () => ({}))
  world.owner.handle('ask.cancel', () => ({}))
  world.owner.handle('ui_tools.reply', () => ({}))
  return world
}

/** The same board, whose agent's last test was red and was acknowledged on 2026-11-28. */
export const askRedWorld = (): TasksWorld => askWorld({ probe: 'red', acknowledgedOn: '2026-11-28' })

/** The same board, whose agent's last test was red and which nobody acknowledged: the box refuses its asks. */
export const askUnacknowledgedWorld = (): TasksWorld => askWorld({ probe: 'red' })
