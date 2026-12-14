---
id: ts-0335-wx
kind: task
status: ready
title: "Workspaces: cross-OS copy-on-write cloning (Linux FICLONE/OverlayFS and Windows ReFS)"
owners: []
links:
  - { type: blocked-by, to: ts-0321-cf }
---
## Goal

Extend `CloneTree` (`host/src/toolchain_cache.rs`) and `workspace_pool` (`host/src/workspace_pool.rs`) beyond macOS
APFS `clonefile(2)` so Linux and Windows users get the same instant, isolated copy-on-write seeding of build
artifacts (`target/`, `node_modules/`) and board toolchain caches without slow byte-by-byte copies.

## Success criteria

- **Linux**: `SystemClone::clone_tree` supports recursive `FICLONE` ioctl reflinks on CoW filesystems (Btrfs, XFS,
  bcachefs), with optional user-namespace OverlayFS fallback on non-CoW filesystems (ext4/tmpfs) where permitted,
  and graceful `SeedOutcome::UnsupportedVolume` fallback when neither is available.
- **Windows**: `SystemClone::clone_tree` supports ReFS block cloning (`FSCTL_DUPLICATE_EXTENTS_TO_FILE`, e.g., on
  Windows Dev Drives), falling back gracefully to `UnsupportedVolume` on NTFS without doing a full byte copy.
- Containment guarantees match macOS APFS: strictly one-way from the trusted base template, symlink refusal, disk-floor
  guard (`Before::Cache`), and zero mutation leakage back to the template or user checkout.

## Tests

- Cross-platform `CloneTree` contract tests verifying symlink refusal, non-CoW `UnsupportedVolume` fallback, and
  mutation isolation.
- Platform-gated integration tests on Linux (Btrfs/XFS reflink or loopback image) and Windows (ReFS Dev Drive)
  exercising `SystemClone::clone_tree` end-to-end.

## Notes

- Pairs with cross-OS notifications (`ts-0332-mz`) and future Linux/Windows host containment backends.
