# Collide planning

This folder is Collide's shared planning root. It holds the build tasks (`epics/`) and the spike records
(`spikes/`) that Collide's own `collide/plan` markdown provider reads, in the layout of `IMPLEMENTATION_PLAN.md` 0.10.
`collide tasks --ready` lists what can start, and `collide task` changes an item.

For how items, ids, links, statuses, spike records and the plan fit together, read
[`docs/tasks-and-docs.md`](../../docs/tasks-and-docs.md).

## The queue

Every stage up to Stage 11 is split into items. The plan's **Items** list under each stage gives them in order, with
what each one waits for. The stages come in this order: the rest of 3f, 7, 8, 9a and 9b; then 10; 9d; 9c; 3g; 9e; 11.
The order is provisional until the dogfood, `ts-0320-zv`, has measured where time goes. Stages 12 to 15 are not split.

To take an item: pick the first startable one, set it `active`, and read only that file and the sections it names. Items
whose title ends in "(owner)" or names a cap are the owner's to start.
