// A fake `gh`: a script written into the test's own folder, first on the PATH the test builds. It prints a fixed fake
// token for `auth token [--user <name>]`, exits 1 for an unknown account or in "expired" mode, and logs each call. The
// real `gh` is never run.
import { chmodSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { makeScriptRunnable } from '../../../../scripts/script-launcher.ts'

/** The only token the fake `gh` prints. It is not a real token. */
export const FAKE_TOKEN = 'fake-token-for-tests-0001'

/** What the fake does: `ok` prints the token, `expired` exits 1 (signed out), `leaky` also writes it to stderr. */
export type GhMode = 'ok' | 'expired' | 'leaky'

export interface FakeGh {
  /** The folder that holds the `gh` script: put it first on the PATH. */
  bin: string
  /** A PATH with the fake first, and then the system's own programs. */
  path: string
  /** The accounts it knows. A `--user` for another one exits 1. */
  accounts: string[]
  /** Each call's arguments, one line per call, in order. */
  calls(): string[]
  setMode(mode: GhMode): void
}

/** Writes the fake into `<folder>/fake-gh-bin/gh`; its log and mode files are beside it. */
export function writeFakeGh(folder: string, accounts: string[] = ['octocat']): FakeGh {
  const bin = join(folder, 'fake-gh-bin')
  mkdirSync(bin, { recursive: true })
  const log = join(bin, 'calls.log')
  const mode = join(bin, 'mode')
  writeFileSync(log, '')
  writeFileSync(mode, 'ok')
  const script = `#!/bin/sh
echo "$*" >> '${log}'
state=$(cat '${mode}')
if [ "$1" != auth ] || [ "$2" != token ]; then
  echo "fake gh: only 'auth token' is supported" >&2
  exit 2
fi
if [ "$state" = expired ]; then
  echo "you are not logged in" >&2
  exit 1
fi
if [ "$state" = leaky ]; then
  echo "failed with token ${FAKE_TOKEN}" >&2
  exit 1
fi
if [ "$3" = "--user" ]; then
  case " ${accounts.join(' ')} " in
    *" $4 "*) ;;
    *) echo "no account $4" >&2; exit 1 ;;
  esac
fi
echo '${FAKE_TOKEN}'
`
  const path = join(bin, 'gh')
  writeFileSync(path, script)
  chmodSync(path, 0o755)
  makeScriptRunnable(path)
  return {
    bin,
    path: process.platform === 'win32' ? `${bin};C:\\Program Files\\Git\\usr\\bin;C:\\Windows\\System32` : `${bin}:/usr/bin:/bin`,
    accounts,
    calls: () => readFileSync(log, 'utf8').split('\n').filter((line) => line !== ''),
    setMode: (next) => writeFileSync(mode, next),
  }
}
