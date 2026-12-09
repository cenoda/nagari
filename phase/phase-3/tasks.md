# Phase 3 Tasks

Status: **Implementation complete (2026-12-09).** Awaiting the decision-maker's manual check. Decisions are in `spec.md`. Do not reopen scope.

## Milestones

### 3.1 Fish and the catch table (`content/`, `nagari-core`)
- [x] Add `halfbeak`, `rockfish`, `black_rockfish`, and `black_sea_bream` to `content/items.json` with no slot
- [x] Add `catch_table` to `ActionDef`, default empty, rolled only after a successful action
- [x] Weight rows by `max(0, weight + fishing_skill × skill_bonus)` and reuse `CoreRng::pick_weighted`
- [x] Point `shore_fishing` success at the table. Remove its 9,000 KRW. Keep muscle, stress, and fishing skill gain
- [x] Rewrite the success message so it does not say two fish. Append the caught name in the log
- [x] Reject a catch id that is not an item, a row weight below 1, and a table whose fishing-0 weights sum to 0
- [x] Unit tests for the fishing-0 and fishing-2 weights, the one-fish grant, and a replayed seed

### 3.2 Sell, cook, and hours (`content/`, `nagari-core`)
- [x] Add `consume_items` to `ActionOutcome` (default empty) and `requires_item` to `ActionDef` (default absent)
- [x] Consume only on the applied outcome, lowest uid first, and only after `requires_item` passed
- [x] Omit an action the player cannot supply. Reject `perform_action` on it without spending the turn
- [x] Add the four sell actions at `auction_house` and the four cook actions at `home`, with the prices and hunger in the spec
- [x] Add `opens_at_hour` / `closes_at_hour`. Open on `opens_at_hour <= hour < closes_at_hour`
- [x] Set 8 and 18 on `mart_noodles` and the four sell actions. Leave wages and cooking without hours
- [x] Check hours before the roll, the cost, and the clock. A closed call changes nothing
- [x] Let an action that started while open finish after 18:00
- [x] Put `open` and `closed_reason` on `ActionView`. Core text only
- [x] Unit tests for consume, missing fish, hours at 7 / 8 / 17 / 18, a meal started at 17:50, and `unload_catch` at night

### 3.3 UI (`src/`)
- [x] Lock a closed action the same way an unaffordable action is locked, using `closed_reason`
- [x] Do not invent hour copy in TypeScript
- [x] Leave number keys skipping locked buttons
- [x] Do not add a shop panel. Sell and cook are ordinary choice buttons

### 3.4 Verification
- [x] `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`, `pnpm build`
- [ ] `pnpm tauri dev` in the spec's click order: closed noodles at 07:16, open noodles at 08:48, a cast that does not pay cash, a sale at the auction house, a meal at home, both counters locked at 18:00 while unloading still works
- [x] Update the Phase status summary in `design.md` only when the milestone is actually done
- [ ] Do not push before the decision-maker's manual check passes

## Out of Scope Reminder

Shop catalog, a second counter, clothes, tools, bait, boat fishing, the sea zone, NPCs, save/load, the other eight zones, food spoilage, grid bag, raw fish, and cooking anywhere but home. Boat fishing, when it comes, is a new action with its own `catch_table`. Clothes, tools, and bait need their own later counter, at Nonghyup or as a separate shop, and they reuse the hour fields. Do not add empty files for either.
