// A title band (ts-0306-ea; note 107 of the board mock): a strip at the top of a page with the page's name, one line of
// what it covers, and its main action at the right. It replaces the page's heading, runs the width of the page (the
// negative margins take back the padding of the frame's `main`) and scrolls with it. It has no way to be sticky.
import type { ReactNode, Ref } from 'react'

export interface TitleBandProps {
  /** The page's name: the page's one `<h1>`. */
  readonly name: string
  /** One line of what the page covers. */
  readonly scope: string
  /** The page's main action, drawn at the right. */
  readonly action?: ReactNode
  /** The heading's ref, for a page that moves the focus to its head. */
  readonly headingRef?: Ref<HTMLHeadingElement>
}

export function TitleBand({ name, scope, action, headingRef }: TitleBandProps) {
  return (
    <header className="-mx-4 -mt-4 mb-1 flex flex-wrap items-center gap-3 border-b bg-band px-6 py-3">
      <h1 ref={headingRef} tabIndex={-1} className="m-0 text-xl font-[650] outline-none">
        {name}
      </h1>
      <span className="text-sm text-muted-foreground">{scope}</span>
      {action === undefined ? null : (
        <>
          <span className="grow" />
          {action}
        </>
      )}
    </header>
  )
}
