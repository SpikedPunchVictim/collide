// The box a person writes to an agent in: it opens when it is used, grows with the words, and has a larger view to write
// in. Every chat has it, and so does the output of a run.
import {
  type ClipboardEvent,
  type DragEvent,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import {
  type ChatAttachment,
  checkAttachment,
  checkNotBinaryText,
  filesFromDataTransfer,
  hasDraggedFiles,
  type RawAttachmentEntry,
  readImageDataUrl,
  type RefusedAttachment,
  revokePreview,
} from './attachments.ts'
import { AttachmentChip } from './AttachmentChip.tsx'
import { Icon } from './Icon.tsx'
import {
  buildMessage,
  type FoldedPaste,
  lineCount,
  normalizeLines,
  type SentPasteParts,
  shouldFoldPaste,
  unfoldPaste,
} from './paste.ts'
import { PasteChip } from './PasteChip.tsx'

/** What `onSend` may return. Return `false` or a rejected promise to keep unsent paste chips in the box. */
export type SendResult = boolean | void | Promise<boolean | void>

/** True when a value is a thenable/promise. */
export const isPromiseLike = (value: unknown): value is PromiseLike<boolean | void> =>
  value !== null &&
  (typeof value === 'object' || typeof value === 'function') &&
  typeof (value as { then?: unknown }).then === 'function'

export interface MessageBoxProps {
  /** What the box writes to, for a screen reader. */
  label: string
  /** The words in the empty box. */
  hint: string
  draft: string
  onDraft: (draft: string) => void
  /** Sends the words. The page clears the draft once it has them. */
  onSend: (text: string) => SendResult
  /** Sends the whole text, any folded paste chips, and any attached files or pictures. */
  onSendParts?: (full: string, parts: SentPasteParts, attachments: readonly ChatAttachment[]) => SendResult
  /** Reports whether folded paste chips or attachments are currently in the box. */
  onPastesChange?: (hasPastes: boolean) => void
  /** Optional ref assigned a callback so a parent container (such as the whole chat) can hand dropped files in. */
  dropFilesRef?: RefObject<((entries: readonly RawAttachmentEntry[]) => void) | null>
  /** Keys the page takes first. One it handled has its default prevented. */
  onKeyDown?: (event: KeyboardEvent<HTMLTextAreaElement>) => void
  /** The page's own controls, at the box's left foot. */
  children?: ReactNode
}

export function MessageBox({
  label,
  hint,
  draft,
  onDraft,
  onSend,
  onSendParts,
  onPastesChange,
  dropFilesRef,
  onKeyDown,
  children,
}: MessageBoxProps) {
  const inputId = useId()
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const nextPasteId = useRef(0)
  const nextAttachmentId = useRef(0)
  const nextRefusedId = useRef(0)
  const pastesRef = useRef<readonly FoldedPaste[]>([])
  const attachmentsRef = useRef<readonly ChatAttachment[]>([])
  const handedOffPreviewsRef = useRef<Set<string>>(new Set())
  const mountedRef = useRef(true)
  const onPastesChangeRef = useRef(onPastesChange)
  onPastesChangeRef.current = onPastesChange
  const awaitingClearRef = useRef<{
    pasteIds: ReadonlySet<string>
    attachmentIds: ReadonlySet<string>
  } | null>(null)
  const [focused, setFocused] = useState(false)
  const [large, setLarge] = useState(false)
  const [dragOver, setDragOver] = useState(false)
  const [pastes, setPastes] = useState<readonly FoldedPaste[]>([])
  const [attachments, setAttachments] = useState<readonly ChatAttachment[]>([])
  const [refused, setRefused] = useState<readonly RefusedAttachment[]>([])
  const message = buildMessage(draft, pastes)
  const hasContent = message.full !== '' || attachments.length > 0
  const open = focused || large || hasContent || refused.length > 0

  const reportChips = useCallback(() => {
    onPastesChangeRef.current?.(pastesRef.current.length > 0 || attachmentsRef.current.length > 0)
  }, [])

  const updatePastes = useCallback(
    (updater: readonly FoldedPaste[] | ((prev: readonly FoldedPaste[]) => readonly FoldedPaste[])) => {
      const next = typeof updater === 'function' ? updater(pastesRef.current) : updater
      pastesRef.current = next
      setPastes(next)
      reportChips()
    },
    [reportChips],
  )

  const updateAttachments = useCallback(
    (updater: readonly ChatAttachment[] | ((prev: readonly ChatAttachment[]) => readonly ChatAttachment[])) => {
      const next = typeof updater === 'function' ? updater(attachmentsRef.current) : updater
      attachmentsRef.current = next
      setAttachments(next)
      reportChips()
    },
    [reportChips],
  )

  const addFiles = useCallback(
    (entries: readonly RawAttachmentEntry[]) => {
      if (entries.length === 0) return
      if (onSendParts === undefined) {
        const rejected: RefusedAttachment[] = entries.map((entry) => {
          const name = entry.file.name.split(/[\\/]/).pop()?.trim() || entry.file.name || 'file'
          return {
            id: `r${nextRefusedId.current++}`,
            name,
            reason: `Cannot attach "${name}": this box only accepts text.`,
          }
        })
        setRefused((prev) => [...prev, ...rejected])
        inputRef.current?.focus()
        return
      }
      const checked = entries.map((entry) => ({
        entry,
        check: checkAttachment({
          name: entry.file.name,
          type: entry.file.type,
          size: entry.file.size,
          isDirectory: entry.isDirectory,
        }),
      }))
      const commit = (sniffErrors: ReadonlyArray<string | null>) => {
        if (!mountedRef.current) return
        const accepted: ChatAttachment[] = []
        const rejected: RefusedAttachment[] = []
        let runningBytes = attachmentsRef.current.reduce((sum, item) => sum + item.size, 0)
        for (let i = 0; i < checked.length; i++) {
          const { entry, check } = checked[i]!
          if (!check.ok) {
            rejected.push({ id: `r${nextRefusedId.current++}`, name: check.name, reason: check.reason })
            continue
          }
          const sniffError = sniffErrors[i] ?? null
          if (sniffError !== null) {
            rejected.push({ id: `r${nextRefusedId.current++}`, name: check.name, reason: sniffError })
            continue
          }
          const batchCheck = checkAttachment({
            name: entry.file.name,
            type: entry.file.type,
            size: entry.file.size,
            isDirectory: entry.isDirectory,
            batchBytes: runningBytes,
          })
          if (!batchCheck.ok) {
            rejected.push({ id: `r${nextRefusedId.current++}`, name: batchCheck.name, reason: batchCheck.reason })
            continue
          }
          const id = `a${nextAttachmentId.current++}`
          accepted.push({
            id,
            name: batchCheck.name,
            kind: batchCheck.kind,
            mimeType: batchCheck.mimeType,
            size: entry.file.size,
            file: entry.file,
          })
          runningBytes += entry.file.size
          if (batchCheck.kind === 'image') {
            void readImageDataUrl(entry.file, batchCheck.mimeType).then(
              (dataUrl) => {
                if (!mountedRef.current) return
                updateAttachments((prev) =>
                  prev.some((item) => item.id === id)
                    ? prev.map((item) => (item.id === id ? { ...item, previewUrl: dataUrl } : item))
                    : prev,
                )
              },
              () => {},
            )
          }
        }
        if (accepted.length > 0) updateAttachments((prev) => [...prev, ...accepted])
        if (rejected.length > 0) setRefused((prev) => [...prev, ...rejected])
      }
      const needsSniff = checked.some(
        ({ check }) => check.ok && check.kind !== 'image' && check.mimeType !== 'application/pdf',
      )
      if (!needsSniff) {
        commit(checked.map(() => null))
      } else {
        void Promise.all(
          checked.map(({ entry, check }) => {
            if (!check.ok || check.kind === 'image' || check.mimeType === 'application/pdf') {
              return Promise.resolve(null)
            }
            return checkNotBinaryText(entry.file, check.name, check.kind, check.mimeType).catch(
              (error: unknown) =>
                `Cannot read "${check.name}": ${error instanceof Error ? error.message : String(error)}`,
            )
          }),
        ).then(commit)
      }
      inputRef.current?.focus()
    },
    [onSendParts, updateAttachments],
  )

  useEffect(() => {
    if (dropFilesRef === undefined) return
    dropFilesRef.current = addFiles
    return () => {
      if (dropFilesRef.current === addFiles) dropFilesRef.current = null
    }
  }, [dropFilesRef, addFiles])

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      for (const attachment of attachmentsRef.current) {
        if (attachment.previewUrl === undefined || !handedOffPreviewsRef.current.has(attachment.previewUrl)) {
          revokePreview(attachment)
        }
      }
    }
  }, [])

  const clearSent = useCallback(
    (sentPasteIds: ReadonlySet<string>, sentAttachmentIds: ReadonlySet<string>, keepPreviews: boolean) => {
      if (sentPasteIds.size > 0) updatePastes((prev) => prev.filter((item) => !sentPasteIds.has(item.id)))
      if (sentAttachmentIds.size > 0) {
        updateAttachments((prev) => {
          if (!keepPreviews) {
            for (const item of prev) {
              if (sentAttachmentIds.has(item.id)) revokePreview(item)
            }
          }
          return prev.filter((item) => !sentAttachmentIds.has(item.id))
        })
      }
      setRefused([])
      setLarge(false)
    },
    [updatePastes, updateAttachments],
  )

  useLayoutEffect(() => {
    if (draft !== '' || awaitingClearRef.current === null) return
    const pending = awaitingClearRef.current
    awaitingClearRef.current = null
    clearSent(pending.pasteIds, pending.attachmentIds, onSendParts !== undefined)
  }, [draft, clearSent, onSendParts])

  const send = () => {
    if (!hasContent) return
    const sentPastes = pastesRef.current
    const sentAttachments = attachmentsRef.current
    const sentPasteIds = new Set(sentPastes.map((item) => item.id))
    const sentAttachmentIds = new Set(sentAttachments.map((item) => item.id))
    const sentDraft = draft
    const parts: SentPasteParts = { body: message.body, pastes: sentPastes }
    const keepPreviews = onSendParts !== undefined
    const batchPreviews = sentAttachments
      .map((item) => item.previewUrl)
      .filter((url): url is string => url !== undefined)
    const markHandedOff = () => {
      if (!keepPreviews) return
      for (const url of batchPreviews) handedOffPreviewsRef.current.add(url)
    }
    const unmarkHandedOff = () => {
      for (const url of batchPreviews) handedOffPreviewsRef.current.delete(url)
    }
    markHandedOff()
    let result: SendResult
    try {
      result = onSendParts !== undefined ? onSendParts(message.full, parts, sentAttachments) : onSend(message.full)
    } catch {
      unmarkHandedOff()
      return
    }
    if (isPromiseLike(result)) {
      awaitingClearRef.current = null
      void result.then(
        (ok) => {
          if (ok === false) {
            unmarkHandedOff()
            return
          }
          clearSent(sentPasteIds, sentAttachmentIds, keepPreviews)
        },
        () => {
          unmarkHandedOff()
        },
      )
    } else if (result === false) {
      unmarkHandedOff()
      awaitingClearRef.current = null
      return
    } else if (result === true || sentDraft === '') {
      awaitingClearRef.current = null
      clearSent(sentPasteIds, sentAttachmentIds, keepPreviews)
    } else {
      // Void-returning callers clear the draft on accept (synchronously or later). Keep chips until draft clears,
      // unless the user edits the draft or chips first.
      awaitingClearRef.current = { pasteIds: sentPasteIds, attachmentIds: sentAttachmentIds }
    }
    inputRef.current?.focus()
  }

  const setBox = (to: boolean) => {
    setLarge(to)
    inputRef.current?.focus()
  }

  const pasted = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = filesFromDataTransfer(event.clipboardData)
    if (files.length > 0) {
      event.preventDefault()
      addFiles(files)
      return
    }
    const raw = event.clipboardData.getData('text/plain')
    if (!shouldFoldPaste(raw)) return
    event.preventDefault()
    const text = normalizeLines(raw)
    updatePastes((prev) => [...prev, { id: `p${nextPasteId.current++}`, text, lines: lineCount(text) }])
  }

  const draggedOver = (event: DragEvent<HTMLDivElement>) => {
    if (dropFilesRef !== undefined) return
    if (!hasDraggedFiles(event.dataTransfer)) return
    event.preventDefault()
    if (onSendParts !== undefined) setDragOver(true)
  }

  const draggedLeft = (event: DragEvent<HTMLDivElement>) => {
    if (dropFilesRef !== undefined) return
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDragOver(false)
  }

  const dropped = (event: DragEvent<HTMLDivElement>) => {
    if (dropFilesRef !== undefined) return
    const files = filesFromDataTransfer(event.dataTransfer)
    if (files.length === 0) return
    event.preventDefault()
    setDragOver(false)
    addFiles(files)
  }

  const unfold = (paste: FoldedPaste) => {
    awaitingClearRef.current = null
    updatePastes((prev) => prev.filter((item) => item.id !== paste.id))
    onDraft(unfoldPaste(draft, paste))
    inputRef.current?.focus()
  }

  const removePaste = (id: string) => {
    awaitingClearRef.current = null
    updatePastes((prev) => prev.filter((item) => item.id !== id))
    inputRef.current?.focus()
  }

  const removeAttachment = (id: string) => {
    awaitingClearRef.current = null
    updateAttachments((prev) => {
      const target = prev.find((item) => item.id === id)
      if (target !== undefined) revokePreview(target)
      return prev.filter((item) => item.id !== id)
    })
    inputRef.current?.focus()
  }

  const dismissRefused = (id: string) => {
    setRefused((prev) => prev.filter((item) => item.id !== id))
    inputRef.current?.focus()
  }

  const typed = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    onKeyDown?.(event)
    if (event.defaultPrevented) return
    if (event.key === 'Escape' && large) {
      event.preventDefault()
      event.stopPropagation()
      setBox(false)
    } else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey || (!large && !event.shiftKey))) {
      event.preventDefault()
      send()
    }
  }

  return (
    <div
      data-chat={large ? 'large' : open ? 'open' : 'small'}
      data-drop={dragOver ? 'active' : undefined}
      onDragOver={draggedOver}
      onDragLeave={draggedLeft}
      onDrop={dropped}
      className="chat-foot flex flex-col gap-1.5 p-3"
    >
      <label htmlFor={inputId} className="sr-only">
        {label}
      </label>
      {refused.length > 0 && (
        <ul
          role="alert"
          className="flex flex-col gap-1 rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive"
        >
          {refused.map((item) => (
            <li key={item.id} className="flex items-start justify-between gap-2">
              <span>{item.reason}</span>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={`Dismiss ${item.name}`}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => dismissRefused(item.id)}
                className="-my-1 -mr-1.5 shrink-0 text-destructive hover:text-destructive"
              >
                <Icon path="M18 6 6 18M6 6l12 12" />
              </Button>
            </li>
          ))}
        </ul>
      )}
      {/* The frame is the box: a press beside the buttons types too. */}
      <div
        className={cn(
          'flex min-h-0 flex-1 cursor-text flex-col rounded-md border border-input bg-card focus-within:border-primary focus-within:ring-3 focus-within:ring-focus-glow',
          dragOver && 'border-primary ring-3 ring-focus-glow',
        )}
        onFocus={() => setFocused(true)}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) setFocused(false)
        }}
        onMouseDown={(event) => {
          if (event.target instanceof Element && event.target.closest('button, textarea, pre') !== null) return
          event.preventDefault()
          inputRef.current?.focus()
        }}
      >
        {(pastes.length > 0 || attachments.length > 0) && (
          <div className="flex flex-wrap gap-1.5 px-3 pt-2">
            {attachments.map((attachment) => (
              <AttachmentChip
                key={attachment.id}
                attachment={attachment}
                onRemove={() => removeAttachment(attachment.id)}
              />
            ))}
            {pastes.map((paste) => (
              <PasteChip
                key={paste.id}
                paste={paste}
                onUnfold={() => unfold(paste)}
                onRemove={() => removePaste(paste.id)}
              />
            ))}
          </div>
        )}
        <textarea
          ref={inputRef}
          id={inputId}
          rows={1}
          value={draft}
          placeholder={hint}
          onChange={(event) => {
            awaitingClearRef.current = null
            onDraft(event.target.value)
          }}
          onPaste={pasted}
          onKeyDown={typed}
          className="chat-input w-full min-w-0 flex-auto resize-none bg-transparent px-3 pt-2 pb-0.5 text-base outline-none placeholder:text-muted-foreground"
        />
        <div className="flex items-center gap-1 px-1.5 py-1">
          {children}
          <Button
            variant="ghost"
            size="icon-sm"
            aria-pressed={large}
            aria-label="Write in a larger box"
            title={large ? 'Make the box small again (Esc)' : 'Write in a larger box'}
            onClick={() => setBox(!large)}
            className={cn('ml-auto transition-opacity', !open && 'opacity-0 focus-visible:opacity-100')}
          >
            <Icon
              path={
                large
                  ? 'M20 10h-6V4M14 10l7-7M4 14h6v6M10 14l-7 7'
                  : 'M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7'
              }
            />
          </Button>
          <Button
            variant={hasContent ? 'default' : 'outline'}
            size="icon-sm"
            aria-label="Send the message"
            aria-disabled={!hasContent}
            title={`Send the message (${large ? '⌘ Enter' : 'Enter'})`}
            onMouseDown={(event) => event.preventDefault()}
            onClick={send}
            className="rounded-full"
          >
            <Icon path="M21 3 10.5 13.5M21 3l-6.5 18-4-7.5L3 9.5 21 3z" />
          </Button>
        </div>
      </div>
      {large && (
        <p className="text-center text-sm text-muted-foreground">
          Enter starts a new line. ⌘ Enter sends. Esc makes the box small again.
        </p>
      )}
    </div>
  )
}
