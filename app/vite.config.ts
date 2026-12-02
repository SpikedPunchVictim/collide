/// <reference types="vitest/config" />
import { fileURLToPath } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// The page driver of the dev drive channel (ts-0225-sz) is in the page only for `vite dev` (`serve`) with
// `COLLIDE_DEV_DRIVE=1`, which `pnpm look start --app` sets. `vite build`, and so every bundle, never has it.
export default defineConfig(({ command }) => ({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  server: { host: '127.0.0.1' },
  define: { __COLLIDE_DEV_DRIVE__: JSON.stringify(command === 'serve' && process.env.COLLIDE_DEV_DRIVE === '1') },
  test: { include: ['test/**/*.test.{ts,tsx}'] },
}))
