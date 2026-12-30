// File and picture attachment rules in the shared chat (ts-0548-at).
import { describe, expect, test } from 'vitest'
import {
  attachmentsSummary,
  checkAttachment,
  formatBytes,
  MAX_FILE_BYTES,
  MAX_IMAGE_BYTES,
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
      expect(bigFile.reason).toContain('10.0 MB')
    }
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
