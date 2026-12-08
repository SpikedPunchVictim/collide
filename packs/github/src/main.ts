// The provider's entry point: `node src/main.ts` speaks protocol v0 over stdio. It reads the person's `gh` token and
// talks to the GitHub REST API; with no repository to read it does nothing at all.
import { serveGithub } from './provider.ts'

await serveGithub()
