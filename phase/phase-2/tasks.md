# Phase 2 Tasks

Status: **Spec confirmed (2026-12-09), not started.** Ready for implementation.

## Milestones

### 2.0 Shell Seed (`src-tauri`, `GameView`)
- [ ] When `new_game` receives no seed, build one from the shell clock and pass it to `GameSession::new`
- [ ] Use that same helper for the session created at app startup
- [ ] Keep `DEFAULT_SEED` for tests and for an explicitly passed seed
- [ ] Add `seed` to `GameView` and the TypeScript DTO. Do not show it on the status line

### 2.1 Items, Inventory, Equipment (`content/`, `nagari-core`)
- [ ] Add `content/items.json` and load it from `Content::load_dir` / `from_json`
- [ ] Validate ids, slots, bag capacity, underwear durability, and the starter list
- [ ] Add instance inventory and the nine slots on the player/session. Uids come from a counter
- [ ] Implement `equip` / `unequip` (1 minute, no roll, hospital and death rules unchanged)
- [ ] Enforce carry limit, bag capacity, and the underwear swap-only rule
- [ ] Unit tests for swap, carry limit, and underwear unequip refusal

### 2.2 Comfort, Wear, and the Hall Supply (`nagari-core`, `content/locations.json`)
- [ ] Add required `sheltered` on locations and set it for the current 14 places
- [ ] Drift temperature toward the comfort target from the spec instead of toward a flat 50
- [ ] Tick worn underwear durability (1 per 180 minutes) and remove it at 0
- [ ] Grant `cotton_underwear` on arrival at `village_hall` when the player owns none
- [ ] Add `grant_items` and `restore_worn_underwear` to `ActionOutcome`; set the restore flag on `do_laundry` success
- [ ] Unit tests for the comfort formula, breakage, hall supply, and laundry repair

### 2.3 Starter Clothes
- [ ] Author the starter clothing and bag from the spec in `content/items.json`
- [ ] Apply `starter[]` when a session is created
- [ ] Confirm committed content still loads and Phase 1 actions still run

### 2.4 IPC (`src-tauri`)
- [ ] Add `equip_item` and `unequip_item` as thin commands
- [ ] `cargo check --workspace` and `cargo clippy --workspace`

### 2.5 UI (`src/`)
- [ ] Render equipped slots in the left column and carried items plus unequip controls in the story column
- [ ] Keep 1–9 keys for actions and exits only
- [ ] Leave the portrait frame as the empty grid

### 2.6 Verification
- [ ] `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`, `pnpm build`
- [ ] `pnpm tauri dev`: equip the cap, compare a wait at home with a wait on the breakwater, and start a second new game that is not a replay of the first
- [ ] Update the Phase status summary in `design.md` when the milestone is actually done

## Out of Scope Reminder

Shops, NPCs, save/load, the other eight zones, tool bonuses, and portrait files. The portrait, if it is committed later, is a 32×32 PNG from the decision-maker's local image model, and only if that model's license allows redistribution.
