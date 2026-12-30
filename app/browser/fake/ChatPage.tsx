// The shared chat on a page of its own (ts-0545-ch), for the browser tests. `window.collideChat` lets a test answer.
import { useEffect, useRef, useState } from 'react'
import { attachmentsSummary, type ChatAttachment } from '../../src/chat/attachments.ts'
import { Chat } from '../../src/chat/Chat.tsx'
import type { ChatTurn } from '../../src/chat/turns.ts'

type SendMode = 'accept' | 'reject' | 'false' | 'sync-false' | 'hold'

interface SentAttachmentInfo {
  readonly name: string
  readonly kind: string
  readonly mimeType: string
  readonly size: number
}

declare global {
  interface Window {
    collideChat: {
      reply(text: string): void
      sent(): string[]
      sentAttachments(): SentAttachmentInfo[][]
      setTurns(turns: ChatTurn[]): void
      setDraft(draft: string): void
      setNextTurnId(id: string | null): void
      setSendMode(mode: SendMode): void
      settlePending(ok: boolean): void
    }
  }
}

const sent: string[] = []
const sentAttachments: SentAttachmentInfo[][] = []

const sample = (n: number): ChatTurn => ({
  id: `t${n}`,
  mine: `Question ${n}`,
  at: '10:04',
  reply: `Answer ${n}.\n\n${'It reads the plan, then says what it found. '.repeat(3 + (n % 5) * 4)}`,
  work: { ms: 95_000, costUsd: 0.31, steps: ['Read core/src/pack.rs', 'Searched for "phase"'] },
})

export function ChatPage({ count }: { count: number }) {
  const [turns, setTurns] = useState(() => Array.from({ length: count }, (_, index) => sample(index + 1)))
  const [draft, setDraft] = useState('')
  const nextTurnIdRef = useRef<string | null>(null)
  const sendModeRef = useRef<SendMode>('accept')
  const pendingRef = useRef<{
    text: string
    attachments: readonly ChatAttachment[]
    resolve: (ok: boolean) => void
    reject: (reason: unknown) => void
  } | null>(null)

  const accept = (text: string, attachments: readonly ChatAttachment[] = []) => {
    sent.push(text)
    sentAttachments.push(
      attachments.map(({ name, kind, mimeType, size }) => ({ name, kind, mimeType, size })),
    )
    const override = nextTurnIdRef.current
    nextTurnIdRef.current = null
    const mine = text === '' && attachments.length > 0 ? attachmentsSummary(attachments) : text
    setTurns((was) => [...was, { id: override ?? `s${was.length}`, mine, reply: null }])
    setDraft('')
  }

  useEffect(() => {
    window.collideChat = {
      sent: () => [...sent],
      sentAttachments: () => sentAttachments.map((batch) => [...batch]),
      reply: (text) =>
        setTurns((was) =>
          was.at(-1)?.reply === null
            ? [...was.slice(0, -1), { ...was.at(-1)!, reply: text }]
            : [...was, { id: `r${was.length}`, mine: null, reply: text }],
        ),
      setTurns: (next) => setTurns(next),
      setDraft: (next) => setDraft(next),
      setNextTurnId: (id) => {
        nextTurnIdRef.current = id
      },
      setSendMode: (mode) => {
        sendModeRef.current = mode
      },
      settlePending: (ok) => {
        const pending = pendingRef.current
        if (pending === null) return
        pendingRef.current = null
        if (ok) {
          accept(pending.text, pending.attachments)
          pending.resolve(true)
        } else {
          pending.reject(new Error('send failed'))
        }
      },
    }
  }, [])
  return (
    <main className="flex h-dvh flex-col">
      <Chat
        label="Talk with the agent"
        hint="Ask for anything"
        turns={turns}
        draft={draft}
        onDraft={setDraft}
        empty={<p>Nothing said yet</p>}
        onSend={(text, attachments = []) => {
          const mode = sendModeRef.current
          if (mode === 'reject') return Promise.reject(new Error('send failed'))
          if (mode === 'false') return Promise.resolve(false)
          if (mode === 'sync-false') return false
          if (mode === 'hold') {
            return new Promise<boolean>((resolve, reject) => {
              pendingRef.current = { text, attachments, resolve, reject }
            })
          }
          accept(text, attachments)
        }}
      />
    </main>
  )
}
