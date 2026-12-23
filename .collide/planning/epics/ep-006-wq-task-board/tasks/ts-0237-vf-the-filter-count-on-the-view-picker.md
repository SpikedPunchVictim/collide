---
id: ts-0237-vf
kind: task
status: done
title: "The filter count on the view picker"
owners: []
links: []
---

## Goal

The view picker's button in the trail (`ViewPicker`, `app/src/tasks/ViewPicker.tsx`, placed by `app/src/App.tsx`)
names only the view ("Ready", or "All tasks"). The filters on top of it show only in the Tasks page's heading
(`headingOf` in `app/src/filters/model.ts`, drawn by `app/src/tasks/TasksPage.tsx`): "Ready + 2 filters". A person
who reads the trail does not see that the Tasks page is filtered. Run 2 of the owner's dogfood (`ts-0223-mx`).

## Success criteria

- `ViewPicker` takes the Tasks page's filters (`field.filters` from `useTasks`, passed by `App.tsx`) and its button
  reads as the heading does, through `headingOf`: "Ready + 2 filters", "All tasks + 1 filter", and only the view's name
  when no filter is on. One function makes the words for both places.
- The button's `title` stays "The view of this board". The menu it opens is unchanged.
- The filters prop is optional; left out, the button reads as today.

## Tests

- Unit, in `app/test/field-page.test.tsx` beside "the view picker": the button drawn with no filters shows only the
  view's name; with two filters, "Ready + 2 filters"; with no view and one filter, "All tasks + 1 filter".
- Run only these, from the repository root:

```sh
pnpm --filter @collide/app exec vitest run test/field-page.test.tsx test/filters-model.test.ts
pnpm typecheck
```

## Notes

- TypeScript only: no Rust, no cargo, no browser test, no new dependency.

### Built

By run 2 of the owner's dogfood (`ts-0223-mx`, 2026-12-01): a prompt run on the Loop page, sonnet, $0.20, 8 turns,
about 3 minutes of agent time, accepted as `60fb1bb` (a fast-forward). `ViewPicker` takes an optional `filters`; the
button reads `headingOf(view ?? ALL_TASKS, filters ?? NO_FILTERS)`; `App.tsx` passes `field.filters`. Four tests
under "the view picker" in `field-page.test.tsx`, seen red first.

- Left as `ts-0220-oc` chose: with no view, the Tasks page's heading stays "All tasks" with no count, so the picker
  ("All tasks + 1 filter") and the heading differ there. The agent named this in its reply and filed nothing.
