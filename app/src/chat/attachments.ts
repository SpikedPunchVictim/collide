// File and picture attachments in the shared chat (ts-0548-at): validation mirrors host/src/attachments.rs so
// anything the agent cannot take is refused before sending, with the reason.

export type ChatAttachmentKind = 'image' | 'file'

/** One file or picture attached to a chat message. */
export interface ChatAttachment {
  readonly id: string
  readonly name: string
  readonly kind: ChatAttachmentKind
  readonly mimeType: string
  readonly size: number
  /** Data URL for picture thumbnails (CSP-safe `data:`). */
  readonly previewUrl?: string
  /** Underlying browser File when dropped or pasted, used to encode bytes on send. */
  readonly file?: File
}

/** One file or picture refused before sending, with the reason. */
export interface RefusedAttachment {
  readonly id: string
  readonly name: string
  readonly reason: string
}

/** A dropped or pasted file entry before validation. */
export interface RawAttachmentEntry {
  readonly file: File
  readonly isDirectory?: boolean
}

/** Maximum size of one attached picture (5 MiB, matching host/src/attachments.rs and Claude's image limit). */
export const MAX_IMAGE_BYTES = 5 * 1024 * 1024

/** Maximum size of one attached file (5 MiB, matching host/src/attachments.rs and fitting within MAX_RPC_BYTES). */
export const MAX_FILE_BYTES = 5 * 1024 * 1024

/** Maximum combined raw byte size of all attachments in one message (5 MiB, leaving headroom for base64 + JSON-RPC). */
export const MAX_BATCH_BYTES = 5 * 1024 * 1024

/** Longest JSON-RPC line the daemon accepts (8 MiB, matching core/src/owner.rs::MAX_MESSAGE_BYTES). */
export const MAX_RPC_BYTES = 8 * 1024 * 1024

/** How many leading bytes of a text file are inspected for NUL bytes (matching host/src/attachments.rs). */
export const BINARY_SNIFF_BYTES = 8 * 1024

/** Encoded byte length of `rawBytes` after standard base64 encoding. */
export function base64EncodedBytes(rawBytes: number): number {
  if (rawBytes <= 0) return 0
  return Math.ceil(rawBytes / 3) * 4
}

const MAX_NAME_BYTES = 200

const IMAGE_MIMES = new Map<string, string>([
  ['image/png', 'png'],
  ['image/jpeg', 'jpg'],
  ['image/gif', 'gif'],
  ['image/webp', 'webp'],
])

const TEXT_MIMES = new Set([
  'application/json',
  'application/xml',
  'application/yaml',
  'application/x-yaml',
  'application/toml',
  'application/javascript',
  'application/typescript',
  'application/x-sh',
  'application/sql',
  'application/graphql',
  'application/x-ndjson',
  'application/x-www-form-urlencoded',
  'image/svg+xml',
])

const TEXT_EXTENSIONS = new Set([
  'txt', 'md', 'markdown', 'csv', 'tsv', 'log', 'json', 'jsonl', 'ndjson', 'yaml', 'yml',
  'toml', 'xml', 'html', 'htm', 'css', 'scss', 'sass', 'less', 'js', 'mjs', 'cjs', 'jsx', 'ts',
  'mts', 'cts', 'tsx', 'rs', 'py', 'go', 'java', 'kt', 'kts', 'c', 'h', 'cpp', 'hpp', 'cc',
  'hh', 'cs', 'rb', 'php', 'sh', 'bash', 'zsh', 'fish', 'sql', 'graphql', 'gql', 'svg', 'ini',
  'cfg', 'conf', 'diff', 'patch', 'env', 'lock', 'mod', 'sum', 'proto', 'prisma', 'vue',
  'svelte', 'astro', 'properties', 'lua', 'zig', 'swift', 'm', 'mm', 'r', 'ex', 'exs', 'erl',
  'hs', 'ml', 'mli', 'clj', 'cljs', 'el', 'vim', 'nix', 'tf',
])

const BARE_TEXT_NAMES = new Set([
  'dockerfile',
  'makefile',
  'readme',
  'license',
  'changelog',
  'procfile',
  'justfile',
  'vagrantfile',
  'gemfile',
  'rakefile',
  '.gitignore',
  '.editorconfig',
])

/** Formats bytes concisely for chips and refusal reasons. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) {
    const kb = bytes / 1024
    return kb >= 10 ? `${Math.round(kb)} KB` : `${kb.toFixed(1)} KB`
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function extensionOf(name: string): string | null {
  const dot = name.lastIndexOf('.')
  if (dot < 0 || dot === name.length - 1) return null
  if (dot === 0) return null
  return name.slice(dot + 1).toLowerCase()
}

function isBareTextName(name: string): boolean {
  const lower = name.toLowerCase()
  return BARE_TEXT_NAMES.has(lower) || lower.endsWith('.example')
}

function hasControlChars(text: string): boolean {
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i)
    if (code < 0x20 || code === 0x7f) return true
  }
  return false
}

/** Strips any directory prefix and validates a single filename, or returns a fallback name for unnamed pastes. */
export function sanitizeAttachmentName(raw: string, mimeType?: string): string | null {
  const base = raw.split(/[\\/]/).pop()?.trim() ?? ''
  if (base === '') {
    const normalized = normalizeMime(mimeType)
    const ext = IMAGE_MIMES.get(normalized)
    if (ext !== undefined) return `pasted-image.${ext}`
    if (normalized === 'application/pdf') return 'pasted-file.pdf'
    if (normalized.startsWith('text/')) return 'pasted-file.txt'
    return null
  }
  if (base === '.' || base === '..') return null
  if (new TextEncoder().encode(base).length > MAX_NAME_BYTES) return null
  if (hasControlChars(base)) return null
  return base
}

function normalizeMime(mimeType: string | undefined): string {
  return (mimeType ?? '').split(';')[0]!.trim().toLowerCase()
}

export type AttachmentCheck =
  | {
      readonly ok: true
      readonly name: string
      readonly kind: ChatAttachmentKind
      readonly mimeType: string
    }
  | {
      readonly ok: false
      readonly name: string
      readonly reason: string
    }

/** Checks whether a file or picture may be attached before sending. */
export function checkAttachment(input: {
  readonly name: string
  readonly type?: string
  readonly size: number
  readonly isDirectory?: boolean
  readonly batchBytes?: number
}): AttachmentCheck {
  const displayName = input.name.split(/[\\/]/).pop()?.trim() || input.name || 'file'
  if (input.isDirectory) {
    return {
      ok: false,
      name: displayName,
      reason: `Cannot attach "${displayName}": folders cannot be sent.`,
    }
  }
  const safeName = sanitizeAttachmentName(input.name, input.type)
  if (safeName === null) {
    return {
      ok: false,
      name: displayName,
      reason: `Cannot attach "${displayName}": the file name is not valid.`,
    }
  }
  const mime = normalizeMime(input.type)
  const ext = extensionOf(safeName)

  let kind: ChatAttachmentKind
  let normalizedMime: string
  if (mime !== '' && mime !== 'application/octet-stream') {
    if (IMAGE_MIMES.has(mime)) {
      kind = 'image'
      normalizedMime = mime
    } else if (mime === 'application/pdf') {
      kind = 'file'
      normalizedMime = 'application/pdf'
    } else if (mime.startsWith('text/') || TEXT_MIMES.has(mime)) {
      kind = 'file'
      normalizedMime = mime
    } else {
      return {
        ok: false,
        name: safeName,
        reason: `The agent cannot read "${safeName}" (${mime}). Send a picture (PNG, JPEG, GIF, WebP), a PDF, or a text file.`,
      }
    }
  } else if (ext === 'png' || ext === 'jpg' || ext === 'jpeg' || ext === 'gif' || ext === 'webp') {
    kind = 'image'
    normalizedMime = ext === 'jpg' ? 'image/jpeg' : `image/${ext}`
  } else if (ext === 'pdf') {
    kind = 'file'
    normalizedMime = 'application/pdf'
  } else if ((ext !== null && TEXT_EXTENSIONS.has(ext)) || (ext === null && isBareTextName(safeName))) {
    kind = 'file'
    normalizedMime = 'text/plain'
  } else {
    return {
      ok: false,
      name: safeName,
      reason: `The agent cannot read "${safeName}" (unsupported file type). Send a picture (PNG, JPEG, GIF, WebP), a PDF, or a text file.`,
    }
  }

  const limit = kind === 'image' ? MAX_IMAGE_BYTES : MAX_FILE_BYTES
  if (input.size > limit) {
    const what = kind === 'image' ? 'pictures' : 'files'
    return {
      ok: false,
      name: safeName,
      reason: `"${safeName}" is ${formatBytes(input.size)}, which is over the ${formatBytes(limit)} limit for ${what}.`,
    }
  }
  if (input.batchBytes !== undefined && input.batchBytes + input.size > MAX_BATCH_BYTES) {
    return {
      ok: false,
      name: safeName,
      reason: `Adding "${safeName}" brings the attached files to ${formatBytes(input.batchBytes + input.size)}, which is over the ${formatBytes(MAX_BATCH_BYTES)} limit for one message.`,
    }
  }

  return { ok: true, name: safeName, kind, mimeType: normalizedMime }
}

/**
 * Checks leading bytes of a non-image, non-PDF attachment for NUL bytes (matching
 * `host/src/attachments.rs::check_not_binary_text`). Returns a refusal reason, or `null` when allowed.
 */
export function checkNotBinaryTextBytes(
  name: string,
  kind: ChatAttachmentKind,
  mimeType: string,
  bytes: Uint8Array,
): string | null {
  if (kind === 'image' || mimeType === 'application/pdf') return null
  const sampleLen = Math.min(bytes.length, BINARY_SNIFF_BYTES)
  for (let i = 0; i < sampleLen; i++) {
    if (bytes[i] === 0) {
      return `The agent cannot read "${name}": it looks like a binary file, not plain text.`
    }
  }
  return null
}

/** Sniffs the first `BINARY_SNIFF_BYTES` of a browser File for NUL bytes when it is a text attachment. */
export async function checkNotBinaryText(
  file: File,
  name: string,
  kind: ChatAttachmentKind,
  mimeType: string,
): Promise<string | null> {
  if (kind === 'image' || mimeType === 'application/pdf') return null
  const head = new Uint8Array(await file.slice(0, BINARY_SNIFF_BYTES).arrayBuffer())
  return checkNotBinaryTextBytes(name, kind, mimeType, head)
}

/** Extracts file entries from a drag/drop or paste DataTransfer, flagging directories when reported. */
export function filesFromDataTransfer(dataTransfer: DataTransfer | null | undefined): RawAttachmentEntry[] {
  if (dataTransfer == null) return []
  const entries: RawAttachmentEntry[] = []
  if (dataTransfer.items && dataTransfer.items.length > 0) {
    for (let i = 0; i < dataTransfer.items.length; i++) {
      const item = dataTransfer.items[i]!
      if (item.kind !== 'file') continue
      const entry = typeof item.webkitGetAsEntry === 'function' ? item.webkitGetAsEntry() : null
      const file = item.getAsFile()
      if (file !== null) {
        entries.push({ file, isDirectory: entry?.isDirectory === true })
      } else if (entry?.isDirectory) {
        entries.push({ file: new File([], entry.name), isDirectory: true })
      }
    }
    if (entries.length > 0) return entries
  }
  if (dataTransfer.files && dataTransfer.files.length > 0) {
    for (let i = 0; i < dataTransfer.files.length; i++) {
      entries.push({ file: dataTransfer.files[i]!, isDirectory: false })
    }
  }
  return entries
}

/** True when a drag event carries files (rather than selected text). */
export function hasDraggedFiles(dataTransfer: DataTransfer | null | undefined): boolean {
  if (dataTransfer == null) return false
  return Array.from(dataTransfer.types ?? []).includes('Files')
}

/** Summarizes attached filenames for fallback display when a message has no text. */
export function attachmentsSummary(attachments: readonly ChatAttachment[]): string {
  return attachments.map((attachment) => attachment.name).join(', ')
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = ''
  const chunk = 0x8000
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk))
  }
  return btoa(binary)
}

/** Encodes a browser attachment's bytes as standard base64 for `run.intervene`. */
export async function readAttachmentBase64(attachment: ChatAttachment): Promise<string> {
  if (attachment.file === undefined) {
    throw new Error(`No file data available for "${attachment.name}"`)
  }
  const bytes = new Uint8Array(await attachment.file.arrayBuffer())
  return bytesToBase64(bytes)
}

/** Reads an image file as a CSP-safe `data:` URL for thumbnails (`img-src 'self' data:`). */
export async function readImageDataUrl(file: File, mimeType: string): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer())
  return `data:${mimeType};base64,${bytesToBase64(bytes)}`
}

/** Estimates the UTF-8 byte length of a `run.intervene` JSON-RPC request line (with id framing headroom). */
export function estimateInterveneBytes(params: {
  readonly run: string
  readonly phase: string
  readonly note: string
  readonly attachments?: readonly {
    readonly name: string
    readonly mime_type: string
    readonly data_base64: string
  }[]
}): number {
  const envelope = JSON.stringify({
    jsonrpc: '2.0',
    id: 999999999999,
    method: 'run.intervene',
    params,
  })
  return new TextEncoder().encode(envelope).length + 64
}

export interface ParsedAttachedItem {
  readonly name: string
  readonly kind: ChatAttachmentKind
  readonly path: string
}

export interface ParsedAttachedNote {
  readonly attachments: readonly ParsedAttachedItem[]
  readonly body: string
}

const ATTACHED_HEADERS = [
  'Attached files:\n',
  'Attached files (open copied attachments with the Read tool; shell/Bash access to staged attachments is restricted):\n',
] as const
const ATTACHED_LINE = /^- (.+?) \((image|file)\): (.+)$/

/** Parses a transcript note formatted by `host/src/attachments.rs::format_note_with_attachments`. */
export function parseAttachedNote(text: string): ParsedAttachedNote | null {
  const header = ATTACHED_HEADERS.find((prefix) => text.startsWith(prefix))
  if (header === undefined) return null
  const rest = text.slice(header.length)
  const splitAt = rest.indexOf('\n\n')
  const listText = splitAt >= 0 ? rest.slice(0, splitAt) : rest
  const body = splitAt >= 0 ? rest.slice(splitAt + 2) : ''
  const lines = listText.split('\n')
  if (lines.length === 0) return null
  const attachments: ParsedAttachedItem[] = []
  for (const line of lines) {
    const match = ATTACHED_LINE.exec(line)
    if (match === null) return null
    attachments.push({ name: match[1]!, kind: match[2] as ChatAttachmentKind, path: match[3]! })
  }
  return { attachments, body }
}

/** True when `mine` matches the daemon-formatted version of `body` and `attachments`. */
export function matchesSentAttachmentNote(
  mine: string,
  body: string,
  attachments: readonly ChatAttachment[],
): boolean {
  if (attachments.length === 0) return false
  const parsed = parseAttachedNote(mine)
  if (parsed === null || parsed.body !== body.trim()) return false
  if (parsed.attachments.length !== attachments.length) return false
  return parsed.attachments.every(
    (item, index) => item.name === attachments[index]!.name && item.kind === attachments[index]!.kind,
  )
}

/** Revokes a `blob:` object URL if present. `data:` URLs are ignored safely. */
export function revokePreview(attachment: Pick<ChatAttachment, 'previewUrl'>): void {
  if (
    attachment.previewUrl !== undefined &&
    attachment.previewUrl.startsWith('blob:') &&
    typeof URL.revokeObjectURL === 'function'
  ) {
    URL.revokeObjectURL(attachment.previewUrl)
  }
}
