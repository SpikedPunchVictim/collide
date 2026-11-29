// The flag the page driver is gated by (ts-0225-sz). Vite replaces it at build time (`vite.config.ts`,
// `vite.bridge.config.ts`), so where it is false the bundler drops the driver with the import behind it.
declare const __COLLIDE_DEV_DRIVE__: boolean
