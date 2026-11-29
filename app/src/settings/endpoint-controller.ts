// The endpoint card's controller (ts-0211-xg; 0.7, Endpoint card): it reads the token and the URL once
// (`ui_tools.token`), and the status as often as the page asks (`ui_tools.status`: the window, the last call, the
// clients seen and a listener problem). Reveal and the choice of snippet are its state. Rotate is one call
// (`ui_tools.rotate`) that puts the new token in place of the old; the snippets are made from the token it holds
// (`endpoint-snippets.ts`), so the token crosses the wire once and each rotation brings one more. It holds no React,
// so a test drives it over a fake owner; `useEndpoint.ts` mounts it.
import type { UiToolsStatusResultOutput } from '../owner/generated.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type { SnippetKind } from './endpoint-snippets.ts'

export interface EndpointState {
  readonly phase: 'loading' | 'ready'
  /** `http://127.0.0.1:<port>/mcp`; null while the listener has no port, or before the token was read. */
  readonly url: string | null
  /** The endpoint token. It is drawn masked until Reveal, and it is in no log or record. */
  readonly token: string | null
  /** Why the token could not be read, in the shell's words. */
  readonly tokenError: string | null
  readonly revealed: boolean
  readonly snippet: SnippetKind
  readonly status: UiToolsStatusResultOutput | null
  /** Why the status could not be read; the last one read stays in `status`. */
  readonly statusError: string | null
  /** What the last Rotate did, in a sentence. */
  readonly said: string | null
}

export interface EndpointController {
  readonly get: () => EndpointState
  readonly subscribe: (listener: () => void) => () => void
  /** Reads the token, the URL and the status. */
  readonly load: () => Promise<void>
  /** Reads the status again: the page calls it on a timer. */
  readonly refresh: () => Promise<void>
  readonly reveal: (on: boolean) => void
  readonly choose: (kind: SnippetKind) => void
  /** Makes a new token, which ends every client of the old one. The shell's words when it was refused, or null. */
  readonly rotate: () => Promise<string | null>
}

export const ROTATED_WORDS = 'Rotated. The old token is refused from now on; the snippets show the new one.'

const START: EndpointState = {
  phase: 'loading',
  url: null,
  token: null,
  tokenError: null,
  revealed: false,
  snippet: 'claude',
  status: null,
  statusError: null,
  said: null,
}

export function createEndpoint(deps: { readonly owner: OwnerClient }): EndpointController {
  const { owner } = deps
  let state = START
  const listeners = new Set<() => void>()
  const set = (change: Partial<EndpointState>) => {
    state = { ...state, ...change }
    for (const listener of [...listeners]) listener()
  }

  async function readStatus(): Promise<Partial<EndpointState>> {
    try {
      return { status: await owner.rpc('ui_tools.status'), statusError: null }
    } catch (failure) {
      return { statusError: toOwnerError(failure).message }
    }
  }

  async function readToken(): Promise<Partial<EndpointState>> {
    try {
      const { token, url } = await owner.rpc('ui_tools.token')
      return { token, url: url ?? null, tokenError: null }
    } catch (failure) {
      return { token: null, url: null, tokenError: toOwnerError(failure).message }
    }
  }

  return {
    get: () => state,
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    async load() {
      const [token, status] = await Promise.all([readToken(), readStatus()])
      set({ ...token, ...status, phase: 'ready' })
    },
    async refresh() {
      set(await readStatus())
    },
    reveal(on) {
      set({ revealed: on })
    },
    choose(kind) {
      set({ snippet: kind })
    },
    async rotate() {
      set({ said: null })
      try {
        const { token } = await owner.rpc('ui_tools.rotate')
        set({ token, tokenError: null, said: ROTATED_WORDS })
      } catch (failure) {
        return toOwnerError(failure).message
      }
      return null
    },
  }
}
