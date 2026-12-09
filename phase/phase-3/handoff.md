# Phase 3 Handoff — Implementation Agent

Status: **Spec written (2026-12-09).** Scope is closed. Read `phase/phase-3/spec.md` and `phase/phase-3/tasks.md`. Do not reopen the candidate list below.

## Your Role

You are the **implementation agent**. Implement `spec.md` only. Do not add a shop catalog, a boat, NPCs, save/load, a grid bag, or the other eight zones.

When a milestone is actually done, update the Phase status summary in `design.md`. Do not push before the decision-maker finishes the click-by-click check in the spec.

## Decisions Already Made

- `shore_fishing` grants one fish, never cash. Species comes from a second weighted roll on the fishing skill.
- Sell at `auction_house` only. Cook at `home` only. No raw eating.
- `mart_noodles` and the sell actions are open from 08:00 and closed from 18:00. An action already started finishes. Travel is not gated.
- Wage actions (`sort_nets`, `unload_catch`, and the rest) still pay cash.
- Clothes, tools, and bait need a later counter, at Nonghyup or as its own shop. Boat fishing is a later action with its own `catch_table`. Neither exists in this phase.

## Later, Not Now

- Boat fishing on the sea zone. The catch-table field is the extension point. Do not add a boat flag.
- A counter for clothes, tools, and bait. Reuse the hour fields. Do not add `shops.json` in this phase.

## Candidates That Were Not Picked

Grid bag, NPCs, save/load, the other eight zones, seasonal clothes. Save/load still has an open design problem: `CoreRng` wraps `StdRng`, which is not serde-serializable as used. Do not start it from this phase.
