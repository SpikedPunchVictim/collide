// Sets the dark scheme before the first paint, so a dark window never flashes white (ts-0534-dm). It is a plain script
// because a module runs after the page may have been painted. `src/lib/appearance.ts` takes over once the app is up, and
// a test holds the two to the same answer.
;(function () {
  var kept = null
  try {
    kept = localStorage.getItem('collide.appearance')
  } catch (_) {
    // No storage: follow the system.
  }
  var dark = kept === 'dark' || (kept !== 'light' && matchMedia('(prefers-color-scheme: dark)').matches)
  document.documentElement.classList.toggle('dark', dark)
})()
