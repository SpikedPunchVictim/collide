import { useState } from 'react'
import { ChoiceGroup } from '@/components/choice-group'
import { useKeptStore } from '../defaults/mode.ts'
import { APPEARANCES, chooseAppearance, readAppearance } from '../lib/appearance.ts'

/** Light, dark, or as the system is. It takes effect at once, and is kept for this machine, not in a file. */
export function AppearanceChoice() {
  const store = useKeptStore(null)
  const [choice, setChoice] = useState(() => readAppearance(store))
  return (
    <div className="flex flex-wrap items-center gap-3 border-b p-4">
      <h2 className="font-medium">Appearance</h2>
      <ChoiceGroup
        label="Appearance"
        choices={APPEARANCES}
        chosen={choice}
        onChoose={(next) => {
          chooseAppearance(store, next)
          setChoice(next)
        }}
      />
    </div>
  )
}
