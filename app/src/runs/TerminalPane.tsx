// An agent's terminal, drawn by xterm's DOM renderer (S2: as fast as WebGL here). Closing the pane detaches; the session
// goes on. xterm takes Tab for the agent, so Shift+Escape is the keyboard's way out.
import '@xterm/xterm/css/xterm.css'
import { FitAddon } from '@xterm/addon-fit'
import { type ITheme, Terminal } from '@xterm/xterm'
import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { ListState } from '../components/list-state.tsx'
import type { OwnerClient } from '../owner/index.ts'
import { strictDocument } from './strictDocument.ts'
import { openTerminal } from './terminal.ts'

export interface TerminalPaneProps {
  readonly owner: OwnerClient
  readonly run: string
  readonly phase: string
  /** What a screen reader calls it: "Terminal" when left out. */
  readonly name?: string
  /** The class of its height. */
  readonly height?: string
  /** Opens it again after a problem. */
  readonly onRetry?: () => void
  /** Words to type, unsent. */
  readonly say?: string | null
  /** The words are taken: they are typed once. */
  readonly onSaid?: () => void
  /** Detaches the terminal view without ending the session. */
  readonly onClose?: () => void
  /** Ends the take-over phase so its gates run. */
  readonly onEndTakeOver?: () => void
  /** Whether an End take-over request is currently in flight. */
  readonly ending?: boolean
}

/** The page's own colours. xterm needs plain values, so they are read from the element. */
function themeOf(element: Element): ITheme {
  const { color, backgroundColor } = getComputedStyle(element)
  return { background: backgroundColor, foreground: color, cursor: color, cursorAccent: backgroundColor }
}

/**
 * Opens `terminal` with every style it makes going through `own`. xterm 6.0.0 uses the global `document` in two places
 * whatever `documentOverride` says: the scrollbar's sheet, made during `open`, and the text's spans, made later by its
 * row factory. The version is pinned, and `fake-terminal.spec.ts` fails when an upgrade moves either.
 */
function openWith(terminal: Terminal, own: Document, element: HTMLElement) {
  document.createElement = own.createElement
  try {
    terminal.open(element)
  } finally {
    Reflect.deleteProperty(document, 'createElement')
  }
  type Inside = { _core: { _renderService: { _renderer: { value: { _rowFactory: { _document: Document } } } } } }
  ;(terminal as unknown as Inside)._core._renderService._renderer.value._rowFactory._document = own
}

export default function TerminalPane(props: TerminalPaneProps) {
  const { owner, run, phase, name = 'Terminal', height = 'h-96', onRetry, say = null, onSaid, onClose, onEndTakeOver, ending = false } = props
  const link = useRef<ReturnType<typeof openTerminal> | null>(null)
  const pane = useRef<HTMLElement>(null)
  const box = useRef<HTMLDivElement>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  useEffect(() => {
    const element = box.current
    if (element === null) return
    const own = strictDocument()
    const terminal = new Terminal({
      documentOverride: own,
      fontFamily: getComputedStyle(element).fontFamily,
      fontSize: 13,
      scrollback: 5000,
      theme: themeOf(element),
    })
    const fit = new FitAddon()
    terminal.loadAddon(fit)
    terminal.attachCustomKeyEventHandler((event) => {
      if (event.key !== 'Escape' || !event.shiftKey) return true
      if (event.type === 'keydown') pane.current?.focus()
      return false
    })
    openWith(terminal, own, element)
    fit.fit()
    const view = openTerminal(owner, { run, phase }, terminal, setProblem, setNotice)
    link.current = view
    const typing = terminal.onData((text) => view.type(text))
    const sizes = new ResizeObserver(() => {
      fit.fit()
      view.resized()
    })
    sizes.observe(element)
    const colours = new MutationObserver(() => {
      terminal.options.theme = themeOf(element)
    })
    colours.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] })
    return () => {
      colours.disconnect()
      sizes.disconnect()
      typing.dispose()
      view.close()
      link.current = null
      terminal.dispose()
    }
  }, [owner, run, phase])

  // After the effect above, so a new terminal is there to take them.
  useEffect(() => {
    if (say === null || link.current === null) return
    link.current.offer(say)
    onSaid?.()
  }, [say, onSaid])

  return (
    <section
      ref={pane}
      tabIndex={-1}
      aria-label={name}
      className="flex flex-col gap-2 rounded-lg border bg-card p-3 text-sm"
    >
      {notice === null ? null : (
        <p role="status" className="rounded-md border border-border bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground">
          {notice}
        </p>
      )}
      {problem === null ? null : (
        <ListState
          kind="error"
          title="The terminal is not connected."
          reason={problem}
          {...(onRetry === undefined ? {} : { onRetry })}
        />
      )}
      <div ref={box} className={cn('w-full overflow-hidden bg-card font-mono text-foreground', height)} />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="text-xs text-muted-foreground">
          Closing this leaves the session running. Shift+Escape takes the keyboard out of the terminal.
        </p>
        {onClose === undefined && onEndTakeOver === undefined ? null : (
          <div className="flex items-center gap-2">
            {onClose === undefined ? null : (
              <Button variant="outline" size="sm" onClick={onClose}>
                Close terminal
              </Button>
            )}
            {onEndTakeOver === undefined ? null : (
              <Button variant="destructive" size="sm" disabled={ending} onClick={onEndTakeOver}>
                {ending ? 'Ending…' : 'End take-over'}
              </Button>
            )}
          </div>
        )}
      </div>
    </section>
  )
}
