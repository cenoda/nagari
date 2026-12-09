# Phase 3 Handoff — Scope & Spec (Planning Agent)

Status: **Scope not decided.** No spec or tasks yet. Written 2026-12-09 at the end of Phase 2.

## Your Role

You are a **planning agent, not an implementation agent**. Do not change code in `crates/`, `src-tauri/`, `src/`, or `content/`.

Your job:

1. Help the decision-maker pick the Phase 3 scope (the open item in `todo.md`).
2. After the scope is confirmed, write `phase/phase-3/spec.md` and `phase/phase-3/tasks.md` in the same format as `phase/phase-2/`.
3. Keep `design.md` (Phase status summary) and `todo.md` in sync, both in Korean.
4. Hand off to a separate implementation agent.

Read first: `AGENTS.md`, `design.md`, `todo.md`, `phase/phase-2/spec.md`, `phase/phase-2/tasks.md`.

## Where Things Stand

- Phase 1 (vertical slice) and Phase 2 (inventory and clothing) are done and pushed to `origin/main`.
- Content: 3 zones (`마을`, `마을 중앙`, `항구`), 14 locations, 12 actions, 8 items (`content/*.json`).
- Core state: minute clock, weather (re-rolled every 240 minutes), vitals, money, skills, traits, instance inventory, 9 worn slots, comfort target, underwear wear, village hall supply.
- Tests: `cargo test --workspace` has 87 passing tests. clippy and fmt are clean, and `pnpm build` passes.

## Phase 3 Candidates

The decision-maker has not chosen yet. Present these with tradeoffs and a recommendation. Do not decide for them.

| Candidate | Notes |
|---|---|
| Grid bag screen | Raised in the Phase 2 manual check: show carried items as slots/cells in a bag view instead of a text list. Today `carried` is a flat list and the bag only adds `capacity`. Decide whether this is UI only (core already owns the count and limit) or needs core changes (cell positions, item size). Keep it an original layout, not a copy of any specific game's inventory screen. |
| Shops & opening hours | `nonghyup_mart` exists. `mart_noodles` is an action, not an item. Needs prices, hours, and buy/sell rules. Pairs naturally with items. |
| NPCs | Schedules, locations over time, dialogue. Large. `design.md` lists world/NPC progression as a goal. |
| Save/load | JSON via serde (`AGENTS.md`). Note: `GameSession` holds `CoreRng` (`StdRng`). Saving RNG state deterministically needs a plan, because `StdRng` is not serde-serializable without extra features. Check before promising. |
| Remaining 8 zones | Content-heavy, no schema change expected (Phase 1 said so). Each new location also needs `sheltered`. |
| Seasonal clothing | With current items, exposed comfort skews hot in summer (~27°C noon: target in the 60s even with few clothes). Needs lighter items or a cooling rule before the calendar reaches June. |

## Lessons From Phase 2 (apply when writing the spec)

- **Check spec numbers against the real models before writing them.** Phase 2 assumed a 10°C March day. The weather model actually gives about 13–15°C in the daytime, so the breakwater felt warmer than home. The neutral had to move from 16 to 24°C after the manual check. Compute example values from `weather.rs` and `session.rs` constants, not from intuition.
- **Spell out state transitions over time.** "Travel" left open which location's shelter applies while walking. The decision (outdoor routes count as exposed) came only after testing. List edge cases like this in the spec.
- **Limits that change with equipment must be re-checked after the change.** Unequipping the bag could overflow the carry limit. Any new container or capacity rule needs "after-state" validation written into the spec.
- The decision-maker does the `pnpm tauri dev` manual check personally. Write that check as concrete click-by-click steps.
- Do not push implementation work before the decision-maker's manual check passes.

## Constraints Recap

- All rules and state live in `nagari-core`. `src-tauri` is thin, and the UI renders `GameView` only.
- No new dependencies without agreement. No dummy content, and no pre-built systems outside scope.
- `phase/` documents are in English. `design.md` and `todo.md` are in Korean.
