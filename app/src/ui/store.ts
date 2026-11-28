// The window's one UI state, held outside React so the tool handler and the pages see the same value (0.15). It is a
// small store over the reducer: `dispatch` applies an action, `subscribe` is what `useSyncExternalStore` takes. Nothing
// here imports React.
import type { ActionResult, UiAction } from './actions.ts'
import { applyAction } from './reducer.ts'
import { type UiState, initialState } from './state.ts'

export interface UiStore {
  readonly get: () => UiState
  /** Applies the action to the live state, tells the listeners when the state changed, and gives the result. */
  readonly dispatch: (action: UiAction) => ActionResult
  readonly subscribe: (listener: () => void) => () => void
}

export function createUiStore(initial: UiState = initialState()): UiStore {
  let state = initial
  const listeners = new Set<() => void>()
  return {
    get: () => state,
    dispatch(action) {
      const result = applyAction(state, action)
      if (result.state !== state) {
        state = result.state
        for (const listener of [...listeners]) listener()
      }
      return result
    },
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
  }
}
