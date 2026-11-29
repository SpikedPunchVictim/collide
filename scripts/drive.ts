// `pnpm drive [--root <dir>] <method> [<json params>]` (ts-0225-sz): one call to the dev drive channel of the app that
// `pnpm look start --app` started. `snapshot` prints the visible tree as compact text; any other method prints its
// result as JSON. The call goes to loopback with the token of `<root>/run/drive.json`, and the root is the one the
// look printed. It runs no script of the caller's: the methods are fixed (`app/src-tauri/src/drive.rs`).
import { DriveError, callDrive, parseDriveArgs, readDriveFile, renderSnapshot } from './drive-lib.ts'

async function main(argv: readonly string[]): Promise<void> {
  const { root, method, params } = parseDriveArgs(argv, process.env)
  const result = await callDrive(readDriveFile(root), method, params)
  if (method === 'drive.snapshot') {
    process.stdout.write(renderSnapshot((result as { tree: Parameters<typeof renderSnapshot>[0] }).tree))
  } else {
    console.log(JSON.stringify(result, null, 2))
  }
}

try {
  await main(process.argv.slice(2))
} catch (failure) {
  if (failure instanceof DriveError) {
    const kind = (failure.data as { kind?: string } | undefined)?.kind
    console.error(`drive: ${failure.message} (code ${failure.code}${kind === undefined ? '' : `, ${kind}`})`)
  } else {
    console.error(`drive: ${failure instanceof Error ? failure.message : String(failure)}`)
  }
  process.exitCode = 1
}
