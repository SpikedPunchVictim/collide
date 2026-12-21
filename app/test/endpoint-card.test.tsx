import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { UiToolsStatusResultOutput } from '../src/owner/generated.ts'
import { EndpointCard } from '../src/settings/EndpointCard.tsx'
import type { EndpointState } from '../src/settings/endpoint-controller.ts'
import { rotateClients } from '../src/settings/endpoint-model.ts'
import { SNIPPETS, snippet } from '../src/settings/endpoint-snippets.ts'
import { parseSnippet } from './support/snippet-parse.ts'

// The endpoint card, drawn (ts-0211-xg; 0.7, Endpoint card; note 57 of the board mock): the address, the window, the
// last call, the clients seen as unverified, a port in use, the masked token and the snippets. Clicks and the Rotate
// window need Chrome: `browser/fake-agents.spec.ts` drives them over a fake owner, and
// `browser/bridge-endpoint.spec.ts` uses the snippets against the real endpoint. This is S6's "shows the endpoint and
// the copy-paste snippets for an external agent, as text", ported (its Agents page had no token).

const NOW = new Date(2026, 10, 29, 12, 0).getTime()
const at = (hour: number, minute: number, day = 29) => new Date(2026, 10, day, hour, minute).getTime()
const URL_ = 'http://127.0.0.1:47613/mcp'
const TOKEN = '5e0a9b7c41d2e8f6a3b1c93f9a0d4e7b2c8f1a6d3e9b5c7a4f2d8e1b6c0a9f37'
const noop = () => {}
const none = async () => null

const IDLE: UiToolsStatusResultOutput = { window: true, clients: [] }

function state(change: Partial<EndpointState> = {}, status: Partial<UiToolsStatusResultOutput> = {}): EndpointState {
  return {
    phase: 'ready',
    url: URL_,
    token: TOKEN,
    tokenError: null,
    revealed: false,
    snippet: 'claude',
    status: { ...IDLE, ...status },
    statusError: null,
    said: null,
    ...change,
  }
}

const card = (s: EndpointState) =>
  renderToString(<EndpointCard state={s} now={NOW} onReveal={noop} onChoose={noop} onRotate={none} />)

describe('the facts', () => {
  const html = card(state())

  test('names the card, the address and what it is for', () => {
    expect(html).toContain('aria-label="Collide&#x27;s endpoint"')
    expect(html).toContain('Where an agent calls Collide&#x27;s five tools.')
    expect(html).toContain(URL_)
  })

  test('says a window is connected, or that none is', () => {
    expect(html).toContain('Connected: this window')
    expect(card(state({}, { window: false }))).toContain('No window is open')
  })

  test('says there was no call yet, or the time, the tool and who made the last one', () => {
    expect(html).toContain('No call yet')
    const called = card(state({}, { lastCall: { atMs: at(9, 30), tool: 'set_view', caller: 'external' } }))
    expect(called).toContain('Today 09:30 · set_view · from a client you run')
    const asked = card(state({}, { lastCall: { atMs: at(9, 30, 28), tool: 'query', caller: 'test-ask-1' } }))
    expect(asked).toContain('Yesterday 09:30 · query · from the ask test-ask-1')
  })
})

describe('the clients seen', () => {
  const clients = [
    { name: 'acme-mcp', version: '0.4', atMs: at(9, 30) },
    { name: 'other', atMs: at(16, 20, 28) },
  ]

  test('each is named as it named itself, marked unverified, with when it was last seen', () => {
    const html = card(state({}, { clients }))
    expect(html).toContain('acme-mcp 0.4')
    expect(html).toContain('last seen Today 09:30')
    expect(html).toContain('other')
    expect(html).toContain('last seen Yesterday 16:20')
    expect(html.match(/the name it gave; unverified/g)).toHaveLength(2)
  })

  test('none seen says so', () => {
    expect(card(state())).toContain('No client has called yet.')
  })

  test('a name that is markup is text, and nothing it holds becomes an element', () => {
    const hostile = [{ name: '<img src=x onerror=alert(1)>', version: '"><script>1</script>', atMs: at(9, 30) }]
    const html = card(state({}, { clients: hostile }))
    expect(html).not.toContain('<img')
    expect(html).not.toContain('<script')
    expect(html).toContain('&lt;img src=x onerror=alert(1)&gt;')
  })
})

describe('a port in use', () => {
  const problem = 'the UI-tools endpoint cannot listen on port 47613: Address already in use. Something may hold it.'

  test('shows its text as an alert, with no address and no snippet to paste', () => {
    const html = card(state({ url: null }, { problem }))
    expect(html).toContain('role="alert"')
    expect(html).toContain(problem)
    expect(html).not.toContain('claude mcp add')
    expect(html).toContain('No snippet until the endpoint listens.')
  })

  test('says nothing of a problem when there is none', () => {
    expect(card(state())).not.toContain('cannot listen')
  })
})

describe('the token', () => {
  test('is masked, and the page holds no more of it than the mask does', () => {
    const html = card(state())
    expect(html).toContain(`${TOKEN.slice(0, 3)}${'•'.repeat(18)}${TOKEN.slice(-4)}`)
    expect(html).not.toContain(TOKEN.slice(3, -4))
    expect(html).toContain('Reveal the token')
    expect(html).toContain('Rotate the token…')
  })

  test('is whole after Reveal, which then offers Hide', () => {
    const html = card(state({ revealed: true }))
    expect(html).toContain(TOKEN)
    expect(html).toContain('Hide the token')
  })

  test('has a Copy for the token and a Copy for the snippet', () => {
    const html = card(state())
    expect(html).toContain('>Copy the token</button>')
    expect(html).toContain('>Copy the snippet</button>')
    expect(html).toContain('aria-label="Copy the token"')
    expect(html).toContain('aria-label="Copy the snippet, with the token in it"')
  })

  test('that the shell could not give is its words, and there is nothing to reveal, copy or rotate', () => {
    const html = card(state({ token: null, url: null, tokenError: 'the endpoint token is unavailable: locked' }))
    expect(html).toContain('the endpoint token is unavailable: locked')
    expect(html).not.toContain('aria-label="Copy the token"')
    expect(html).not.toContain('Reveal')
  })

  test('has the note beside Rotate: a pasted snippet puts the token in a file Collide does not control', () => {
    const html = card(state())
    expect(html).toContain('puts this token in that client&#x27;s own settings file, which Collide does not control.')
    expect(html).toContain('If that file leaks, rotate the token.')
    expect(html).toContain('Collide writes to no agent&#x27;s configuration.')
  })

  test('says what Rotate did, once it did', () => {
    const said = 'Rotated. The old token is refused from now on; the snippets show the new one.'
    expect(card(state({ said }))).toContain(said)
  })
})

describe('the snippets', () => {
  test('say what they are made from, and that Collide writes to no client settings', () => {
    const html = card(state())
    expect(html).toContain('Connect a client you run')
    expect(html).toContain('Made from this address and token.')
    expect(html).toContain('Collide writes to no client&#x27;s settings: you paste it.')
  })

  test('are chosen by four buttons, and the chosen one is pressed', () => {
    const html = card(state({ snippet: 'json' }))
    for (const { label } of SNIPPETS) expect(html).toContain(label)
    expect(html).toMatch(/aria-pressed="true"[^>]*>JSON</)
    expect(html).toMatch(/aria-pressed="false"[^>]*>Claude Code</)
  })

  test('show the chosen one as text with the address in it', () => {
    expect(card(state())).toContain('claude mcp add --transport http collide http://127.0.0.1:47613/mcp --header')
    const json = card(state({ snippet: 'json' }))
    expect(json).toContain('&quot;mcpServers&quot;')
    expect(card(state({ snippet: 'opencode' }))).toContain('&quot;remote&quot;')
  })

  test('hold the masked token until Reveal, and the real one, which a client can use, after it', () => {
    const masked = card(state({ snippet: 'url' }))
    expect(masked).not.toContain(TOKEN)
    const shown = card(state({ snippet: 'url', revealed: true }))
    expect(shown).toContain(`${URL_}/${TOKEN}`)
    for (const { kind } of SNIPPETS) {
      const html = card(state({ snippet: kind, revealed: true }))
      const text = snippet(kind, URL_, TOKEN)
      const escaped = text
        .replaceAll('&', '&amp;')
        .replaceAll('<', '&lt;')
        .replaceAll('"', '&quot;')
        .replaceAll("'", '&#x27;')
      expect(html, kind).toContain(escaped)
      expect(parseSnippet(kind, text), kind).toEqual({ url: URL_, token: TOKEN })
    }
  })

  test('an address that is only its path segment says the client need send no header', () => {
    expect(card(state({ snippet: 'url' }))).toContain('For a client that cannot send headers')
  })
})

describe('the words of the Rotate prompt', () => {
  test('name each client seen, with when, as the client named itself', () => {
    expect(
      rotateClients(
        [
          { name: 'acme-mcp', version: '0.4', atMs: at(9, 30) },
          { name: 'other', atMs: at(16, 20, 28) },
        ],
        NOW,
      ),
    ).toEqual(['acme-mcp 0.4: last seen Today 09:30', 'other: last seen Yesterday 16:20'])
  })

  test('are empty for none, so the prompt says none was seen', () => {
    expect(rotateClients([], NOW)).toEqual([])
  })
})

// The endpoint's reads as lists (ts-0310-dt; note 106).
describe('the endpoint as a list', () => {
  test('no client yet is the empty state, with when one shows', () => {
    const html = card(state())
    expect(html).toContain('<b class="font-semibold">No client has called yet.</b>')
    expect(html).toContain('A client shows here once it calls the endpoint with the token.')
  })

  test('a status read that failed keeps its words, in the error shape, with Retry when it can read again', () => {
    const failed = state({ statusError: 'the shell did not answer' })
    expect(card(failed)).toContain("Collide could not read the endpoint&#x27;s status.")
    expect(card(failed)).toContain('the shell did not answer')
    expect(card(failed)).not.toContain('>Retry<')
    const html = renderToString(
      <EndpointCard state={failed} now={NOW} onReveal={noop} onChoose={noop} onRotate={none} onRefresh={async () => {}} />,
    )
    expect(html).toMatch(/<button[^>]*>Retry<\/button>/)
  })

  test('loading draws its bars only once the delay is over', () => {
    const loading = state({ phase: 'loading' })
    expect(card(loading)).not.toContain('aria-busy')
    const html = renderToString(
      <EndpointCard state={loading} now={NOW} onReveal={noop} onChoose={noop} onRotate={none} loadingDelayMs={0} />,
    )
    expect(html).toContain('Loading the endpoint')
  })
})
