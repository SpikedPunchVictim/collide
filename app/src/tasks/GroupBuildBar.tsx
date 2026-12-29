// Selection action bar for multi-task builds (ts-0558-ms).
import { Button } from '@/components/ui/button'
import { countOf } from '@/lib/format'

export interface GroupBuildBarProps {
  readonly count: number
  readonly onBuild: () => void
  readonly onClear: () => void
}

export function GroupBuildBar({ count, onBuild, onClear }: GroupBuildBarProps) {
  if (count === 0) return null
  return (
    <div
      role="region"
      aria-label="Selected tasks"
      className="panel-up sticky bottom-3 z-20 mx-auto flex flex-wrap items-center gap-3 rounded-lg border bg-card px-4 py-2 text-sm shadow-pop"
    >
      <span className="font-medium">{`${countOf(count, 'task')} selected`}</span>
      <Button size="sm" onClick={onBuild}>
        {`Build these ${count} tasks…`}
      </Button>
      <Button variant="ghost" size="sm" onClick={onClear}>
        Clear the selection
      </Button>
    </div>
  )
}
