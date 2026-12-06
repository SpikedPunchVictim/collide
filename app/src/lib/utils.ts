import { type ClassValue, clsx } from 'clsx'
import { twMerge } from 'tailwind-merge'

/** shadcn's class helper: `clsx` joins the classes and `tailwind-merge` drops a Tailwind class a later one overrides. */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs))
}

/** A card at rest has a border only; under the pointer it lifts with a small shadow, over 200 ms (note 83). */
export const LIFT = cn(
  'transition-[border-color,box-shadow] duration-(--dur-normal) ease-(--ease-in-out)',
  'hover:border-input hover:shadow-hover',
)
