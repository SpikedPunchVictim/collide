// The Try button at the end of an ask box's input row (ts-0233-tq), and the popover of examples behind it. The examples
// took a row of their own under the input, and the owner asked for that height back. Describe what to show and the Ask
// box draw the same thing, each with its own words, so this is one component and the boxes keep their lists.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'

export interface TryExamplesProps {
  readonly examples: readonly string[]
  /** Called after the popover has closed, with the words of the example that was chosen. */
  readonly onChoose: (example: string) => void
}

export function TryExamples({ examples, onChoose }: TryExamplesProps) {
  const [open, setOpen] = useState(false)
  const choose = (example: string) => {
    setOpen(false)
    onChoose(example)
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm">
          Try an example
        </Button>
      </PopoverTrigger>
      <PopoverContent aria-label="Examples to try" align="end" className="try-pop flex flex-col gap-0.5">
        {examples.map((example) => (
          <Button key={example} variant="ghost" size="sm" className="justify-start" onClick={() => choose(example)}>
            {example}
          </Button>
        ))}
      </PopoverContent>
    </Popover>
  )
}
