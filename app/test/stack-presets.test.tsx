// Unit tests for zero-config auto-detected stack presets banner (ts-0329-fw).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { StackPresetsBanner } from '../src/firstrun/StackPresetsBanner.tsx'

describe('StackPresetsBanner', () => {
  test('renders nothing when no presets detected', () => {
    expect(renderToString(<StackPresetsBanner presets={[]} />)).toBe('')
  })

  test('renders each preset with its checks, hosts, build folders and the files that showed it', () => {
    const html = renderToString(
      <StackPresetsBanner
        presets={[
          {
            kind: 'node-pnpm',
            id: 'node-pnpm',
            name: 'Node / TypeScript (pnpm)',
            source: 'package.json, pnpm-lock.yaml',
            fast_check: 'pnpm typecheck',
            full_check: 'pnpm test',
            allowed_hosts: ['registry.npmjs.org'],
            seed_artifact_paths: ['node_modules'],
          },
        ]}
      />,
    ).replaceAll('<!-- -->', '')
    expect(html).toContain('From package.json, pnpm-lock.yaml')
    expect(html).toContain('pnpm typecheck')
    expect(html).toContain('registry.npmjs.org')
    expect(html).toContain('node_modules')
    expect(html).toContain('Collide does not run them by itself')
  })
})
