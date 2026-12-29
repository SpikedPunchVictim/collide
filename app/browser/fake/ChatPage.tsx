// The shared chat on a page of its own (ts-0545-ch), for the browser tests. `window.collideChat` lets a test answer.
import { useEffect, useState } from 'react'
import { Chat } from '../../src/chat/Chat.tsx'
import type { ChatTurn } from '../../src/chat/turns.ts'

declare global {
  interface Window {
    collideChat: {
      reply(text: string): void
      sent(): string[]
      setTurns(turns: ChatTurn[]): void
      setDraft(draft: string): void
    }
  }
}

const sent: string[] = []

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
  useEffect(() => {
    window.collideChat = {
      sent: () => [...sent],
      reply: (text) =>
        setTurns((was) =>
          was.at(-1)?.reply === null
            ? [...was.slice(0, -1), { ...was.at(-1)!, reply: text }]
            : [...was, { id: `r${was.length}`, mine: null, reply: text }],
        ),
      setTurns: (next) => setTurns(next),
      setDraft: (next) => setDraft(next),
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
        onSend={(text) => {
          sent.push(text)
          setTurns((was) => [...was, { id: `s${was.length}`, mine: text, reply: null }])
          setDraft('')
        }}
      />
    </main>
  )
}
