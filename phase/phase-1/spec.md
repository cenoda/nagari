# Phase 1 Specification — Core Foundation & Vertical Slice

## Objective

Establish the end-to-end playable vertical slice across all architectural layers:
`content/` (JSON) -> `crates/nagari-core` (Rust core) -> `src-tauri` (IPC shell) -> `src/` (Vanilla TS UI).

By the end of Phase 1, a player can launch the Tauri desktop app, start a new session in **파도도 그렇군 거세면 나가리** on **2007-03-01**, inspect their time, weather, zone/location, money (KRW), and core vital stats, move between connected starter locations/zones, and perform actions with dynamic minute durations and 0–100% stat-driven probability checks.

## Scope

### In Scope

1. **Calendar & Minute-Based Clock (`nagari-core`)**
   - Real Gregorian calendar starting at `2007-03-01 07:00` (configurable start time in session init).
   - Minimum time resolution: 1 minute (`u32` elapsed minutes or structured `GameDateTime { year, month, day, hour, minute }`).
   - Zero external date crates (pure deterministic Gregorian calendar & leap-year arithmetic).
   - Season derivation (`Spring`, `Summer`, `Autumn`, `Winter`) from month.
   - Turn counter is independent from elapsed minutes.

2. **Weather & Environment (`nagari-core`)**
   - Basic weather states (e.g., `Clear`, `Cloudy`, `Rain`, `Windy`) and ambient temperature (`i16` or `f32` in °C).
   - Weather progression hooks when time advances across weather intervals (deterministic via core RNG).
   - Weather modifies action/travel durations (e.g., rain increases outdoor walking duration).

3. **2-Tier Spatial Model (`nagari-core` + `content/`)**
   - `Zone` (district-level area; full world target is 10 island zones + sea = 11 zones as defined in `design.md`).
   - `Location` (concrete place belonging to a `Zone`, e.g., protagonist's home in `마을`, village hall & health center in `마을 중앙`, pier/breakwater in `항구`).
   - Explicit connections between locations (intra-zone and inter-zone travel edges) with base travel minutes and outdoor flag (so weather modifiers apply cleanly).

4. **Player State (`nagari-core`)**
   - `money_krw: i64` (non-stat currency; 0 KRW does not kill the player).
   - Core vital stats:
     - `health` (0..=100)
     - `hunger` (0..=100)
     - `temperature` (body/comfort temperature index or °C-based comfort value)
     - `stress` (0..=100)
     - `pain` (0..=100)
   - Minimal extensible fields for secondary stats (`muscle`, `skills` map) and `traits` list so probability calculations can reference them without refactoring later.

5. **Actions, Dynamic Duration & Probability Resolution (`nagari-core`)**
   - Data-driven `ActionDef` loaded from `content/` JSON.
   - Base duration in minutes modified dynamically by weather and player condition (minimum 1 minute).
   - Probability resolution:
     - Compute `success_chance` clamped to `0..=100` (percentage) from base chance + stat/skill modifiers.
     - Roll deterministically using core-owned seeded RNG (`rand::rngs::StdRng`).
     - Apply success or failure stat/money deltas and emit structured log entries.
   - Time advancement applies passive vital changes over elapsed minutes (e.g., gradual hunger increase) and triggers weather updates.
   - Emergency hook when `health == 0`: route through a dedicated health-center survival check outcome (exact medical/permadeath tuning will be refined in a later phase, but Phase 1 must represent alive/hospitalized/deceased state cleanly without panicking).

6. **Content Loader & Starter Content (`nagari-core` + `content/`)**
   - Add `serde`, `serde_json`, `rand` to `crates/nagari-core/Cargo.toml` when implementing.
   - Load and validate `content/zones.json`, `content/locations.json`, `content/actions.json` (referential integrity checks: every location references a valid zone, every travel target exists, every action location/tag is valid).
   - Phase 1 starter content covers the real core living area of **파도도 그렇군 거세면 나가리**:
     - `마을` (주거 구역): 주인공 집 등
     - `마을 중앙`: 마을회관, 보건소 등
     - `항구`: 어선 선착장/방파제 등
   - Remaining 8 zones from `design.md` will be added in subsequent phases without schema breakage.

7. **Tauri IPC Layer (`src-tauri`)**
   - Add path dependency `nagari-core` to `src-tauri/Cargo.toml` (plus `serde`, `serde_json` if needed for command DTOs).
   - Manage `Mutex<GameSession>` in Tauri managed state.
   - Thin IPC commands only (zero game logic in `src-tauri`):
     - `get_state` -> returns serializable `GameView` snapshot (clock, weather, current zone/location, exits, available actions, player vitals/money, recent logs, game status).
     - `perform_travel(target_location_id: String)` -> executes travel turn and returns updated `GameView`.
     - `perform_action(action_id: String)` -> executes action turn and returns updated `GameView`.
     - `new_game(seed: Option<u64>)` -> resets session deterministically and returns `GameView`.

8. **Minimal Playable UI (`src/`)**
   - Vanilla TypeScript (`strict`, no `any`), HTML5, CSS only.
   - Layout regions aligned with `design.md`:
     - Top bar: date/time (`2007년 3월 1일 ...`), weather/ambient temp, current zone & location, money (`원`).
     - Side panel: dot-character status placeholder frame, core vital stats display, minimap placeholder frame.
     - Main area: scrollable text log + available movement & action buttons (displaying estimated duration and computed success chance returned by core).
   - UI holds no authoritative game state; every interaction invokes Tauri IPC and renders the returned `GameView`.

### Out of Scope (Deferred to Later Phases)

- Inventory, item usage, 9 equipment/clothing slots (`모자, 외투, 상의, 하의, 속옷, 양말, 신발, 손도구, 가방`) & underwear wear/village-hall replenishment mechanics (Phase 2).
- NPC entities, schedules, dialogue, relationships (Phase 3).
- Economy, shops, job shifts, operating hours (Phase 3/4).
- Food spoilage, illnesses, deep medical/permadeath balancing (Later phases).
- Save/load file persistence UI (Phase 2 or 3, though core structs should derive `Serialize`/`Deserialize` cleanly).
- Actual 2D pixel art assets and interactive minimap rendering.

## Technical Constraints

- Follow `AGENTS.md` strictly:
  - `crates/nagari-core` must NEVER depend on `tauri` or `tauri-*`.
  - No extra crates/packages beyond `serde`, `serde_json`, `rand` without user approval.
  - All randomness strictly in `nagari-core` via seeded `StdRng` (reproducible runs).
  - UTF-8, LF line endings.
  - `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`, and TypeScript typecheck must pass with zero warnings.

## Verification Criteria

1. `cargo test --workspace` covers:
   - Gregorian calendar rollover (month lengths, 2007 non-leap vs 2008 leap year Feb 29, seasons).
   - Deterministic RNG reproducibility (same seed + same command sequence = identical final state).
   - Dynamic duration modifier (e.g., rain increases outdoor travel duration, minimum 1 min enforced).
   - Probability clamping (`0..=100`) and success/failure branching.
   - Content loader referential integrity validation (rejects broken zone/location references) + validates committed `content/` files.
2. `cargo clippy --workspace` passes with 0 warnings.
3. `pnpm tsc --noEmit` (or `pnpm build`) passes with 0 errors in strict mode.
4. `pnpm tauri dev` launches cleanly and allows performing travel/actions end-to-end.
