---
id: ts-0335-wx
kind: task
status: active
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

### Built (Linux, 2026-12-22)

- `host/src/reflink.rs`: `SystemClone` on Linux walks the tree and reflinks each file with `FICLONE`. Links inside the
  tree are made again and never followed, modes and file times are kept, and a refusal deletes the partial clone and
  is `Unsupported`, which `seed_artifacts` reports as `UnsupportedVolume`. No bytes are copied.
- `host/tests/clone_tree.rs`: the contract on a real volume, for macOS and Linux (`COLLIDE_COW_DIR`).
- Measured in a privileged container (kernel 7.0.14, arm64) on loopback images: all pass on Btrfs and XFS, and a
  64 MiB clone takes under 8 MiB; ext4 and tmpfs are refused with nothing left behind. bcachefs was not tried.

### Remaining

- **Windows.** `host` does not build there: 31 source files use `std::os::unix`. ReFS cloning waits for a Windows port
  of `host`, and there is no Windows machine or CI to test it on.
- **OverlayFS fallback** (optional in the criteria), not built: a mount must outlive the call and be undone at the
  worktree's end, which `CloneTree` has no place for. On ext4 a folder starts empty, as before.
- CI runs on macOS only, so nothing repeats the Linux checks.
