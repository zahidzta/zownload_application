<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6A-04 Evidence — Performance Checks, Render Isolation, and Stress (`NFR-05`)

## Summary of Changes

1. **Render isolation across React components (`src/App.tsx`, `src/components/AppShell.tsx`, `src/components/*.tsx`):**
   - Eliminated top-level queue/history/notification subscriptions in `AppView`, delegating slice-specific subscriptions to `ConnectedSyncAlerts`, `ConnectedMainSlot`, `ConnectedQueueCard`, `ConnectedHistoryCard`, and `ConnectedNotificationCard`.
   - Replaced whole-store `useStore(flowStore)` calls with atomic field selectors in `InputCard`, `SinglePreview`, and `PlaylistPreview`.
   - Memoized `HeaderView`, `InputCard`, `SinglePreview`, `PlaylistPreview`, `PlaylistTitleList`, `QueueCard`, `QueueRow`, `HistoryCard`, `HistoryRow`, and `NotificationCard` with `React.memo` and stabilized row callbacks via `useCallback`.
   - Added `.playlist-entry-item` (`content-visibility: auto; contain-intrinsic-size: auto 2.5rem`) in `src/styles.css` for 500+ playlist preview rows without omitting items from accessibility trees.
2. **200 ms progress throttling & SQLite stress tests (`src-tauri/src/engine/queue.rs`, `src-tauri/src/engine/android_queue.rs`, `src-tauri/src/persistence/queue.rs`):**
   - Named `PROGRESS_THROTTLE = Duration::from_millis(200)` across desktop and Android queue coordinators.
   - Added Rust tests proving 30–40 rapid progress callbacks throttle to 200 ms intervals while `PostProcessing` phase transitions bypass the throttle, and proving SQLite handles 120 queued items plus a 500-entry `PlaylistSnapshot` across reopen within budget.
3. **Frontend stress & bundle checks (`tests/interactive/performance.test.tsx`, `scripts/gate-6a/verify.ps1`):**
   - Verified `InputCard` and `HistoryCard` experience zero extra re-renders across 60 rapid `queue:item-updated` bursts while `QueueCard` updates to `60%`.
   - Verified 120 queue items and 520 playlist preview entries render and update cleanly.
   - Verified zero heavy animation libraries in `package.json`.

## Verification (`V3`)

- Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case performance`
- `npm run test:ui`: 15 test files passed, 77 tests passed (including `tests/interactive/performance.test.tsx`).
- `cargo test --manifest-path src-tauri/Cargo.toml`: 116 lib unit tests + integration suites passed (including `single_progress_bursts_are_throttled_to_200ms_and_phase_changes_bypass_throttle`, `playlist_progress_bursts_are_throttled_to_200ms`, `android_progress_bursts_are_throttled_to_200ms`, and `handles_120_queue_items_and_500_entry_playlist_snapshot_within_budget`).
- `npm run build` bundle sizes: `JS raw=292902 B gzip=88064 B | CSS raw=20669 B gzip=5231 B` (within 350 KiB/115 KiB JS and 40 KiB/12 KiB CSS budgets).
- Zero heavy animation libraries check: passed.
