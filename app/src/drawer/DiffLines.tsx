// A diff drawn as lines (ts-0189-fg; ts-0242-dl): each line numbered, an added or removed line marked and colored, a
// file or hunk line set apart. The diff window and the Queue's review card both draw their lines with it, so a
// patch looks the same in each. A long line wraps, so neither scrolls sideways.
import { cn } from '@/lib/utils'
import type { DiffLine } from './diff.ts'

const ROW: Record<DiffLine['kind'], string> = {
  meta: 'text-muted-foreground',
  hunk: 'bg-muted text-muted-foreground',
  add: 'bg-c-done/20',
  del: 'bg-destructive/20',
  ctx: '',
}

/** The line number and the mark, stronger than the row, with a solid edge: added and removed differ at a glance. */
const GUTTER: Record<DiffLine['kind'], string> = {
  meta: 'border-transparent text-muted-foreground',
  hunk: 'border-transparent text-muted-foreground',
  add: 'border-c-done bg-c-done/35 font-semibold',
  del: 'border-destructive bg-destructive/35 font-semibold',
  ctx: 'border-transparent text-muted-foreground',
}

const MARK: Record<DiffLine['kind'], string> = { meta: ' ', hunk: ' ', add: '+', del: '−', ctx: ' ' }

export interface DiffLinesProps {
  readonly lines: readonly DiffLine[]
  /** The index of the line the window scrolls to, or -1 for none. */
  readonly first: number
  /** What the lines are: the patch's, or the whole file's. */
  readonly view: 'changes' | 'whole'
  /** Optional line-click handler for inline review comments (ts-0326-ak). */
  readonly onCommentLine?: (line: DiffLine, index: number) => void
  /** Line indices that currently carry one or more inline comments. */
  readonly commentedIndices?: ReadonlySet<number>
}

export function DiffLines({ lines, first, view, onCommentLine, commentedIndices }: DiffLinesProps) {
  return (
    <div data-diff={view} className="min-w-0 py-1">
      {lines.map((line, at) => (
        <Row
          key={at}
          line={line}
          index={at}
          first={at === first}
          hasComment={commentedIndices?.has(at) ?? false}
          onCommentLine={onCommentLine}
        />
      ))}
    </div>
  )
}

function Row({
  line,
  index,
  first,
  hasComment,
  onCommentLine,
}: {
  line: DiffLine
  index: number
  first: boolean
  hasComment: boolean
  onCommentLine?: (line: DiffLine, index: number) => void
}) {
  const commentable = onCommentLine !== undefined && line.kind !== 'meta'
  return (
    <div
      data-kind={line.kind}
      data-line={line.n ?? undefined}
      data-first-change={first ? '' : undefined}
      data-commented={hasComment ? '' : undefined}
      className={cn(
        'group flex font-mono text-xs leading-5',
        ROW[line.kind],
        hasComment && 'ring-1 ring-inset ring-ring/50',
      )}
    >
      <span className={cn('flex shrink-0 border-l-4 select-none', GUTTER[line.kind])}>
        <span className="w-14 pr-2 text-right">{line.n ?? ''}</span>
        <span aria-hidden="true" className="w-4">
          {MARK[line.kind]}
        </span>
      </span>
      <span className="min-w-0 flex-1 pr-3 pl-1 break-all whitespace-pre-wrap">{line.text}</span>
      {commentable ? (
        <button
          type="button"
          aria-label={`Comment on line ${line.n ?? index + 1}`}
          onClick={() => onCommentLine(line, index)}
          className="mr-1 shrink-0 rounded px-1.5 text-2xs text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100 focus:opacity-100 hover:bg-accent hover:text-foreground"
        >
          {hasComment ? 'Commented' : '+ Comment'}
        </button>
      ) : null}
    </div>
  )
}
