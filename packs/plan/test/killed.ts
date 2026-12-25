/** How a process ends that `SIGKILL` ended. Windows has no signals: it reports exit code 1. */
export const KILLED =
  process.platform === 'win32' ? { code: 1, signal: null } : { code: null, signal: 'SIGKILL' }
