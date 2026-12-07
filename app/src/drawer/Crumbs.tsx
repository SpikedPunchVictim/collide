// The path back at the top of the drawer (ts-0284-xk; note 99 of the board mock): a back arrow, then the earlier
// targets as crumbs by short id with the title on hover, then the target shown as plain text. Past three earlier
// targets the middle ones are one "…" that unfolds the whole path in place. It draws what the Field page hands it and
// keeps nothing.
import { Fragment } from 'react'
import { Button } from '@/components/ui/button'
import { keyWords } from '../frame/actions.ts'
import { type Trail, crumbsOf } from './trail.ts'

/** An earlier target as the Field page names it: its short id (an epic's short name), its title, and if it is gone. */
export interface CrumbInfo {
  readonly short: string
  readonly title: string
  /** The target left the board: its crumb still shows, and says so. */
  readonly gone: boolean
}

export interface CrumbsProps {
  readonly trail: Trail
  /** The earlier targets, named, in the order of the trail. */
  readonly path: readonly CrumbInfo[]
  /** The short id, or the epic's short name, of the target shown. */
  readonly here: string
  /** The crumb the arrow goes back to, or null when none is left on the board. */
  readonly backTo: number | null
  /** Whether the window runs on macOS, which words the key. The window's own, unless a test says. */
  readonly mac?: boolean
  readonly onCrumb: (index: number) => void
  readonly onUnfold: () => void
}

const LINK =
  'cursor-pointer rounded px-1 py-0.5 text-primary hover:underline focus-visible:outline-2 focus-visible:outline-ring'

export function Crumbs({ trail, path, here, backTo, mac, onCrumb, onUnfold }: CrumbsProps) {
  if (trail.path.length === 0) return null
  const back = backTo === null ? null : path[backTo]
  return (
    <nav
      data-crumbs
      aria-label="Back through the drawer"
      className="-mt-1.5 -ml-2 flex min-w-0 items-center gap-0.5 text-sm"
    >
      {back == null ? null : (
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={`Back to ${back.title}`}
          title={`Back to ${back.title} (${keyWords('drawer-back', mac)})`}
          onClick={() => onCrumb(backTo!)}
        >
          <BackArrow />
        </Button>
      )}
      <ol className="flex min-w-0 items-center gap-0.5 overflow-hidden">
        {crumbsOf(trail).map((crumb) => {
          const key = crumb.type === 'crumb' ? `crumb-${crumb.index}` : 'fold'
          return (
            <Fragment key={key}>
              <li className="min-w-0 truncate whitespace-nowrap">
                {crumb.type === 'crumb' ? (
                  <button
                    type="button"
                    data-crumb={crumb.index}
                    title={path[crumb.index]?.title}
                    onClick={() => onCrumb(crumb.index)}
                    className={`${LINK} max-w-full truncate font-mono text-xs`}
                  >
                    {path[crumb.index]?.short}
                  </button>
                ) : (
                  <button
                    type="button"
                    aria-label="Show the whole path"
                    title={path
                      .slice(crumb.from, crumb.to)
                      .map((each) => each.title)
                      .join(' › ')}
                    onClick={onUnfold}
                    className={LINK}
                  >
                    …
                  </button>
                )}
              </li>
              <Separator />
            </Fragment>
          )
        })}
        <li aria-current="page" className="min-w-0 truncate px-1 py-0.5 font-mono text-xs text-muted-foreground">
          {here}
        </li>
      </ol>
    </nav>
  )
}

function Separator() {
  return (
    <li aria-hidden="true" className="flex-none text-muted-foreground">
      ›
    </li>
  )
}

function BackArrow() {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      className="size-4"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M19 12H5M12 19l-7-7 7-7" />
    </svg>
  )
}
