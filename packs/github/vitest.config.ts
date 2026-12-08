import { defineConfig } from 'vitest/config'

// Several tests start a provider process, a fake `gh` and a fake GitHub server on a loopback port. Under the full
// gates (other suites running beside) they pass vitest's 5 s default only barely, so 30 s, which is still bounded.
export default defineConfig({
  test: { testTimeout: 30_000, hookTimeout: 30_000 },
})
