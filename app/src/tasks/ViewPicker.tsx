// The view picker of the trail (ts-0181-ft; note 1; 0.11, the Tasks page): the whole board first, then the board's
// views, the built-in ones before the rest, each named. The views a pack brings are in groups of their own, the plan
// pack's first (ts-0283-ej; note 97). Choosing one only changes which view the Tasks page shows.
import { ListState } from '../components/list-state.tsx'
import { Fragment, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip'
import { type Filters, NO_FILTERS, headingOf } from '../filters/model.ts'
import type { ViewInput } from '../owner/generated.ts'
import { viewTitle } from './model.ts'
import { type SnapshotEntry, snapshotLine } from './snapshots.ts'
import type { ViewEntry } from './types.ts'

/** What the whole board is called: no view, every task. */
export const ALL_TASKS = 'All tasks'

export interface ViewPickerProps {
  readonly boardName: string
  readonly views: readonly ViewEntry[]
  /** The selected view's name, or null for the whole board. */
  readonly view: string | null
  /** The Tasks page's filters: the button says how many are on top of the view. Left out, it names only the view. */
  readonly filters?: Filters
  readonly onChoose: (view: string | null) => void
  /** The board's line has a Collide folder, so a personal view has Share with team. */
  readonly shared?: boolean
  /** Writes the view to the repo's Collide folder and gives the file. A refusal is the words it throws. */
  readonly onShare?: (view: ViewInput) => Promise<string>
  /** The menu was opened: the views are read again, as a shared view is listed once it is committed. */
  readonly onOpen?: () => void
  /** The person's snapshots of the board, newest first (ts-0204-ea). None, or left out, lists no section. */
  readonly snapshots?: readonly SnapshotEntry[]
  /** The files of the snapshots folder that could not be read as one, in the daemon's words. */
  readonly snapshotProblems?: readonly string[]
  /** Why the snapshots could not be listed, or null. */
  readonly snapshotWhy?: string | null
  /** Draws the snapshot's lens again on the Tasks page. */
  readonly onOpenSnapshot?: (name: string) => void
  /** Deletes a snapshot. A refusal is the words it throws. */
  readonly onDeleteSnapshot?: (name: string) => Promise<void>
}

/** The pack whose views come first among the packs' (its manifest is `packs/plan/pack.yaml`). */
const PLAN_PACK = 'collide/plan'

/**
 * A view's rule in words, for the tooltip of a pack view: its `where` text, alone when it is all there is, otherwise
 * each part named (`over`, `where`, `filter`). A rule of several lines is on one.
 */
export function ruleOf(view: ViewEntry['view']): string {
  const one = (text: string | null | undefined) => (text ?? '').replace(/\s+/g, ' ').trim()
  const parts = [
    ['over', one(view.over)],
    ['where', one(view.where)],
    ['filter', one(view.filter)],
  ].filter(([, text]) => text !== '')
  if (parts.length === 1 && parts[0]![0] === 'where') return parts[0]![1]!
  return parts.map(([name, text]) => `${name}: ${text}`).join(' · ')
}

/** One pack's views, under the heading that says where they come from. */
interface PackGroup {
  readonly heading: string
  readonly entries: readonly ViewEntry[]
}

/** The views that come from a pack, a group for each pack: the plan pack's first, the others by name. */
export function packGroupsOf(rows: readonly ViewEntry[]): PackGroup[] {
  const byPack = new Map<string, ViewEntry[]>()
  for (const entry of rows) {
    if (entry.source.type !== 'pack') continue
    byPack.set(entry.source.pack, [...(byPack.get(entry.source.pack) ?? []), entry])
  }
  const planFirst = (pack: string) => (pack === PLAN_PACK ? 0 : 1)
  const packs = [...byPack.keys()].sort((a, b) => planFirst(a) - planFirst(b) || a.localeCompare(b))
  return packs.map((pack) => ({
    heading: pack === PLAN_PACK ? 'From the plan pack' : `From the ${pack} pack`,
    entries: byPack.get(pack) ?? [],
  }))
}

/** Where a view is kept, in a few words. */
export function viewSource(entry: ViewEntry): string {
  switch (entry.source.type) {
    case 'builtin':
      return 'built in'
    case 'pack':
      return `from ${entry.source.pack}`
    case 'personal':
      return 'yours'
    case 'repo':
      return 'in this repo'
  }
}

/**
 * The rows the picker lists. After a personal view is shared, the daemon still uses the personal one and lists the repo
 * one of the same name with an error that says so. When the two say the same, they are one row: the repo view, with
 * the counts and error of the one the daemon uses. When they differ both stay, since they are not the same view.
 */
export function rowsOf(views: readonly ViewEntry[]): ViewEntry[] {
  const same = (a: ViewEntry, b: ViewEntry) =>
    a.view.name === b.view.name && JSON.stringify(a.view) === JSON.stringify(b.view)
  const shared = (personal: ViewEntry) =>
    views.find((each) => each.source.type === 'repo' && same(each, personal))
  const merged = new Set<ViewEntry>()
  const rows: ViewEntry[] = []
  for (const entry of views) {
    if (merged.has(entry)) continue
    const repo = entry.source.type === 'personal' ? shared(entry) : undefined
    if (repo === undefined) {
      rows.push(entry)
      continue
    }
    merged.add(repo)
    rows.push({ ...entry, source: repo.source })
  }
  return rows
}

export function ViewPicker(props: ViewPickerProps) {
  const [open, setOpen] = useState(false)
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (next) props.onOpen?.()
      }}
    >
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" title="The view of this board">
          {headingOf(props.view ?? ALL_TASKS, props.filters ?? NO_FILTERS)}
          <ChevronDown />
        </Button>
      </PopoverTrigger>
      {/* The menu is as tall as the window lets it be, and scrolls: a board with many views and snapshots, and the plan
          pack's group with a line for each, is taller than a short window. */}
      <PopoverContent aria-label="Views" className="max-h-(--radix-popover-content-available-height) overflow-y-auto">
        <ViewPickerBody
          {...props}
          onChoose={(view) => {
            props.onChoose(view)
            setOpen(false)
          }}
          onOpenSnapshot={
            props.onOpenSnapshot === undefined
              ? undefined
              : (name) => {
                  props.onOpenSnapshot?.(name)
                  setOpen(false)
                }
          }
        />
      </PopoverContent>
    </Popover>
  )
}

/** What the menu holds, apart from the popover that shows it, so a test renders it for any views. */
export function ViewPickerBody(props: ViewPickerProps) {
  const { boardName, views, view, onChoose, shared = false, onShare } = props
  // What sharing a view came to, by view name: the file it was written to, or the words of why it was not.
  const [shares, setShares] = useState<ReadonlyMap<string, { readonly ok: boolean; readonly words: string }>>(new Map())
  const share = async (entry: ViewEntry) => {
    if (onShare === undefined) return
    const note = (ok: boolean, words: string) => setShares((had) => new Map(had).set(entry.view.name, { ok, words }))
    try {
      const path = await onShare(entry.view)
      note(true, `Shared as ${path}. Commit it to share it.`)
    } catch (failure) {
      note(false, failure instanceof Error ? failure.message : String(failure))
    }
  }
  const row = (name: string | null, label: string, sub: string, key: string, entry?: ViewEntry, rule = '') => {
    const said = entry === undefined ? undefined : shares.get(entry.view.name)
    const pick = (
      <button
        type="button"
        aria-current={name === view}
        onClick={() => onChoose(name)}
        className="flex min-w-0 flex-1 items-center rounded-md px-2 py-1.5 text-left"
      >
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{label}</span>
          {sub === '' ? null : <span className="block truncate text-xs text-muted-foreground">{sub}</span>}
        </span>
      </button>
    )
    return (
      <div key={key} className="flex flex-col">
        <div className="flex items-center rounded-md hover:bg-muted has-[[aria-current=true]]:bg-muted">
          {rule === '' ? (
            pick
          ) : (
            // The rule shows on hover and when the row has the keyboard's focus, as a tooltip does.
            <Tooltip>
              <TooltipTrigger asChild>{pick}</TooltipTrigger>
              <TooltipContent side="left" className="font-mono">
                {rule}
              </TooltipContent>
            </Tooltip>
          )}
          {shared && entry?.source.type === 'personal' && onShare !== undefined ? (
            <Button
              variant="ghost"
              size="sm"
              aria-label={`Share ${label} with team`}
              title="Write this view to the repo's Collide folder, for you to commit"
              onClick={() => void share(entry)}
            >
              Share with team
            </Button>
          ) : null}
        </div>
        {said === undefined ? null : (
          <p role={said.ok ? 'status' : 'alert'} className={cn('px-2 pb-1 text-xs', !said.ok && 'text-destructive')}>
            {said.words}
          </p>
        )}
      </div>
    )
  }
  const rows = rowsOf(views)
  const heading = 'mx-2 mt-1.5 mb-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase'
  return (
    <TooltipProvider>
      <div className="flex flex-col">
        <h4 className={heading}>{`Views of ${boardName}`}</h4>
        {row(null, ALL_TASKS, 'every task of the board', 'all')}
        {rows
          .filter((entry) => entry.source.type !== 'pack')
          .map((entry, index) => {
            const sub = entry.error == null ? viewSource(entry) : `${viewSource(entry)} · has an error`
            return row(entry.view.name, entry.view.name, sub, String(index), entry)
          })}
        {packGroupsOf(rows).map((group) => (
          <Fragment key={group.heading}>
            <h4 className={heading}>{group.heading}</h4>
            {group.entries.map((entry) => {
              // The line is the pack's own words for the view; a rule in CEL is not shown in its place.
              const line = entry.view.description ?? ''
              const sub = entry.error == null ? line : [line, 'has an error'].filter((part) => part !== '').join(' · ')
              return row(entry.view.name, viewTitle(entry.view.name), sub, entry.view.name, entry, ruleOf(entry.view))
            })}
          </Fragment>
        ))}
        <SnapshotRows {...props} />
      </div>
    </TooltipProvider>
  )
}

/** Snapshots, yours (note 51): each a lens saved from a chip, opened to draw it again, and deleted after a question. */
function SnapshotRows({
  snapshots = [],
  snapshotProblems = [],
  snapshotWhy = null,
  onOpenSnapshot,
  onDeleteSnapshot,
}: ViewPickerProps) {
  // The snapshot being asked about, and the words of a delete that failed.
  const [asking, setAsking] = useState<string | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  if (snapshots.length === 0 && snapshotProblems.length === 0 && snapshotWhy === null) return null
  const remove = async (name: string) => {
    try {
      await onDeleteSnapshot?.(name)
      setFailed(null)
    } catch (failure) {
      setFailed(failure instanceof Error ? failure.message : String(failure))
    }
    setAsking(null)
  }
  return (
    <div className="flex flex-col">
      <hr className="my-1.5" />
      <h4 className="mx-2 mt-1.5 mb-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
        Snapshots, yours
      </h4>
      {snapshots.map((entry) => (
        <div key={entry.name} className="flex flex-col">
          <div className="flex items-center rounded-md hover:bg-muted">
            <button
              type="button"
              onClick={() => onOpenSnapshot?.(entry.name)}
              className="flex min-w-0 flex-1 items-center rounded-md px-2 py-1.5 text-left"
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate font-medium">{entry.name}</span>
                <span className="block truncate text-xs text-muted-foreground">{snapshotLine(entry)}</span>
              </span>
            </button>
            {onDeleteSnapshot === undefined ? null : (
              <Button
                variant="ghost"
                size="sm"
                aria-label={`Delete the snapshot ${entry.name}`}
                onClick={() => setAsking(entry.name)}
              >
                Delete
              </Button>
            )}
          </div>
          {asking !== entry.name ? null : (
            <div
              role="group"
              aria-label={`Delete ${entry.name}?`}
              className="flex items-center gap-2 px-2 pb-1 text-xs"
            >
              <span className="flex-1">Delete this snapshot? Its file is removed.</span>
              <Button variant="outline" size="sm" onClick={() => void remove(entry.name)}>
                {`Yes, delete ${entry.name}`}
              </Button>
              <Button variant="ghost" size="sm" onClick={() => setAsking(null)}>
                Keep the snapshot
              </Button>
            </div>
          )}
        </div>
      ))}
      {snapshotWhy === null ? null : (
        <div className="px-2 pb-1 text-xs">
          <ListState kind="error" title="Snapshots could not be read." reason={snapshotWhy} />
        </div>
      )}
      {snapshotProblems.map((words) => (
        <p key={words} className="px-2 pb-1 text-xs text-muted-foreground">
          {words}
        </p>
      ))}
      {failed === null ? null : (
        <p role="alert" className="px-2 pb-1 text-xs text-destructive">
          {failed}
        </p>
      )}
    </div>
  )
}

function ChevronDown() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-4">
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}
