// The build of the page the browser tests load from the bridge (ts-0082-fp). It has its own entry, `bridge.html`,
// which the app's build (`vite.config.ts`, `index.html`) never reads, so the bridge's client is in no app bundle.
import { fileURLToPath } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  // The page driver (ts-0225-sz) is in this page only when it is built with `COLLIDE_DEV_DRIVE=1`, as the browser
  // tests' global setup builds it.
  define: { __COLLIDE_DEV_DRIVE__: JSON.stringify(process.env.COLLIDE_DEV_DRIVE === '1') },
  // A font is always a file of its own: the page's policy is `font-src 'self'`, which refuses a `data:` font, and vite
  // would inline a small subset of a typeface as one (ts-0268-wz).
  build: {
    rollupOptions: { input: 'bridge.html' },
    assetsInlineLimit: (file: string) => (file.endsWith('.woff2') ? false : undefined),
  },
})
