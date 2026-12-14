# Phase 6 Tasks

Status: **Done (2026-12-14).** Manual check passed. Decisions are in `spec.md`. Do not reopen scope.

## Milestones

### 6.1 Content schema and loader
- [x] `ActionDef.ingredients` (`id`, `count`, `key`) with loader checks
- [x] `locations.json` `storage` on `home` with loader checks
- [x] `cooking` skill: starter value 1, label `요리`

### 6.2 Content
- [x] Seven ingredient items in `items.json`
- [x] Seven `buy_<id>` actions at the mart (hours 8–18)
- [x] Four non-fish recipes and eight fish variants; remove the four Phase 3 `cook_<fish>` actions

### 6.3 Core rules
- [x] Ingredient counting (bag + storage at the storage location), listing by `key`, `blocked_reason`, `ingredients_text`
- [x] Consume ingredients on success and failure, lowest uid first across bag and storage
- [x] Paid action with grants that do not fit: rejected and shown as blocked
- [x] `store_item`, `take_item`, `stash_cash`, `withdraw_cash` (1 minute, one turn each)
- [x] `StorageView`, `ItemView.can_store`
- [x] Tests in `spec.md` §Verification 1

### 6.4 Save
- [x] `storage_items`, `stored_cash_krw` with `#[serde(default)]`, version stays 1
- [x] Restore validation for stored items, uids, and cash; old-shape save test

### 6.5 Shell and frontend
- [x] Four IPC commands with autosave and `{ view, autosave_error }`
- [x] Blocked actions and ingredient text in the action list
- [x] Storage section, `보관함에 넣기` / `꺼내기`, cash row with input

### 6.6 Close
- [x] `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`, `pnpm build`
- [x] Decision-maker's manual check in `pnpm tauri dev`
- [x] Update `design.md`

## Out of Scope Reminder

Spoilage, cookware, fuel, recipe learning, raw food, cooking away from home, selling ingredients, storage away from home, the night thief, banks, fatigue and sleep.
