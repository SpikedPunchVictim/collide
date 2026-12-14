// Unit tests for zero-config auto-detected stack presets banner (ts-0329-fw).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { StackPresetsBanner } from '../src/firstrun/StackPresetsBanner.tsx'

describe('StackPresetsBanner', () => {
  test('renders nothing when no presets detected', () => {
    expect(renderToString(<StackPresetsBanner presets={[]} />)).toBe('')
  })

  test('renders detected polyglot presets with checks, hosts, seed dirs, and override layer badges', () => {
    const html = renderToString(
      <StackPresetsBanner
        presets={[
          {
            id: 'rust-cargo',
            name: 'Rust (Cargo)',
            fastCheck: 'cargo check --workspace',
            fullCheck: 'cargo test --workspace',
            allowedHosts: ['crates.io', 'index.crates.io'],
            seedArtifactPaths: ['target'],
          },
          {
            id: 'node-pnpm',
            name: 'Node / TypeScript (pnpm)',
            fastCheck: 'pnpm typecheck',
            fullCheck: 'pnpm test',
            allowedHosts: ['registry.npmjs.org'],
            seedArtifactPaths: ['node_modules'],
            overriddenByBoard: true,
          },
        ]}
      />,
    )
    expect(html).toContain('Auto-detected stack presets')
    expect(html).toContain('Rust (Cargo)')
    expect(html).toContain('cargo check --workspace')
    expect(html).toContain('crates.io, index.crates.io')
    expect(html).toContain('Built-in preset')
    expect(html).toContain('Overridden by board.yaml')
  })
})
