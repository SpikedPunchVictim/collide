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
  /** Object URL for picture thumbnails. */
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

/** Maximum size of one attached picture (5 MiB, matching host/src/attachments.rs). */
export const MAX_IMAGE_BYTES = 5 * 1024 * 1024

/** Maximum size of one attached file (10 MiB, matching host/src/attachments.rs). */
export const MAX_FILE_BYTES = 10 * 1024 * 1024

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

  return { ok: true, name: safeName, kind, mimeType: normalizedMime }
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

/** Encodes a browser attachment's bytes as standard base64 for `run.intervene`. */
export async function readAttachmentBase64(attachment: ChatAttachment): Promise<string> {
  if (attachment.file === undefined) {
    throw new Error(`No file data available for "${attachment.name}"`)
  }
  const bytes = new Uint8Array(await attachment.file.arrayBuffer())
  let binary = ''
  const chunk = 0x8000
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk))
  }
  return btoa(binary)
}

/** Revokes an object URL if present. */
export function revokePreview(attachment: Pick<ChatAttachment, 'previewUrl'>): void {
  if (attachment.previewUrl !== undefined && typeof URL.revokeObjectURL === 'function') {
    URL.revokeObjectURL(attachment.previewUrl)
  }
}
