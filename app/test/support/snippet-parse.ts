// Reads the URL and the token back out of a snippet of the endpoint card (ts-0211-xg), the way a client's own parser
// would: a shell reads the command, JSON.parse the two blocks, and a URL parser the address. Shared by the vitest tests
// and by the bridge spec, which uses what it reads against the real endpoint.
import type { SnippetKind } from '../../src/settings/endpoint-snippets.ts'

export interface Parsed {
  readonly url: string
  readonly token: string
}

/** The words of a POSIX shell line: single quotes are literal; in double quotes a backslash escapes `\ " $ \``. */
export function shellWords(line: string): string[] {
  const words: string[] = []
  let word: string | null = null
  let i = 0
  while (i < line.length) {
    const c = line[i]!
    if (c === "'") {
      const end = line.indexOf("'", i + 1)
      if (end < 0) throw new Error('an unclosed single quote')
      word = (word ?? '') + line.slice(i + 1, end)
      i = end + 1
    } else if (c === '"') {
      word ??= ''
      i += 1
      while (line[i] !== '"') {
        if (i >= line.length) throw new Error('an unclosed double quote')
        if (line[i] === '$' || line[i] === '`') throw new Error(`an unescaped ${line[i]} in double quotes`)
        if (line[i] === '\\' && '\\"$`'.includes(line[i + 1] ?? '')) i += 1
        word += line[i]
        i += 1
      }
      i += 1
    } else if (c === '\\') {
      // Outside quotes a backslash makes the next character plain, and before a newline it continues the line.
      if (line[i + 1] !== '\n') word = (word ?? '') + (line[i + 1] ?? '')
      i += 2
    } else if (/\s/.test(c)) {
      if (word !== null) words.push(word)
      word = null
      i += 1
    } else {
      word = (word ?? '') + c
      i += 1
    }
  }
  if (word !== null) words.push(word)
  return words
}

/** The token of a header's value (`Bearer <token>`), or of the header line a shell passes (`Authorization: ...`). */
function bearer(header: unknown, line = false): string {
  const start = `${line ? 'Authorization: ' : ''}Bearer `
  if (typeof header !== 'string' || !header.startsWith(start)) throw new Error(`not a bearer header: ${String(header)}`)
  return header.slice(start.length)
}

export function parseSnippet(kind: SnippetKind, text: string): Parsed {
  if (kind === 'claude') {
    const words = shellWords(text)
    const head = ['claude', 'mcp', 'add', '--transport', 'http', 'collide']
    if (head.some((word, at) => words[at] !== word) || words[7] !== '--header' || words.length !== 9) {
      throw new Error(`not the command of the card: ${JSON.stringify(words)}`)
    }
    return { url: words[6]!, token: bearer(words[8], true) }
  }
  if (kind === 'json' || kind === 'opencode') {
    type Server = { url: string; headers: { Authorization: string } }
    const block = JSON.parse(text) as Record<string, Record<string, Server>>
    const server = block[kind === 'json' ? 'mcpServers' : 'mcp']?.collide
    if (server === undefined) throw new Error('no `collide` server in the block')
    return { url: server.url, token: bearer(server.headers.Authorization) }
  }
  const address = new URL(text)
  const segments = address.pathname.split('/')
  const last = segments.pop() ?? ''
  return { url: `${address.origin}${segments.join('/')}`, token: decodeURIComponent(last) }
}
