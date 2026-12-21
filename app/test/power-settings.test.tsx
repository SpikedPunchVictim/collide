// Run-bound Stay Awake settings (ts-0337-aw): off by default, the floor's bounds, and the tab inside Settings.
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { OwnerClient } from '../src/owner/index.ts'
import { valueText, nameOf } from '../src/settings/model.ts'
import { PowerTab, floorProblem, powerPrefs } from '../src/settings/PowerTab.tsx'
import { SettingsPage } from '../src/settings/SettingsPage.tsx'
import type { Listing } from '../src/settings/model.ts'

const listing = (entries: Listing['entries']): Listing => ({ entries }) as Listing
const entry = (key: string, value: unknown) =>
  ({ key, value, layer: value === undefined ? 'default' : 'user', secret: false }) as Listing['entries'][number]

describe('the Power tab (Stay awake)', () => {
  test('is off with a 10% floor when no layer sets either key', () => {
    expect(powerPrefs(listing([]))).toEqual({ stayAwake: false, batteryFloorPct: 10 })
    expect(
      powerPrefs(listing([entry('power.stay_awake', true), entry('power.battery_floor_pct', 25)])),
    ).toEqual({ stayAwake: true, batteryFloorPct: 25 })
  })

  test('takes a floor from 10 to 100 only', () => {
    expect(floorProblem('10')).toBeNull()
    expect(floorProblem(' 55 ')).toBeNull()
    expect(floorProblem('100')).toBeNull()
    expect(floorProblem('9')).not.toBeNull()
    expect(floorProblem('101')).not.toBeNull()
    expect(floorProblem('12.5')).not.toBeNull()
    expect(floorProblem('')).not.toBeNull()
  })

  test('draws an unchecked toggle and says it is off by default', () => {
    const html = renderToString(<PowerTab listing={listing([])} onSet={async () => null} />)
    expect(html).toContain('Keep this machine awake while runs are live')
    expect(html).toContain('Off by default')
    expect(html).not.toMatch(/type="checkbox"[^>]*checked/)
    expect(html).toContain('Save floor')
  })

  test('draws a checked toggle when the person turned it on', () => {
    const html = renderToString(
      <PowerTab listing={listing([entry('power.stay_awake', true)])} onSet={async () => null} />,
    )
    expect(html).toMatch(/type="checkbox"[^>]*checked/)
  })

  test('is a tab of the Settings page, and the General table names both keys', () => {
    const owner = { rpc: () => new Promise(() => {}) } as unknown as OwnerClient
    const page = renderToString(
      <SettingsPage owner={owner} boardId="b-1" boardName="collide" sources={[]} onBack={() => {}} />,
    )
    expect(page).toContain('Power')
    expect(nameOf('power.stay_awake')).toBe('Keep the machine awake while runs are live')
    expect(valueText('power.stay_awake', false)).toBe('Off')
    expect(valueText('power.battery_floor_pct', 10)).toBe('10%')
  })
})
