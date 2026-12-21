// Run-bound Stay Awake (ts-0337-aw): an opt-in toggle, off by default, that keeps this machine from idle sleep while
// one or more Collide runs are live, and the battery floor under which it lets the machine sleep again on battery
// power. Both are the person's own settings (`power.stay_awake` and `power.battery_floor_pct`, user layer), read from
// `config.get` and written with `config.set` as they change; the daemon picks them up within a couple of seconds.
import { useId, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import type { Listing } from './model.ts'

export const STAY_AWAKE_KEY = 'power.stay_awake'
export const BATTERY_FLOOR_KEY = 'power.battery_floor_pct'
/** The lowest floor the daemon accepts: under 10% the machine is always left to sleep. */
export const MIN_BATTERY_FLOOR = 10

export interface PowerPrefs {
  readonly stayAwake: boolean
  readonly batteryFloorPct: number
}

/** The two settings as `config.get` lists them, with their defaults (off, 10%) when no layer sets them. */
export function powerPrefs(listing: Listing): PowerPrefs {
  const value = (key: string): unknown => listing.entries.find((entry) => entry.key === key)?.value
  const awake = value(STAY_AWAKE_KEY)
  const floor = value(BATTERY_FLOOR_KEY)
  return {
    stayAwake: awake === true,
    batteryFloorPct: typeof floor === 'number' ? floor : MIN_BATTERY_FLOOR,
  }
}

/** What is wrong with a typed floor, or null when it is a whole number from 10 to 100. */
export function floorProblem(typed: string): string | null {
  const trimmed = typed.trim()
  if (!/^\d+$/.test(trimmed)) return 'Enter a whole number of percent.'
  const pct = Number(trimmed)
  if (pct < MIN_BATTERY_FLOOR) return `The floor is ${MIN_BATTERY_FLOOR}% at least.`
  if (pct > 100) return 'The floor is 100% at most.'
  return null
}

export interface PowerTabProps {
  readonly listing: Listing
  /** One `config.set` of the user's layer: the daemon's words when it refused, or null. */
  readonly onSet: (key: string, value: unknown) => Promise<string | null>
}

export function PowerTab({ listing, onSet }: PowerTabProps) {
  const current = powerPrefs(listing)
  const [stayAwake, setStayAwake] = useState(current.stayAwake)
  const [floor, setFloor] = useState(String(current.batteryFloorPct))
  const [note, setNote] = useState<string | null>(null)
  const [refused, setRefused] = useState<string | null>(null)
  const floorId = useId()
  const problem = floorProblem(floor)

  const save = async (key: string, value: unknown) => {
    const answer = await onSet(key, value)
    setRefused(answer)
    setNote(answer === null ? 'Saved.' : null)
    return answer
  }

  return (
    <div className="flex flex-col gap-4 p-4 text-sm">
      <div className="flex flex-col gap-1">
        <h2 className="text-base font-semibold">Stay awake</h2>
        <p className="max-w-[75ch] text-muted-foreground">
          Off by default. When on, Collide keeps this machine from idle sleep only while one or more runs are live, in
          short leases that end on their own, and lets it sleep as soon as the last run ends or Collide stops. The
          display may still sleep. macOS today; Linux and Windows later.
        </p>
      </div>

      <label className="flex items-center gap-2.5 rounded-md border p-3 font-medium">
        <input
          type="checkbox"
          checked={stayAwake}
          onChange={(e) => {
            const next = e.target.checked
            setStayAwake(next)
            void save(STAY_AWAKE_KEY, next).then((answer) => {
              if (answer !== null) setStayAwake(!next)
            })
          }}
        />
        <span>Keep this machine awake while runs are live</span>
      </label>

      <div className={stayAwake ? 'flex flex-col gap-1' : 'flex flex-col gap-1 opacity-50'}>
        <label htmlFor={floorId} className="text-xs text-muted-foreground">
          On battery power, stop keeping it awake under this charge (%). It starts again 3% above it.
        </label>
        <div className="flex items-center gap-2">
          <Input
            id={floorId}
            inputMode="numeric"
            className="w-24"
            disabled={!stayAwake}
            value={floor}
            onChange={(e) => setFloor(e.target.value)}
          />
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={!stayAwake || problem !== null}
            onClick={() => void save(BATTERY_FLOOR_KEY, Number(floor.trim()))}
          >
            Save floor
          </Button>
        </div>
        {problem === null ? null : (
          <p role="alert" className="text-xs text-destructive">
            {problem}
          </p>
        )}
      </div>

      {refused === null ? null : (
        <p role="alert" className="whitespace-pre-wrap text-xs text-destructive">
          {refused}
        </p>
      )}
      {note === null ? null : <p className="text-xs text-muted-foreground">{note}</p>}
    </div>
  )
}
