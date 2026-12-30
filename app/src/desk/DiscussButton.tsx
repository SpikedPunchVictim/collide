// Reusable Discuss button that hands a safe, unsent reference line to the Desk (ts-0462-ap; 0.11, The Desk).
import { Button } from '@/components/ui/button'
import { type DiscussTarget, buildDiscussLine } from './discuss.ts'

export interface DiscussButtonProps {
  readonly target: DiscussTarget
  readonly onDiscuss: (line: string) => void
  readonly disabled?: boolean
  readonly label?: string
}

export function DiscussButton({ target, onDiscuss, disabled = false, label }: DiscussButtonProps) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      disabled={disabled}
      aria-label={label}
      title="Put a reference line in the Desk without sending it"
      onClick={() => onDiscuss(buildDiscussLine(target))}
    >
      Discuss
    </Button>
  )
}
