// Writes the UI-tools manifest (0.2, 0.11): `pnpm gen:ui-tools`. The shell embeds the file, so a client can list the
// five tools with the window closed. The tools are defined in `app/src/ui/tools.ts`; this only writes their JSON.
// A vitest check (`app/test/ui-tools-manifest.test.ts`) fails when the committed file is not what this would write.
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { manifestText } from '../app/src/ui/tools.ts'

const target = join(import.meta.dirname, '..', 'app', 'src-tauri', 'ui-tools-manifest.json')
writeFileSync(target, manifestText())
console.log(`wrote ${target}`)
