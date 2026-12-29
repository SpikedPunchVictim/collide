// A titled part of an open plan, and the look of a name in it that opens an item.
import type { ReactNode } from 'react'

export const linkClass =
  'cursor-pointer text-left hover:underline focus-visible:outline-2 focus-visible:outline-ring'

export function Part({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section aria-label={title} className="flex flex-col gap-1.5">
      <h3 className="font-semibold">{title}</h3>
      {children}
    </section>
  )
}
