# Phase 7 Tasks

Status: **Done.** Spec approved, implemented, automated checks passed, and manual GUI acceptance confirmed.

## 7.1 Calendar and content

- [x] Bundle solar_terms.json and load sleep_spot. Reuse World::storage_location. Test missing flags, invalid times, dates, duplicates and order.
- [x] Test exact anchors, interpolation with decreasing times, Feb 29, Dec–Jan, and minutes immediately before and at both daylight boundaries.

## 7.2 Core and persistence

- [x] Extend vitals, feedback, session and v1 save validation together. Test legacy JSON with all four fields absent, malformed ranges and mid-night restore.
- [x] Integrate minute accounting for every time-consuming command. Test split versus continuous elapsed time, both clamps, band edges, fatigue 69/70/89/90, preview versus execution and unaffected guaranteed actions.
- [x] Test sleep in both location types, latency consuming the full budget, crossing sunset and sunrise, emergency interruption, one turn, weather and hunger ticks and unchanged state on rejection.
- [x] Test overnight absence across midnight, travel to and from home, sleeping away, returning before sunrise and staying home. Verify roll bounds for zero, half and full absence, category selection, protected assets and skip paths without RNG consumption.
- [x] Exercise each storage transfer ending at sunrise with prior absence and a forced winning seed. Verify inventory identities and cash conservation accounting for loss.
- [x] Compare uninterrupted play with save/load immediately before and after sunrise, including subsequent RNG, event order and no duplicate loss. Check serialized views and summaries for hidden data.

## 7.3 Shell and UI

- [x] Register perform_sleep, wire types, mutation result and autosave. Render daylight, fatigue, options and Korean feedback. Test invalid minutes and blocked statuses.
- [x] Run cargo fmt --all, cargo check --workspace, cargo clippy --workspace, cargo test --workspace and pnpm build. Resolve warnings and regressions.
- [x] In pnpm tauri dev verify light/dark layouts, shortcuts, sleep at home versus hidden outside, dawn feedback and reload. Record actual checks and any unverified cases.
- [x] Update design.md and todo.md. Leave final manual acceptance pending until the decision-maker confirms it.

## Verification notes

- Automated: `cargo fmt --all`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` (no warnings), `cargo test --workspace` (178 core + 4 shell tests pass), `pnpm build` (`tsc` + `vite build` pass).
- Manual acceptance confirmed by the decision-maker after revising sleep to a single `잠들기` action inside `할 일` at `sleep_spot` locations with a 1–12h picker modal. Overnight theft was not triggered live during playthrough and relies on automated core/save unit tests.
