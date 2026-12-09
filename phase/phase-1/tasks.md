# Phase 1 Tasks & Handoff Log

Status: **Completed (Milestones 1.1–1.5 verified; UI polish reviewed and accepted 2026-12-09)**

## Milestones

### 1.1 Core Time, Calendar & Weather (`crates/nagari-core`)
- [x] Add `serde`, `serde_json`, `rand` to `crates/nagari-core/Cargo.toml`
- [x] Implement `time` module: `GameDateTime` (starting `2007-03-01`), `Season`, minute advancement, Gregorian leap-year calendar math
- [x] Implement `weather` module: `WeatherKind`, ambient temperature, deterministic weather progression
- [x] Unit tests for calendar boundaries, leap years, and weather determinism

### 1.2 Player State, Spatial Model & Action Engine (`crates/nagari-core`)
- [x] Implement `world` module: `Zone`, `Location`, `TravelEdge`, world graph validation
- [x] Implement `player` module: `money_krw`, `Vitals` (health, hunger, temperature, stress, pain), extensible secondary stats/skills/traits
- [x] Implement `action` & `rng` modules: dynamic duration calculation, 0–100% probability computation, deterministic `StdRng` roll resolution, log entry generation, `health == 0` emergency state handling
- [x] Implement `session` module: `GameSession`, `GameView` DTO, turn execution (`travel`, `perform_action`), passive vital drift over elapsed minutes
- [x] Unit tests for determinism, probability clamping, rain travel penalty, and zero-health handling

### 1.3 Content Schema, Loader & Starter World Data (`crates/nagari-core` + `content/`)
- [x] Implement JSON loader + cross-reference validator in `nagari-core`
- [x] Author real starter JSON files in `content/` for **파도도 그렇군 거세면 나가리** (`마을`, `마을 중앙`, `항구` + starter locations and actions)
- [x] Unit tests using in-memory JSON fixtures (invalid reference rejection) and real `content/` load verification

### 1.4 Tauri IPC Shell (`src-tauri`)
- [x] Add `nagari-core` path dependency to `src-tauri/Cargo.toml`
- [x] Wire `GameSession` in Tauri managed state and expose thin IPC commands (`get_state`, `perform_travel`, `perform_action`, `leave_hospital`, `new_game`)
- [x] Verify `cargo check --workspace` and `cargo clippy --workspace`

### 1.5 Minimal Playable UI (`src/`)
- [x] Define strict TypeScript DTO types matching `GameView`
- [x] Build clean layout in `index.html`, `src/styles.css`, `src/main.ts` (top status bar, character/stats/minimap sidebar with placeholders, scene/latest-changes panel + collapsible history log, movement/action buttons)
- [x] End-to-end verification (`cargo test --workspace`, `cargo clippy --workspace`, `cargo fmt --all`, `pnpm build`, `pnpm tauri dev` smoke test)
- [x] Update `design.md` Phase status summary upon completion

## Implementation Notes

- New modules in `crates/nagari-core`: `time`, `weather`, `rng`, `player`, `world`, `action`, `content`, `session`.
- Content schema: `zones.json` (`zones[]`), `locations.json` (`start_location`, `emergency_destination`, `locations[]` with symmetric `connections[]`), `actions.json` (`actions[]` with optional upfront `cost_krw`, `base_minutes`, `base_success_chance`, `chance_modifiers[]`, `success`/`failure` outcome deltas).
- `chance_modifiers[].source` supports `skill:<id>`, `muscle`, `trait:<id>`, `stat:<vital>`; the loader validates the source syntax, not the existence of skill/trait ids.
- Paid actions (`cost_krw > 0`) check `player.money_krw >= cost_krw` before consuming a turn or rolling RNG, returning `SessionError::InsufficientFunds` otherwise; `ActionView` exposes `costKrw` and `canAfford` for UI display/locking.
- Duration formula: base minutes × (100 + penalties) / 100, clamped to at least 1 minute. Outdoor rain +50%, outdoor wind +20%, pain ≥ 60 +20%, hunger ≥ 80 +20%, health ≤ 30 +25%.
- Passive drift per elapsed minute: hunger +1 / 30 min, stress +1 / 120 min, pain −1 / 180 min, comfort temperature moves toward 50 / 60 min, health −1 / 60 min while hunger ≥ 80.
- Weather rerolls every 240 minutes using the core `StdRng`; season-weighted kinds plus a diurnal temperature offset (no extra randomness).
- `health == 0`: single survival roll at 60%. Success → `hospitalized`, health set to 20, moved to `emergency_destination`; `travel` and `perform_action` return `SessionError::Hospitalized` until the player explicitly calls `discharge` (`leave_hospital`, no turn cost). Failure → `deceased`, all turn commands return `SessionError::Deceased`.
- `GameView` exposes `latestEvents` (only entries from the most recent command) and `latestChanges` (`ChangeView[]` with core-computed `positive`/`negative`/`neutral` tones) alongside the full `log` history so the UI presents current turn deltas cleanly while keeping history collapsible.
- `src-tauri` holds `AppState { content, Mutex<GameSession> }` and resolves `content/` from `NAGARI_CONTENT_DIR`, workspace `../content` / `content` first in debug builds (avoiding stale `target/debug/content` copies), and bundled `resource_dir()/content` first in release builds. `content/*.json` is mapped into the bundle as `content/` in `tauri.conf.json`.
- UI never computes game values: durations, success chances, affordability, change tones, labels, date/weekday text, and status strings all come from `GameView`.

## Handoff Notes

- 2026-12-09: Phase 1 specification and task breakdown finalized. All initial design decisions locked in `design.md`: administrative setting (`파도도 그렇군 거세면 나가리`), 11-zone topology, 9 clothing/equipment slots (including coat), `2007-03-01` start, minute-based independent turns, KRW currency, 5 core vitals + secondary stats/skills/traits, 0–100% stat-based dice rolls, and health-center probabilistic permadeath concept. Ready to begin Milestone 1.1.
- 2026-12-09: Implemented Milestones 1.1–1.5 end to end. `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`, `pnpm build` (strict `tsc` + Vite) all pass with zero warnings.
- 2026-12-09 (Review pass): Fixed upfront `cost_krw` enforcement on paid actions (`get_treatment`, `mart_noodles`) so 0 KRW cannot buy noodles/treatment for free; removed implicit discharge side-effect in `travel`/`perform_action` so `SessionError::Hospitalized` is enforced until explicit `leave_hospital`; fixed `do_laundry` temperature modifier sign (`+1`) and `help_neighbor_chores` `outdoor: true`; prioritized workspace `../content` over `target/debug/content` in debug builds; aligned turn counter increment before mid-turn weather ticks; added action/cost/skill_gain validation and UI locked-button preservation.
- 2026-12-09 (UX update): Added `latestEvents` and `latestChanges` (`ChangeView` / `ChangeTone`) to `GameView` and reworked the main view to highlight current situation + what changed, with full history in a collapsible `<details>` block. Verified with 54 passing core tests and live `pnpm tauri dev` desktop launch. Next session will polish UI to close out Phase 1.
- 2026-12-09: Temporary Phase-1 tunings that later phases may replace: survival chance 60%, `new_game` defaulting to the fixed `DEFAULT_SEED` (tracked in `todo.md`), free-of-charge hospital discharge, and skill/trait modifier ids validated by syntax only.
- 2026-12-09: Deliberately untouched (out of scope): inventory/clothing, NPCs, shops/operating hours, food spoilage, save/load UI, pixel art assets, interactive minimap.
- 2026-12-09 (UI polish): Replaced the card/pill dashboard with a reading-first layout: one-line top bar (time, date·season, weather, money), left "body" column, right story column (place → latest result → actions/exits → collapsed history). Removed turn counter, status pill, and the character/minimap placeholders (re-add when real assets exist). Core now exposes `PlayerView.vitals: VitalView[]` (`kind`, `label`, `value`, `condition`, `level`) via `VitalKind::condition`; `danger` boundaries reuse the duration-penalty thresholds. Choices are keyboard-selectable with 1–9; "new game" needs a second click within 3 s. Fixed the stale "no actions" note and invalid `cursor` CSS.
- 2026-12-09 (UI polish 2): Neutral gray palette (no cream/amber), removed the left-border quote block, hospital banner in ink. Restored the character pixel slot (empty 8×8 grid frame) and added an SVG minimap of the current location and its exits (clickable to travel, other-zone nodes dashed) in the left column; both hidden under 760px width.
- 2026-12-09 (Minimap direction fix): Minimap placed exits by list index, so directions flipped between locations. Added required `map: { x, y }` (north-up grid) to every location in `content/locations.json`; `LocationView`/`ExitView` expose `map`, and the minimap places each exit at `atan2` of the coordinate delta. Vital condition labels switched to short noun forms (e.g. `배고픔`, `탈진`).
- 2026-12-09 (Final review): Decision-maker accepted the UI. Known limits left for later phases: muscle is no longer shown as a standalone readout (only as a change delta); the loader does not reject two neighbors sharing the same map direction (current content min gap is 34° at `village_hall`), so check the minimap when adding locations; the character slot is an empty grid until a pixel asset exists; portrait/minimap are hidden below 760px width.
