// Light, dark, or as the system is (ts-0534-dm). The scheme is the `dark` class on the root; `index.css` has the colours.
// The choice is the person's and the machine's, not the repo's, so it is kept with the window's other state.
import type { FoldStore } from '../field/folds.ts'

export const APPEARANCE_KEY = 'collide.appearance'

export const APPEARANCES = [
  { id: 'system', word: 'Match my system' },
  { id: 'light', word: 'Always light' },
  { id: 'dark', word: 'Always dark' },
] as const

export type Appearance = (typeof APPEARANCES)[number]['id']

/** The choice kept. Anything else, or nothing, is the system's. */
export function readAppearance(store: Pick<FoldStore, 'getItem'>): Appearance {
  const kept = store.getItem(APPEARANCE_KEY)
  return kept === 'light' || kept === 'dark' ? kept : 'system'
}

export function isDark(choice: Appearance, systemIsDark: boolean): boolean {
  return choice === 'dark' || (choice === 'system' && systemIsDark)
}

const system = () => window.matchMedia('(prefers-color-scheme: dark)')

function draw(choice: Appearance): void {
  document.documentElement.classList.toggle('dark', isDark(choice, system().matches))
}

export function chooseAppearance(store: FoldStore, choice: Appearance): void {
  store.setItem(APPEARANCE_KEY, choice)
  draw(choice)
}

/** Draws the kept choice, and again each time the system changes. Gives what stops it. */
export function followAppearance(store: FoldStore): () => void {
  const redraw = () => draw(readAppearance(store))
  const query = system()
  redraw()
  query.addEventListener('change', redraw)
  return () => query.removeEventListener('change', redraw)
}
