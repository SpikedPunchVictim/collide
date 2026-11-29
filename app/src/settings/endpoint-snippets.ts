// The snippets of the endpoint card (ts-0211-xg; 0.7, Snippets for external clients; note 57 of the board mock): what a
// person pastes into a client they run so that it calls Collide's endpoint. The window makes them, from the URL and the
// token `ui_tools.token` returns, so the token crosses the wire once and not inside four strings. Collide writes to no
// client's settings: these are text to copy. The module holds no React and no owner, so a test imports it alone.
export type SnippetKind = 'claude' | 'json' | 'opencode' | 'url'

export const SNIPPETS: readonly { readonly kind: SnippetKind; readonly label: string }[] = [
  { kind: 'claude', label: 'Claude Code' },
  { kind: 'json', label: 'JSON' },
  { kind: 'opencode', label: 'opencode' },
  { kind: 'url', label: 'Address only' },
]

const DOT = '•'

/** The token as the card shows it until Reveal: its first 3 and last 4 characters; a short token is hidden whole. */
export function maskToken(token: string): string {
  if (token.length < 16) return DOT.repeat(18)
  return `${token.slice(0, 3)}${DOT.repeat(18)}${token.slice(-4)}`
}

/** What a token of ours is made of (hex): a shell reads it inside double quotes without a second look. */
const PLAIN = /^[A-Za-z0-9._~+/=:-]*$/

/** The header as one shell word: in the double quotes of the plan for a plain token, else in single quotes. */
function headerWord(token: string): string {
  const header = `Authorization: Bearer ${token}`
  return PLAIN.test(token) ? `"${header}"` : `'${header.replaceAll("'", `'\\''`)}'`
}

const headers = (token: string) => ({ Authorization: `Bearer ${token}` })

/**
 * The snippet of `kind` for `url` and `token`. A token is text a client of ours sends back, so a character that a
 * format must quote is quoted: the shell word, the JSON string, the URL's path segment.
 */
export function snippet(kind: SnippetKind, url: string, token: string): string {
  switch (kind) {
    case 'claude':
      return `claude mcp add --transport http collide ${url} --header ${headerWord(token)}`
    case 'json':
      return JSON.stringify({ mcpServers: { collide: { type: 'http', url, headers: headers(token) } } }, null, 2)
    case 'opencode':
      return JSON.stringify({ mcp: { collide: { type: 'remote', url, headers: headers(token) } } }, null, 2)
    case 'url':
      return `${url}/${encodeURIComponent(token)}`
  }
}
