// A chip for an attached file or picture in the shared chat (ts-0548-at). Shows the file's name (and a thumbnail for
// pictures); in the message box it can be taken out.
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { type ChatAttachment, formatBytes } from './attachments.ts'
import { Icon } from './Icon.tsx'

export interface AttachmentChipProps {
  readonly attachment: Omit<ChatAttachment, 'size'> & { readonly size?: number }
  /** Removes the attachment from the message box. Omitted in sent messages. */
  readonly onRemove?: () => void
  readonly className?: string
}

export function AttachmentChip({ attachment, onRemove, className }: AttachmentChipProps) {
  return (
    <div
      role="group"
      aria-label={attachment.name}
      className={cn(
        'flex w-fit max-w-full min-w-0 items-center gap-1.5 rounded-md border border-border bg-card py-0.5 pr-1 pl-1.5 text-xs text-foreground',
        className,
      )}
    >
      {attachment.kind === 'image' && attachment.previewUrl !== undefined ? (
        <img
          src={attachment.previewUrl}
          alt=""
          className="size-6 shrink-0 rounded-sm object-cover"
        />
      ) : (
        <span className="shrink-0 text-muted-foreground">
          <Icon
            path={
              attachment.kind === 'image'
                ? 'M4 5h16v14H4zM8.5 10.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3ZM20 15l-4.5-4.5L7 19'
                : 'M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6'
            }
          />
        </span>
      )}
      <span className="truncate font-medium" title={attachment.name}>
        {attachment.name}
      </span>
      {attachment.size !== undefined && (
        <span className="shrink-0 text-muted-foreground tabular-nums">{formatBytes(attachment.size)}</span>
      )}
      {onRemove !== undefined && (
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          aria-label={`Take out ${attachment.name}`}
          title="Take out"
          onMouseDown={(event) => event.preventDefault()}
          onClick={onRemove}
        >
          <Icon path="M18 6 6 18M6 6l12 12" />
        </Button>
      )}
    </div>
  )
}
