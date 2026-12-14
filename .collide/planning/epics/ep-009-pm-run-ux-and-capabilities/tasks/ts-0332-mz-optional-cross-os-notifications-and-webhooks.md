---
id: ts-0332-mz
kind: task
status: done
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

### Built

- `host/src/notifications.rs` (exported in `host/src/lib.rs`):
  - Strictly opt-in `NotificationConfig` (`enabled: false` by default) with per-event filtering across all 5
    lifecycle events (`needs_human_input`, `cache_expiring`, `budget_cap_hit`, `ready_to_review`, `run_failed`).
  - OS-agnostic `Notifier` trait + `OsNotifier` (macOS `osascript` with AppleScript escaping/control-char stripping
    first, Linux `notify-send` backend, and Windows Toast hook behind the same trait).
  - `NotificationDispatcher` with configurable cooldown deduplication (`DEFAULT_DEDUP_WINDOW_MS = 60_000`) and
    non-blocking background webhook dispatch (`WebhookSender`) that logs failures without stalling daemon transitions.
- `app/src/settings/NotificationsTab.tsx` & `app/src/settings/SettingsPage.tsx`: added optional Notifications tab
  (master opt-in toggle OFF by default, OS-native toggle, per-event checkboxes, and webhook URL + secret header).
- Verified with `collide-host` `notifications::tests` (4/4), `app/test/notifications-settings.test.tsx` +
  `settings-page.test.tsx` + `style-scan.test.ts`, `pnpm typecheck`, and `pnpm check`.
