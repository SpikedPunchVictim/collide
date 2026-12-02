// A diff drawn as lines (ts-0189-fg; ts-0242-dl): each line numbered, an added or removed line marked and colored, a
// file or hunk line set apart. The diff window and the Loop page's review card both draw their lines with it, so a
// patch looks the same in each. A long line wraps, so neither scrolls sideways.
import { cn } from '@/lib/utils'
import type { DiffLine } from './diff.ts'

const ROW: Record<DiffLine['kind'], string> = {
  meta: 'text-muted-foreground',
  hunk: 'bg-muted text-muted-foreground',
  add: 'bg-c-done/10',
  del: 'bg-destructive/10',
  ctx: '',
}

const MARK: Record<DiffLine['kind'], string> = { meta: ' ', hunk: ' ', add: '+', del: '−', ctx: ' ' }

export interface DiffLinesProps {
  readonly lines: readonly DiffLine[]
  /** The index of the line the window scrolls to, or -1 for none. */
  readonly first: number
  /** What the lines are: the patch's, or the whole file's. */
  readonly view: 'changes' | 'whole'
}

export function DiffLines({ lines, first, view }: DiffLinesProps) {
  return (
    <div data-diff={view} className="min-w-0 py-1">
      {lines.map((line, at) => (
        <Row key={at} line={line} first={at === first} />
      ))}
    </div>
  )
}

function Row({ line, first }: { line: DiffLine; first: boolean }) {
  return (
    <div
      data-kind={line.kind}
      data-line={line.n ?? undefined}
      data-first-change={first ? '' : undefined}
      className={cn('flex font-mono text-xs leading-5', ROW[line.kind])}
    >
      <span className="w-14 shrink-0 pr-2 text-right text-muted-foreground select-none">{line.n ?? ''}</span>
      <span aria-hidden="true" className="w-4 shrink-0 select-none">
        {MARK[line.kind]}
      </span>
      <span className="min-w-0 flex-1 pr-3 break-all whitespace-pre-wrap">{line.text}</span>
    </div>
  )
}
