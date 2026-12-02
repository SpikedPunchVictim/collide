---
id: ts-0237-vf
kind: task
status: ready
title: "The filter count on the view picker"
owners: []
links: []
---

## Goal

The view picker's button in the trail (`ViewPicker`, `app/src/field/ViewPicker.tsx`, placed by `app/src/App.tsx`)
names only the view ("Ready", or "All tasks"). The filters on top of it show only in the Field's heading
(`headingOf` in `app/src/filters/model.ts`, drawn by `app/src/field/FieldPage.tsx`): "Ready + 2 filters". A person
who reads the trail does not see that the Field is filtered. Run 2 of the owner's dogfood (`ts-0223-mx`).

## Success criteria

- `ViewPicker` takes the Field's filters (`field.filters` from `useField`, passed by `App.tsx`) and its button reads
  as the heading does, through `headingOf`: "Ready + 2 filters", "All tasks + 1 filter", and only the view's name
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
