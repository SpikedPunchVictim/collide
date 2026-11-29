import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App'
import './index.css'

// The dev drive channel's page driver (ts-0225-sz): the flag is on only for `vite dev` started with
// `COLLIDE_DEV_DRIVE=1`, so no other build has the import.
if (__COLLIDE_DEV_DRIVE__) {
  void import('./dev/drive/index.ts').then((drive) => drive.startShellDrive())
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
