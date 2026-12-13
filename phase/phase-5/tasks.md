# Phase 5 Tasks

Status: **Done (2026-12-13).** Manual check passed. Decisions are in `spec.md`. Do not reopen scope.

## Milestones

### 5.1 Core save format
- [x] Add `save.rs`: `SaveFile` (format, version, `saved_at_ms`, summary, state), `to_save`, `from_save`, JSON helpers
- [x] Make every non-content `GameSession` field serializable (log entries, changes, status, ticks)
- [x] Validate on restore: format, version 1, location id, item ids, `underwear_uid`

### 5.2 RNG continuity
- [x] Count consumed words inside `CoreRng` without changing current sequences; save `{ seed, words }` and restore by discarding words
- [x] Tests: continuing vs loaded session match; saving does not change later results

### 5.3 Shell
- [x] Save directory, four files, temp-file-then-rename writes
- [x] Autosave after each succeeding state-changing command; return `{ view, autosave_error }`
- [x] `list_saves`, `save_to_slot`, `load_save`; `new_game` autosaves
- [x] Launch continues the newest valid save, otherwise starts and autosaves a new game

### 5.4 Save screen
- [x] `저장` button and overlay (close button, Escape, outside click, number keys ignored)
- [x] Four entries with summary and real save time; save, load, and new game with confirmations
- [x] Autosave failure notice

### 5.5 Close
- [x] Run the checks in `spec.md`
- [x] Decision-maker's manual check in `pnpm tauri dev`
- [x] Update `design.md`

## Out of Scope Reminder

Save migration, import/export, slot rename/delete, cloud sync, title screen, and any gameplay change.
