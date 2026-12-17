# Phase 9 Tasks

Status: **Done (2026-12-17).** Verified via workspace checks, balance simulation (with monthly loan repayment and combined open-sea fuel), `pnpm playtest:smoke`, and end-to-end WebView2 playtest across all checklist items.

## 9.1 Content and sea weather core

- [x] Add `content/sea.json` (monthly sea-state weights, wind-chill penalties, fishing/travel modifiers, forecast accuracy, repair cost/days, fuel costs) and validate in loader. Ensure bundled in Tauri build.
- [x] Add `crates/nagari-core/src/sea/` (`def.rs`, `mod.rs`, `tests.rs`): `SeaState`, 48-hour rolling queue, midnight forecast generation with deterministic error rolls, ferry status, and `BoatState`.
- [x] Extend `LocationDef` (`coastal`, `sea`, `weather_board`, `ferry_pier`, `boat_repair`), `ConnectionDef` (`sea_travel`), and `ActionDef` (`catch_count_min`, `catch_count_max`, `sea_affected`, `broadcast_windows`) with loader validation.
- [x] Update `content/locations.json` (`near_sea`, `open_sea`, flags) and `content/actions.json` (`near_sea_fishing`, `open_sea_fishing`, `watch_weather_forecast`, `sea_affected` on `shore_fishing` — the breakwater fishing action id).

## 9.2 Session integration and saves

- [x] Integrate sea weather into `tick.rs` (4-hour slot advance, midnight forecast refresh, 09:00 repair completion, coastal/sea wind-chill).
- [x] Add `session/sea.rs`: `repair_boat()` command, sea travel gating/fuel deduction/storm return hazard, multi-fish catch rolling, and forecast log formatting.
- [x] Extend `SaveState` with optional `sea` and `boat` fields; verify version-1 backward compatibility with pre-Phase-9 saves.
- [x] Extend `GameView` with sea state, boat status, harbor weather board, ferry notice, and travel lock reasons / fuel costs.

## 9.3 Shell, CLI and UI

- [x] Register `repair_boat` IPC command in `src-tauri/src/lib.rs` with autosave.
- [x] Update `src/types.ts`, add `src/ui/sea.ts` (shipyard repair panel, harbor weather board, ferry notice), update top bar, left column boat status, and travel fuel/lock display in `src/main.ts` and `src/styles.css`.
- [x] Update `crates/nagari-cli` with `repair` command and sea/forecast rendering.
- [x] Extend `tools/playtest/smoke.mjs` to verify sea weather display, harbor board, ferry status, and shipyard repair UI.

## 9.4 Verification

- [x] Balance simulation (`sea_balance.rs`): while paying the 250,000 KRW monthly loan installment on time (boat never lost), the simple wage/fishing bot reaches 3,000,000 KRW in cash on day 311/336/360 (seeds 2024/42/7, within year 1). With combined open-sea fuel (25,000 KRW), 1-cast net at fishing 8 is open sea > near sea > breakwater (>2x breakwater); 2-cast near sea is profitable even at fishing 2.
- [x] Ran `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (285 passed: core 272 + CLI 7 + shell 6), `pnpm build`, `pnpm playtest:smoke`, and full WebView2 E2E playtest (forecast windows 07/10/12h, ferry notice, harbor board, shipyard repair & 09:00 completion, near/open sea fishing with multi-catch & bag overflow, storm + boat-sold return guarantee).
- [x] Updated `design.md` and cleared `todo.md`. Phase 9 complete.
