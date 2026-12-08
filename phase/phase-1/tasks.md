# Phase 1 Tasks & Handoff Log

Status: **Planned (Ready for Implementation — No Open Blockers)**

## Milestones

### 1.1 Core Time, Calendar & Weather (`crates/nagari-core`)
- [ ] Add `serde`, `serde_json`, `rand` to `crates/nagari-core/Cargo.toml`
- [ ] Implement `time` module: `GameDateTime` (starting `2007-03-01`), `Season`, minute advancement, Gregorian leap-year calendar math
- [ ] Implement `weather` module: `WeatherKind`, ambient temperature, deterministic weather progression
- [ ] Unit tests for calendar boundaries, leap years, and weather determinism

### 1.2 Player State, Spatial Model & Action Engine (`crates/nagari-core`)
- [ ] Implement `world` module: `Zone`, `Location`, `TravelEdge`, world graph validation
- [ ] Implement `player` module: `money_krw`, `Vitals` (health, hunger, temperature, stress, pain), extensible secondary stats/skills/traits
- [ ] Implement `action` & `rng` modules: dynamic duration calculation, 0–100% probability computation, deterministic `StdRng` roll resolution, log entry generation, `health == 0` emergency state handling
- [ ] Implement `session` module: `GameSession`, `GameView` DTO, turn execution (`travel`, `perform_action`), passive vital drift over elapsed minutes
- [ ] Unit tests for determinism, probability clamping, rain travel penalty, and zero-health handling

### 1.3 Content Schema, Loader & Starter World Data (`crates/nagari-core` + `content/`)
- [ ] Implement JSON loader + cross-reference validator in `nagari-core`
- [ ] Author real starter JSON files in `content/` for **파도도 그렇군 거세면 나가리** (`마을`, `마을 중앙`, `항구` + starter locations and actions)
- [ ] Unit tests using in-memory JSON fixtures (invalid reference rejection) and real `content/` load verification

### 1.4 Tauri IPC Shell (`src-tauri`)
- [ ] Add `nagari-core` path dependency to `src-tauri/Cargo.toml`
- [ ] Wire `GameSession` in Tauri managed state and expose thin IPC commands (`get_state`, `perform_travel`, `perform_action`, `new_game`)
- [ ] Verify `cargo check --workspace` and `cargo clippy --workspace`

### 1.5 Minimal Playable UI (`src/`)
- [ ] Define strict TypeScript DTO types matching `GameView`
- [ ] Build clean layout in `index.html`, `src/styles.css`, `src/main.ts` (top status bar, character/stats/minimap sidebar with placeholders, text log, movement/action buttons)
- [ ] End-to-end verification (`cargo test --workspace`, `cargo clippy --workspace`, `cargo fmt --all`, `pnpm build`, `pnpm tauri dev` smoke test)
- [ ] Update `design.md` Phase status summary upon completion

## Handoff Notes

- 2026-12-09: Phase 1 specification and task breakdown finalized. All initial design decisions locked in `design.md`: administrative setting (`파도도 그렇군 거세면 나가리`), 11-zone topology, 9 clothing/equipment slots (including coat), `2007-03-01` start, minute-based independent turns, KRW currency, 5 core vitals + secondary stats/skills/traits, 0–100% stat-based dice rolls, and health-center probabilistic permadeath concept. Ready to begin Milestone 1.1.
