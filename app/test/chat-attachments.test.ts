// File and picture attachment rules in the shared chat (ts-0548-at).
import { describe, expect, test } from 'vitest'
import {
  attachmentsSummary,
  base64EncodedBytes,
  BINARY_SNIFF_BYTES,
  checkAttachment,
  checkNotBinaryText,
  checkNotBinaryTextBytes,
  estimateInterveneBytes,
  formatBytes,
  matchesSentAttachmentNote,
  MAX_BATCH_BYTES,
  MAX_FILE_BYTES,
  MAX_IMAGE_BYTES,
  MAX_RPC_BYTES,
  parseAttachedNote,
  revokePreview,
  sanitizeAttachmentName,
} from '../src/chat/attachments.ts'

describe('checkAttachment', () => {
  test('accepts supported pictures, PDFs, text files, and known bare text names', () => {
    expect(checkAttachment({ name: 'shot.png', type: 'image/png', size: 1024 })).toEqual({
      ok: true,
      name: 'shot.png',
      kind: 'image',
      mimeType: 'image/png',
    })
    expect(checkAttachment({ name: 'photo.JPG', type: '', size: 2048 })).toEqual({
      ok: true,
      name: 'photo.JPG',
      kind: 'image',
      mimeType: 'image/jpeg',
    })
    expect(checkAttachment({ name: 'anim.gif', type: 'image/gif', size: 100 })).toEqual({
      ok: true,
      name: 'anim.gif',
      kind: 'image',
      mimeType: 'image/gif',
    })
    expect(checkAttachment({ name: 'pic.webp', type: 'image/webp', size: 100 })).toEqual({
      ok: true,
      name: 'pic.webp',
      kind: 'image',
      mimeType: 'image/webp',
    })
    expect(checkAttachment({ name: 'spec.pdf', type: 'application/pdf', size: 4096 })).toEqual({
      ok: true,
      name: 'spec.pdf',
      kind: 'file',
      mimeType: 'application/pdf',
    })
    expect(checkAttachment({ name: 'main.rs', type: '', size: 512 })).toEqual({
      ok: true,
      name: 'main.rs',
      kind: 'file',
      mimeType: 'text/plain',
    })
    expect(checkAttachment({ name: 'data.json', type: 'application/json', size: 256 })).toEqual({
      ok: true,
      name: 'data.json',
      kind: 'file',
      mimeType: 'application/json',
    })
    expect(checkAttachment({ name: 'Dockerfile', type: '', size: 120 })).toEqual({
      ok: true,
      name: 'Dockerfile',
      kind: 'file',
      mimeType: 'text/plain',
    })
    expect(checkAttachment({ name: 'icon.svg', type: 'image/svg+xml', size: 128 })).toEqual({
      ok: true,
      name: 'icon.svg',
      kind: 'file',
      mimeType: 'image/svg+xml',
    })
  })

  test('sniffs leading bytes of text and SVG attachments for NUL bytes', async () => {
    const nulInsideWindow = new Uint8Array([0x61, 0x62, 0x00, 0x63])
    expect(checkNotBinaryTextBytes('fake.txt', 'file', 'text/plain', nulInsideWindow)).toBe(
      'The agent cannot read "fake.txt": it looks like a binary file, not plain text.',
    )
    expect(checkNotBinaryTextBytes('fake.svg', 'file', 'image/svg+xml', nulInsideWindow)).toBe(
      'The agent cannot read "fake.svg": it looks like a binary file, not plain text.',
    )
    expect(checkNotBinaryTextBytes('shot.png', 'image', 'image/png', nulInsideWindow)).toBeNull()
    expect(checkNotBinaryTextBytes('spec.pdf', 'file', 'application/pdf', nulInsideWindow)).toBeNull()

    const nulBeyondWindow = new Uint8Array(BINARY_SNIFF_BYTES + 1).fill(0x61)
    nulBeyondWindow[BINARY_SNIFF_BYTES] = 0
    expect(checkNotBinaryTextBytes('tail.txt', 'file', 'text/plain', nulBeyondWindow)).toBeNull()

    const fakeFile = new File([nulInsideWindow], 'fake.txt', { type: 'text/plain' })
    expect(await checkNotBinaryText(fakeFile, 'fake.txt', 'file', 'text/plain')).toContain('binary file')
    const svgFile = new File(['<svg></svg>'], 'icon.svg', { type: 'image/svg+xml' })
    expect(await checkNotBinaryText(svgFile, 'icon.svg', 'file', 'image/svg+xml')).toBeNull()
    const binarySvg = new File([new Uint8Array([0x3c, 0x73, 0x00, 0x3e])], 'bad.svg', { type: 'image/svg+xml' })
    expect(await checkNotBinaryText(binarySvg, 'bad.svg', 'file', 'image/svg+xml')).toContain('binary file')
  })

  test('names unnamed pasted pictures and files from MIME type', () => {
    expect(sanitizeAttachmentName('', 'image/png')).toBe('pasted-image.png')
    expect(sanitizeAttachmentName('', 'image/jpeg')).toBe('pasted-image.jpg')
    expect(sanitizeAttachmentName('', 'application/pdf')).toBe('pasted-file.pdf')
    expect(sanitizeAttachmentName('', 'text/plain')).toBe('pasted-file.txt')
    expect(sanitizeAttachmentName('', 'application/zip')).toBeNull()
  })

  test('strips directory prefixes and refuses invalid names', () => {
    expect(sanitizeAttachmentName('/Users/me/Desktop/shot.png', 'image/png')).toBe('shot.png')
    expect(sanitizeAttachmentName('C:\\Temp\\note.txt', 'text/plain')).toBe('note.txt')
    expect(sanitizeAttachmentName('..', 'text/plain')).toBeNull()
    expect(sanitizeAttachmentName('.', 'text/plain')).toBeNull()
    expect(sanitizeAttachmentName('bad\x00name.txt', 'text/plain')).toBeNull()
  })

  test('refuses folders, unsupported types, and oversized files with reasons', () => {
    const folder = checkAttachment({ name: 'src', type: '', size: 0, isDirectory: true })
    expect(folder.ok).toBe(false)
    if (!folder.ok) expect(folder.reason).toContain('folders')

    const video = checkAttachment({ name: 'clip.mp4', type: 'video/mp4', size: 100 })
    expect(video.ok).toBe(false)
    if (!video.ok) {
      expect(video.reason).toContain('clip.mp4')
      expect(video.reason).toContain('video/mp4')
    }

    const exe = checkAttachment({ name: 'tool.exe', type: 'application/octet-stream', size: 100 })
    expect(exe.ok).toBe(false)
    if (!exe.ok) expect(exe.reason).toContain('unsupported file type')

    const bigImg = checkAttachment({ name: 'huge.png', type: 'image/png', size: MAX_IMAGE_BYTES + 1 })
    expect(bigImg.ok).toBe(false)
    if (!bigImg.ok) {
      expect(bigImg.reason).toContain('huge.png')
      expect(bigImg.reason).toContain('5.0 MB')
    }

    const bigFile = checkAttachment({ name: 'huge.log', type: 'text/plain', size: MAX_FILE_BYTES + 1 })
    expect(bigFile.ok).toBe(false)
    if (!bigFile.ok) {
      expect(bigFile.reason).toContain('huge.log')
      expect(bigFile.reason).toContain('5.0 MB')
    }

    const batchOver = checkAttachment({
      name: 'second.png',
      type: 'image/png',
      size: 3 * 1024 * 1024,
      batchBytes: 3 * 1024 * 1024,
    })
    expect(batchOver.ok).toBe(false)
    if (!batchOver.ok) {
      expect(batchOver.reason).toContain('second.png')
      expect(batchOver.reason).toContain('5.0 MB')
    }
  })

  test('limits fit within the daemon RPC line limit after base64 encoding', () => {
    expect(MAX_FILE_BYTES).toBe(5 * 1024 * 1024)
    expect(MAX_BATCH_BYTES).toBe(5 * 1024 * 1024)
    expect(base64EncodedBytes(MAX_BATCH_BYTES)).toBeLessThan(MAX_RPC_BYTES)
    const wire = estimateInterveneBytes({
      run: 'run-1',
      phase: 'build',
      note: 'check this',
      attachments: [
        { name: 'shot.png', mime_type: 'image/png', data_base64: 'A'.repeat(base64EncodedBytes(MAX_BATCH_BYTES)) },
      ],
    })
    expect(wire).toBeLessThan(MAX_RPC_BYTES)
  })

  test('parses and matches daemon format_note_with_attachments output', () => {
    const withNote =
      'Attached files:\n- shot.png (image): /data/attachments/r1/m1/shot.png\n- my report (v2).pdf (file): /data/attachments/r1/m1/my report (v2).pdf\n\nPlease check these'
    expect(parseAttachedNote(withNote)).toEqual({
      attachments: [
        { name: 'shot.png', kind: 'image', path: '/data/attachments/r1/m1/shot.png' },
        { name: 'my report (v2).pdf', kind: 'file', path: '/data/attachments/r1/m1/my report (v2).pdf' },
      ],
      body: 'Please check these',
    })

    const attachments = [
      { id: 'a0', name: 'shot.png', kind: 'image' as const, mimeType: 'image/png', size: 10 },
      { id: 'a1', name: 'my report (v2).pdf', kind: 'file' as const, mimeType: 'application/pdf', size: 20 },
    ]
    expect(matchesSentAttachmentNote(withNote, 'Please check these', attachments)).toBe(true)
    expect(matchesSentAttachmentNote(withNote, 'Different note', attachments)).toBe(false)

    const emptyNote = 'Attached files:\n- shot.png (image): /data/attachments/r1/m1/shot.png'
    expect(parseAttachedNote(emptyNote)).toEqual({
      attachments: [{ name: 'shot.png', kind: 'image', path: '/data/attachments/r1/m1/shot.png' }],
      body: '',
    })
    expect(matchesSentAttachmentNote(emptyNote, '', [attachments[0]!])).toBe(true)

    const multiline = 'Attached files:\n- error.log (file): /data/attachments/r1/m1/error.log\n\nFirst\n\nSecond'
    expect(parseAttachedNote(multiline)?.body).toBe('First\n\nSecond')

    expect(parseAttachedNote('Normal message mentioning Attached files:')).toBeNull()
    expect(parseAttachedNote('Attached files:\nnot a bullet')).toBeNull()

    const copiedHeader =
      'Attached files (open copied attachments with the Read tool; shell/Bash access to staged attachments is restricted):'
    const copiedWithNote = `${copiedHeader}\n- shot.png (image): /data/attachments/r1/m1/shot.png\n- my report (v2).pdf (file): /data/attachments/r1/m1/my report (v2).pdf\n\nPlease check these`
    expect(parseAttachedNote(copiedWithNote)).toEqual({
      attachments: [
        { name: 'shot.png', kind: 'image', path: '/data/attachments/r1/m1/shot.png' },
        { name: 'my report (v2).pdf', kind: 'file', path: '/data/attachments/r1/m1/my report (v2).pdf' },
      ],
      body: 'Please check these',
    })
    expect(matchesSentAttachmentNote(copiedWithNote, 'Please check these', attachments)).toBe(true)
    expect(matchesSentAttachmentNote(copiedWithNote, 'Different note', attachments)).toBe(false)

    const copiedEmptyNote = `${copiedHeader}\n- shot.png (image): /data/attachments/r1/m1/shot.png`
    expect(parseAttachedNote(copiedEmptyNote)).toEqual({
      attachments: [{ name: 'shot.png', kind: 'image', path: '/data/attachments/r1/m1/shot.png' }],
      body: '',
    })
    expect(matchesSentAttachmentNote(copiedEmptyNote, '', [attachments[0]!])).toBe(true)

    const copiedMultiline = `${copiedHeader}\n- error.log (file): /data/attachments/r1/m1/error.log\n\nFirst\n\nSecond`
    expect(parseAttachedNote(copiedMultiline)?.body).toBe('First\n\nSecond')

    expect(parseAttachedNote(`Normal message mentioning ${copiedHeader}`)).toBeNull()
    expect(parseAttachedNote(`${copiedHeader}\nnot a bullet`)).toBeNull()

    // Data URLs are safe no-ops for revokePreview.
    expect(() => revokePreview({ previewUrl: 'data:image/png;base64,AAAA' })).not.toThrow()
  })

  test('formats byte sizes and attachment summaries', () => {
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(2048)).toBe('2.0 KB')
    expect(formatBytes(15 * 1024)).toBe('15 KB')
    expect(formatBytes(5 * 1024 * 1024)).toBe('5.0 MB')
    expect(
      attachmentsSummary([
        { id: 'a0', name: 'shot.png', kind: 'image', mimeType: 'image/png', size: 10 },
        { id: 'a1', name: 'error.log', kind: 'file', mimeType: 'text/plain', size: 20 },
      ]),
    ).toBe('shot.png, error.log')
  })
})
