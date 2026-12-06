// The build of the page the browser tests load over a fake owner (ts-0179-ke). Its entry is `browser/fake/index.html`,
// which the app's build (`vite.config.ts`, `index.html`) never reads, so the fake owner is in no app bundle. The root
// stays `app/`, so Tailwind finds the classes of `src/`.
import { fileURLToPath } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  // The page driver (ts-0225-sz) is never in the fake-owner page.
  define: { __COLLIDE_DEV_DRIVE__: 'false' },
  // A font is always a file of its own: the page's policy is `font-src 'self'`, which refuses a `data:` font, and vite
  // would inline a small subset of a typeface as one (ts-0268-wz).
  build: {
    rollupOptions: { input: 'browser/fake/index.html' },
    assetsInlineLimit: (file: string) => (file.endsWith('.woff2') ? false : undefined),
  },
})
