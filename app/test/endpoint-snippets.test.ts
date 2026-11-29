import { describe, expect, test } from 'vitest'
import { SNIPPETS, maskToken, snippet } from '../src/settings/endpoint-snippets.ts'
import { type Parsed, parseSnippet } from './support/snippet-parse.ts'

// The four snippets of the endpoint card (ts-0211-xg; 0.7, Snippets for external clients; note 57 of the board mock),
// made in the window from the URL and the token that `ui_tools.token` returns. Each is read back the way a client
// reads it. A token Collide makes is hex, so a token with a character a format must quote is an awkward one on purpose:
// the snippet is wrong if that token does not come back as it went in.

const URL_ = 'http://127.0.0.1:47613/mcp'
const TOKEN = '5e0a9b7c41d2e8f6a3b1c93f9a0d4e7b2c8f1a6d3e9b5c7a4f2d8e1b6c0a9f37'

const AWKWARD: readonly string[] = [
  'with space',
  'double"quote',
  "single'quote",
  'dollar$HOME',
  'back`tick`',
  'back\\slash',
  'bang!',
  'new\nline',
  'slash/inside',
  'percent%20',
  'hash#and?query=1',
  'amp&lt;<tag>',
  'tab\tinside',
  'café-\u{1f511}',
  "all: \" ' $ ` \\ ! / % # ?",
]

describe('the four snippets', () => {
  test('are Claude Code, JSON, opencode and the address with the token in it, in that order', () => {
    expect(SNIPPETS.map((each) => each.kind)).toEqual(['claude', 'json', 'opencode', 'url'])
    expect(SNIPPETS.map((each) => each.label)).toEqual(['Claude Code', 'JSON', 'opencode', 'Address only'])
  })

  test('the Claude Code one is the command of the plan, on one line', () => {
    expect(snippet('claude', URL_, TOKEN)).toBe(
      `claude mcp add --transport http collide ${URL_} --header "Authorization: Bearer ${TOKEN}"`,
    )
  })

  test('the JSON one is an mcpServers block of an http server with the bearer header', () => {
    expect(JSON.parse(snippet('json', URL_, TOKEN))).toEqual({
      mcpServers: {
        collide: { type: 'http', url: URL_, headers: { Authorization: `Bearer ${TOKEN}` } },
      },
    })
  })

  test('the opencode one is an mcp block of a remote server with the bearer header', () => {
    expect(JSON.parse(snippet('opencode', URL_, TOKEN))).toEqual({
      mcp: {
        collide: { type: 'remote', url: URL_, headers: { Authorization: `Bearer ${TOKEN}` } },
      },
    })
  })

  test('the address one has the token as its last path segment', () => {
    expect(snippet('url', URL_, TOKEN)).toBe(`${URL_}/${TOKEN}`)
  })

  test('each reads back to the URL and the token it was made from', () => {
    for (const { kind } of SNIPPETS) {
      expect(parseSnippet(kind, snippet(kind, URL_, TOKEN)), kind).toEqual({ url: URL_, token: TOKEN } satisfies Parsed)
    }
  })

  test.each(AWKWARD)('each reads back a token with characters that need quoting: %j', (token) => {
    for (const { kind } of SNIPPETS) {
      expect(parseSnippet(kind, snippet(kind, URL_, token)), kind).toEqual({ url: URL_, token })
    }
  })

  test('a token that is plain stays in the double quotes of the plan, and an awkward one is single-quoted', () => {
    expect(snippet('claude', URL_, TOKEN)).toContain(`"Authorization: Bearer ${TOKEN}"`)
    expect(snippet('claude', URL_, "it's")).toContain(`'Authorization: Bearer it'\\''s'`)
    expect(snippet('claude', URL_, '$(rm -rf x)')).not.toContain('"Authorization: Bearer $(')
  })

  test('hold nothing but the URL and the token, and write to no file', () => {
    for (const { kind } of SNIPPETS) expect(snippet(kind, URL_, TOKEN)).not.toMatch(/\.json|~\/|--scope/)
  })
})

describe('the mask', () => {
  test('keeps the first 3 and the last 4 characters of a token and hides the rest', () => {
    const masked = maskToken(TOKEN)
    expect(masked).toBe(`${TOKEN.slice(0, 3)}${'•'.repeat(18)}${TOKEN.slice(-4)}`)
    expect(masked).not.toContain(TOKEN.slice(3, -4))
  })

  test('hides a short token whole', () => {
    expect(maskToken('abcd1234')).toBe('•'.repeat(18))
    expect(maskToken('')).toBe('•'.repeat(18))
  })

  test('a snippet made from the masked token holds no more of the token than the mask does', () => {
    for (const { kind } of SNIPPETS) {
      const shown = snippet(kind, URL_, maskToken(TOKEN))
      expect(shown, kind).not.toContain(TOKEN)
      expect(shown, kind).not.toContain(TOKEN.slice(3, -4))
    }
  })
})
