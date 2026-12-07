// One test's world: a temp root with a fixture repository and fake Claude, and the bridge started over it
// (`app/src-tauri/src/bin/collide-bridge/`). The bridge starts the daemon, so nothing here touches the real home, the
// real launchd or a real daemon.
//
// The test rule. Every process of a world has an environment of its own: the bridge's is `PATH` alone, and the bridge
// gives its daemon `env_clear()` plus `HOME` and `COLLIDE_DAEMON_ROOT` in the root. Fake Claude is first on the
// `PATH` that the daemon's login shell hands out. The root is below `/tmp` and is removed by its own path.
//
// The daemon decides who is asking from the process tree, and a test run inside a run of Collide has that run's
// marker in its parents. The bridge is therefore started the way `host/tests/common/detached.rs` starts a command: with
// a shell between that is gone before the bridge starts, so the bridge has no test process among its parents.
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  statSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import {
  type StartLines,
  alive,
  bridgeRpc,
  commitAll,
  git,
  initRepository,
  launchBridge,
  postShutdown,
  processesNaming,
  readText,
  removeTree,
  socketAnswers,
  uiToolsPortIn,
  waitFor,
  writeFakeClaude,
  writeLoginShell,
  writeModels,
} from './bridge-host.ts'

// What the browser specs import from here: the binaries `global-setup.ts` builds, the root of the repository, and the
// helpers they share with a look (`bridge-host.ts`).
export { BRIDGE_EXE, COLLIDE_EXE, SOURCE_ROOT, git, processesNaming, waitFor } from './bridge-host.ts'

/** The prefix of every root, so that removing one is never a guess. */
const ROOT_PREFIX = 'cdb-'

/** What fake Claude plays: the recording for the first launch, and one for a launch with `--resume`. */
export interface Plan {
  readonly first: string
  readonly resumed?: string
  /** Folders put on the `PATH` of the daemon's login shell, after fake Claude's: where `node` is, for a pack. */
  readonly path?: readonly string[]
  /** `none` leaves fake Claude out, so the daemon finds no `claude` on its `PATH` (ts-0194-qp). */
  readonly claude?: 'fake' | 'none'
  /** A bundle of built-in packs for the daemon to read, in place of the suite's own copy (ts-0288-te). */
  readonly packs?: string
}

/** A repository named `name` with a commit of its own, in the world's root. Its content makes its first commit. */
export function repository(world: World, name: string, content: string): string {
  const dir = join(world.root, name)
  mkdirSync(dir)
  git(dir, 'init', '-q', '-b', 'main')
  git(dir, 'config', 'user.name', 'test')
  git(dir, 'config', 'user.email', 'test@example.invalid')
  writeFileSync(join(dir, 'file.txt'), content)
  git(dir, 'add', '.')
  git(dir, 'commit', '-q', '-m', 'start')
  return dir
}

/** The id of the board the daemon lists with the latest time, the one a new window opens on, or undefined if none. */
export async function latestBoard(world: World): Promise<string | undefined> {
  const listed = await world.rpc<{ boards: { id: string; last_opened_ms?: number }[] }>('board.list')
  const marked = listed.boards.filter((b) => b.last_opened_ms !== undefined)
  return marked.sort((a, b) => b.last_opened_ms! - a.last_opened_ms!)[0]?.id
}

export class World {
  readonly root: string
  readonly repo: string
  readonly claudeLog: string
  /** The bridge's address and token: they change when [`World.restart`] starts another bridge over the same root. */
  url: string
  token: string
  private detachedDir: string
  private bridgePid: number
  private launches = 1
  private stopped = false
  private readonly packs: string

  private constructor(root: string, packs: string, bridged: StartLines, detachedDir: string, bridgePid: number) {
    this.packs = packs
    this.root = root
    this.repo = join(root, 'repo')
    this.claudeLog = join(root, 'bin', 'claude-calls.log')
    this.url = `http://127.0.0.1:${bridged.port}`
    this.token = bridged.token
    this.detachedDir = detachedDir
    this.bridgePid = bridgePid
  }

  /** Makes the root, the repository and fake Claude, and starts the bridge over them. */
  static async start(plan: Plan): Promise<World> {
    const root = realpathSync(mkdtempSync(`/tmp/${ROOT_PREFIX}`))
    try {
      return await World.startIn(root, plan)
    } catch (failure) {
      removeRoot(root)
      throw failure
    }
  }

  private static async startIn(root: string, plan: Plan): Promise<World> {
    if (plan.claude !== 'none') writeFakeClaude(root, plan.first, plan.resumed ?? null)
    // The login shell the daemon runs to read its base environment: it puts fake Claude first on the PATH.
    const shell = writeLoginShell(root, [join(root, 'bin'), ...(plan.path ?? []), '/usr/bin', '/bin'])
    // The aliases of models.yaml are the fixture's own, below the HOME of the daemon.
    writeModels(root)
    const repo = join(root, 'repo')
    mkdirSync(repo)
    initRepository(repo)
    writeFileSync(join(repo, 'README'), 'hello\n')
    commitAll(repo, 'start')

    const packs = plan.packs ?? suitePacks()
    const started = await launchBridge(bridgeStart(root, shell, join(root, 'bridge'), packs))
    return new World(root, packs, started.bridged, started.detachedDir, started.pid)
  }

  /**
   * Ends the bridge and its daemon, then starts a bridge over the same root, which starts a daemon over the same files.
   * What the daemon keeps on disk is what the new one has. `url` and `token` are the new bridge's, so a page opened
   * before is gone and the test opens it again.
   */
  async restart(): Promise<void> {
    await this.shutdown()
    await waitFor('the first bridge and its daemon to be gone', 30_000, () => processesNaming(this.root).length === 0)
    this.launches += 1
    const shell = join(this.root, 'fake-shell')
    const detached = join(this.root, `bridge-${this.launches}`)
    const started = await launchBridge(bridgeStart(this.root, shell, detached, this.packs))
    this.url = `http://127.0.0.1:${started.bridged.port}`
    this.token = started.bridged.token
    this.detachedDir = started.detachedDir
    this.bridgePid = started.pid
  }

  /** One call of the owner's protocol through the bridge, as the page makes it. */
  rpc<T = any>(method: string, params: unknown = {}): Promise<T> {
    return bridgeRpc<T>(this.url, this.token, method, params)
  }

  /** The port of the UI-tools endpoint the bridge hosts, from the `ui-tools <port>` line it prints once it listens. */
  uiToolsPort(): Promise<number> {
    return uiToolsPortIn(this.detachedDir)
  }

  /**
   * One JSON-RPC request to the UI-tools endpoint, as an agent's client sends it: to `/mcp` of the endpoint's port,
   * with the endpoint token the shell holds (`ui_tools.token`). The endpoint is the shell's, so the answer to a
   * `tools/call` is the one the page gave.
   */
  async mcp<T = any>(method: string, params: unknown = {}): Promise<T> {
    const port = await this.uiToolsPort()
    const { token } = await this.rpc<{ token: string }>('ui_tools.token')
    const answer = await fetch(`http://127.0.0.1:${port}/mcp`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
      body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
    })
    const body = (await answer.json()) as { result?: T; error?: { message: string } }
    if (body.error !== undefined) throw new Error(`${method}: ${body.error.message}`)
    return body.result as T
  }

  /** The links `shell.open_external` was asked to open, in order. The bridge opens none (ts-0183-ee). */
  async opened(): Promise<string[]> {
    const answer = await fetch(`${this.url}/opened`, { headers: { authorization: `Bearer ${this.token}` } })
    return (await answer.json()) as string[]
  }

  /**
   * The whole text of every log of this world: the bridge's, the daemon's, fake Claude's and any other `.log` or
   * `.err` file below the root, but not the repository. For a test that looks for what must never be written.
   */
  logs(): string {
    return filesBelow(this.root, [this.repo])
      .filter((file) => /\.(log|err)$/.test(file) || file.startsWith(this.detachedDir))
      .map((file) => `--- ${file}\n${readText(file)}`)
      .join('\n')
  }

  /**
   * The files below the root, repository included, that hold `text`. Sockets and the like are not read. A file that
   * is gone by the time it is read is skipped: SQLite removes its `-wal` and `-shm` files as connections close, and
   * what they held is in the store's own file by then. Any other failure to read throws.
   */
  filesHolding(text: string): string[] {
    return filesBelow(this.root, []).filter((file) => {
      try {
        return readFileSync(file, 'utf8').includes(text)
      } catch (failure) {
        if ((failure as NodeJS.ErrnoException).code === 'ENOENT') return false
        throw failure
      }
    })
  }

  /** What the bridge and the daemon wrote, for a failure's report. */
  diagnostics(): string {
    const parts = [
      ['the bridge', join(this.detachedDir, 'err')],
      ['the daemon', join(this.root, 'daemon.err')],
      ['the daemon log', join(this.root, 'data', 'daemon.log')],
    ] as const
    return parts.map(([name, file]) => `--- ${name}\n${readText(file).slice(-4000)}`).join('\n')
  }

  /** Whether the daemon of this world answers on its socket. */
  daemonAnswers(): Promise<boolean> {
    return socketAnswers(join(this.root, 'run', 'd.sock'))
  }

  /**
   * Ends the bridge, which stops the runs that are live and the daemon, then looks for what is left. A process that
   * names this root and is still there is killed and reported. Removes the root. Safe to call twice.
   */
  async stop(): Promise<string[]> {
    if (this.stopped) return []
    this.stopped = true
    await this.shutdown().catch(() => undefined)
    if (alive(this.bridgePid)) {
      process.kill(this.bridgePid, 'SIGTERM')
      await waitFor('the bridge to end', 5_000, () => !alive(this.bridgePid)).catch(() => {
        process.kill(this.bridgePid, 'SIGKILL')
      })
    }
    // The launcher's subshell writes the bridge's exit code after the bridge ends, and its command names the root
    // while it does. It is waited for; anything else still running is reported at once.
    await waitFor('the launcher to finish', 5_000, () => !processesNaming(this.root).some(this.isLauncher)).catch(
      () => undefined,
    )
    const left = processesNaming(this.root)
    const report = left.map((p) => `${p.pid} ${p.command}`)
    for (const p of left) {
      try {
        process.kill(p.pid, 'SIGKILL')
      } catch {
        // It ended by itself.
      }
    }
    if (await this.daemonAnswers()) report.push('the daemon still answers on its socket')
    removeRoot(this.root)
    return report
  }

  /** Whether `p` is the launcher's subshell, or a file move it makes, rather than something the bridge started. */
  private readonly isLauncher = (p: { command: string }): boolean =>
    p.command.startsWith('/bin/sh -c dir=$1') || p.command.startsWith(`mv ${this.detachedDir}/`)

  private shutdown(): Promise<void> {
    return postShutdown(this.url, this.token).then(async () => {
      await waitFor('the bridge to end', 30_000, () => !alive(this.bridgePid))
    })
  }
}

/** A bridge over `root` that ends with this process, serving the page the global setup built. */
function bridgeStart(root: string, shell: string, detachedDir: string, packs: string) {
  return { root, shell, page: process.env.COLLIDE_BRIDGE_PAGE ?? '', detachedDir, parent: process.pid, packs }
}

/** The built-in packs the global setup staged from the tree for this run, which the bridge's daemon reads. */
function suitePacks(): string {
  const dir = process.env.COLLIDE_SUITE_PACKS
  if (dir === undefined || dir === '') throw new Error('the built-in packs were not staged: global setup did not run')
  return dir
}

/** The regular files below `dir`, but not below any of `skip`. */
function filesBelow(dir: string, skip: readonly string[]): string[] {
  if (skip.includes(dir)) return []
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    const kind = statSync(path, { throwIfNoEntry: false })
    if (kind === undefined) return []
    if (kind.isDirectory()) return filesBelow(path, skip)
    return kind.isFile() ? [path] : []
  })
}

/** Removes a root made by [`World.start`], by its own path. */
function removeRoot(root: string): void {
  if (!root.startsWith(`/private/tmp/${ROOT_PREFIX}`) && !root.startsWith(`/tmp/${ROOT_PREFIX}`)) {
    throw new Error(`refusing to remove ${root}`)
  }
  if (!existsSync(root)) return
  removeTree(root)
}
