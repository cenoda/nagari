# Phase 5 Tasks

Status: **Spec written (2026-12-13).** Scope is in `spec.md`. Do not reopen scope.

## Milestones

### 5.1 Core save format
- [ ] Add `save.rs`: `SaveFile` (format, version, `saved_at_ms`, summary, state), `to_save`, `from_save`, JSON helpers
- [ ] Make every non-content `GameSession` field serializable (log entries, changes, status, ticks)
- [ ] Validate on restore: format, version 1, location id, item ids, `underwear_uid`

### 5.2 RNG continuity
- [ ] Count consumed words inside `CoreRng` without changing current sequences; save `{ seed, words }` and restore by discarding words
- [ ] Tests: continuing vs loaded session match; saving does not change later results

### 5.3 Shell
- [ ] Save directory, four files, temp-file-then-rename writes
- [ ] Autosave after each succeeding state-changing command; return `{ view, autosave_error }`
- [ ] `list_saves`, `save_to_slot`, `load_save`; `new_game` autosaves
- [ ] Launch continues the newest valid save, otherwise starts and autosaves a new game

### 5.4 Save screen
- [ ] `저장` button and overlay (close button, Escape, outside click, number keys ignored)
- [ ] Four entries with summary and real save time; save, load, and new game with confirmations
- [ ] Autosave failure notice

### 5.5 Close
- [ ] Run the checks in `spec.md`
- [ ] Decision-maker's manual check in `pnpm tauri dev`
- [ ] Update `design.md`

## Out of Scope Reminder

Save migration, import/export, slot rename/delete, cloud sync, title screen, and any gameplay change.
