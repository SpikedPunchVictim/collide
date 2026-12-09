// The mark of an untrusted task (note 109 of the board mock): a small shield and the word "Untrusted". The card and the
// drawer's header draw this one, so a task reads the same wherever it shows. The words that say why are the title.
import { Badge } from '@/components/ui/badge'

export function UntrustedMark({ why }: { readonly why: string }) {
  return (
    <Badge
      variant="outline"
      data-untrusted-mark="true"
      data-tone="warning"
      title={`Untrusted: ${why}`}
      className="border-warning/40 font-normal text-warning"
    >
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <path d="M12 3 4 6v6c0 4.5 3.2 7.7 8 9 4.8-1.3 8-4.5 8-9V6z" />
      </svg>
      Untrusted
    </Badge>
  )
}
