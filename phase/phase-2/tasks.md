# Phase 2 Tasks

Status: **Done (2026-12-09).** Manual check passed. Post-check changes: exposed comfort neutral 16→24°C, outdoor routes count as exposed while walking.

## Milestones

### 2.0 Shell Seed (`src-tauri`, `GameView`)
- [x] When `new_game` receives no seed, build one from the shell clock and pass it to `GameSession::new`
- [x] Use that same helper for the session created at app startup
- [x] Keep `DEFAULT_SEED` for tests and for an explicitly passed seed
- [x] Add `seed` to `GameView` and the TypeScript DTO. Do not show it on the status line

### 2.1 Items, Inventory, Equipment (`content/`, `nagari-core`)
- [x] Add `content/items.json` and load it from `Content::load_dir` / `from_json`
- [x] Validate ids, slots, bag capacity, underwear durability, and the starter list
- [x] Add instance inventory and the nine slots on the player/session. Uids come from a counter
- [x] Implement `equip` / `unequip` (1 minute, no roll, hospital and death rules unchanged)
- [x] Enforce carry limit, bag capacity, and the underwear swap-only rule
- [x] Unit tests for swap, carry limit, and underwear unequip refusal

### 2.2 Comfort, Wear, and the Hall Supply (`nagari-core`, `content/locations.json`)
- [x] Add required `sheltered` on locations and set it for the current 14 places
- [x] Drift temperature toward the comfort target from the spec instead of toward a flat 50
- [x] Tick worn underwear durability (1 per 180 minutes) and remove it at 0
- [x] Grant `cotton_underwear` on arrival at `village_hall` when the player owns none
- [x] Add `grant_items` and `restore_worn_underwear` to `ActionOutcome`; set the restore flag on `do_laundry` success
- [x] Unit tests for the comfort formula, breakage, hall supply, and laundry repair

### 2.3 Starter Clothes
- [x] Author the starter clothing and bag from the spec in `content/items.json`
- [x] Apply `starter[]` when a session is created
- [x] Confirm committed content still loads and Phase 1 actions still run

### 2.4 IPC (`src-tauri`)
- [x] Add `equip_item` and `unequip_item` as thin commands
- [x] `cargo check --workspace` and `cargo clippy --workspace`

### 2.5 UI (`src/`)
- [x] Render equipped slots in the left column and carried items plus unequip controls in the story column
- [x] Keep 1–9 keys for actions and exits only
- [x] Leave the portrait frame as the empty grid

### 2.6 Verification
- [x] `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`, `pnpm build`
- [x] `pnpm tauri dev`: equip the cap, compare a wait at home with a wait on the breakwater, and start a second new game that is not a replay of the first
- [x] Update the Phase status summary in `design.md` when the milestone is actually done

## Out of Scope Reminder

Shops, NPCs, save/load, the other eight zones, tool bonuses, and portrait files. The portrait, if it is committed later, is a 32×32 PNG from the decision-maker's local image model, and only if that model's license allows redistribution.
