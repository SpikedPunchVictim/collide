---
id: ts-0567-gc
kind: task
status: ready
title: "The launch window offers the guard modes that exist, in plain words"
owners: []
links: []
---

## Goal

The launch window's "Guard mode" lists Contained, Guarded and Open. The daemon knows `contained` and `ask_everything`
only, so two of the three choices are refused, and "Ask everything" cannot be picked. The names also do not say what the
agent may do.

## Success criteria

- The window offers the choices of `app/src/loop/guard.ts` (`GUARD_MODES`), as the prompt box does, and no others.
- Under the field one line says what the picked mode does (`guardModeWords`). The usual choice is marked.
- A board or a default set to "Ask everything" shows as that when the window opens.
- An untrusted author's reason shows, and no choice can loosen it.

## Tests

- Unit: each choice is a value the daemon takes; the preview is asked with it; a default of "Ask everything" shows.
- Browser: pick each choice, and the preview still loads.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- A bug, not only wording. `app/src/runs/LaunchDialog.tsx` writes its own options and casts them to `GuardMode`, which
  hides the mismatch from the type check. Remove the cast.
