import { cn } from '@/lib/utils'

/** Buttons side by side of which one is pressed: the Tasks page's layouts, and which runs the Overview lists. */
export function ChoiceGroup<Id extends string>({
  label,
  choices,
  chosen,
  onChoose,
  className,
}: {
  label: string
  choices: readonly { readonly id: Id; readonly word: string }[]
  chosen: Id
  onChoose: (id: Id) => void
  className?: string
}) {
  return (
    <div role="group" aria-label={label} className={cn('inline-flex overflow-hidden rounded-md border', className)}>
      {choices.map((each) => (
        <button
          key={each.id}
          type="button"
          aria-pressed={each.id === chosen}
          onClick={() => onChoose(each.id)}
          className={cn(
            'cursor-pointer bg-card px-2.5 py-1 text-sm not-first:border-l',
            'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring',
            each.id === chosen && 'bg-primary/10 font-semibold text-primary',
          )}
        >
          {each.word}
        </button>
      ))}
    </div>
  )
}
