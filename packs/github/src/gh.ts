// The token comes from the person's own `gh`. It is read with `execFile` (no shell), with the provider's own PATH, and
// it stays in memory: no log line, error, event, pack data or task holds it. An error says what to do and nothing
// `gh` printed, so a `gh` that echoes its token cannot leak it.
import { execFile } from 'node:child_process'

/** Why the token could not be read. `bad_account` is an `account` setting that is not a login name. */
export type GhFailureKind = 'not_installed' | 'signed_out' | 'bad_account'

export class GhError extends Error {
  readonly kind: GhFailureKind
  constructor(kind: GhFailureKind, message: string) {
    super(message)
    this.name = 'GhError'
    this.kind = kind
  }
}

/** A GitHub login: letters, digits, hyphen and underscore (managed users), not starting with a hyphen. */
const LOGIN = /^[A-Za-z0-9_][A-Za-z0-9_-]*$/

export interface ReadTokenOptions {
  /** The `account` setting. Null or empty reads the account `gh` has active. */
  account: string | null | undefined
  /** The environment `gh` runs in and is looked up on (its `PATH`). The provider's own by default. */
  env?: NodeJS.ProcessEnv
  timeoutMs?: number
}

/** Runs `gh auth token [--user <account>]` and returns the token. */
export function readToken({ account, env = process.env, timeoutMs = 15_000 }: ReadTokenOptions): Promise<string> {
  const named = account !== null && account !== undefined && account !== ''
  if (named && !LOGIN.test(account)) {
    return Promise.reject(
      new GhError('bad_account', 'the account setting of collide/github is not a GitHub login name'),
    )
  }
  const args = named ? ['auth', 'token', '--user', account] : ['auth', 'token']
  return new Promise((resolve, reject) => {
    execFile('gh', args, { env, timeout: timeoutMs, maxBuffer: 64 * 1024, windowsHide: true }, (error, stdout) => {
      if (error !== null && (error as NodeJS.ErrnoException).code === 'ENOENT') {
        return reject(
          new GhError(
            'not_installed',
            'GitHub needs the `gh` command: install `gh` (https://cli.github.com), then run `gh auth login`',
          ),
        )
      }
      const token = error === null ? stdout.trim() : ''
      if (token === '') return reject(new GhError('signed_out', signInWords(named ? account : null)))
      resolve(token)
    })
  })
}

/** What to do when `gh` has no token to give. */
export const signInWords = (account: string | null): string =>
  account === null
    ? '`gh` has no GitHub sign-in: run `gh auth login`'
    : `\`gh\` has no GitHub sign-in for ${account} (\`gh auth token --user ${account}\` failed): ` +
      `run \`gh auth login\` as ${account}`
