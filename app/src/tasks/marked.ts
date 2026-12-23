// The tasks an agent marked (`highlight`, 0.11; note 53 of the board mock), by task key, for the cards to ring. A
// context, so the columns need no prop for it; the Tasks page provides it from the window's UI state.
import { createContext } from 'react'

export const NOT_MARKED: ReadonlySet<string> = new Set()

export const MarkedContext = createContext<ReadonlySet<string>>(NOT_MARKED)
