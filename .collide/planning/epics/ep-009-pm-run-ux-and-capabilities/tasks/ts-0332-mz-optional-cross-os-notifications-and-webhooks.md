---
id: ts-0332-mz
kind: task
status: ready
title: "Notifications: optional OS-native notifications (macOS first, cross-OS abstraction) and webhooks"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Add strictly optional notifications for async background runs (needs human input, prompt cache expiring soon, budget
cap hit, ready to review, run failed) behind a clean cross-OS `Notifier` abstraction—shipping macOS native
notifications first, keeping Linux and Windows backends cleanly pluggable, and supporting an optional user-configured
webhook.

## Success criteria

- Notifications are **optional and configurable in Settings** (master toggle + per-event checkboxes; disabled or
  explicitly opt-in with zero intrusive prompts when off).
- Defined behind an OS-agnostic `Notifier` trait in `host` / `app/src-tauri` with a macOS implementation first and
  clean stub/feature hooks for Linux (`notify-rust` / D-Bus) and Windows (Toast notifications) so all OSes are
  supported as platform targets arrive.
- Clicking a native notification focuses the Collide window and opens the matching Queue item or Run.
- Optional outbound webhook URL (with secret header support via `SecretStore`) posts structured JSON payloads for
  selected events, never blocking daemon state transitions.

## Tests

- Unit tests with a mock `Notifier` verifying event filtering, opt-in gating (silent when disabled), deduplication,
  and non-blocking webhook dispatch with failure logging.
- Settings UI tests for toggling master notifications, per-event triggers, and webhook config.

## Notes

- Owner requirement (2026-12-14): native macOS notifications must be optional, and the architecture should plan for
  eventual notification support across all OSes (macOS, Linux, Windows).
