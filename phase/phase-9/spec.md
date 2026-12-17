# Phase 9 — Sea weather, boat repair, boat fishing and forecasts

Status: **Done (2026-12-17).** Verified in unit/balance tests, `pnpm playtest:smoke`, and full WebView2 E2E playtest. Numbers remain provisional and live in `content/sea.json` (plus extensions to `content/locations.json` and `content/actions.json`).

Goal: bring the East Sea into the daily loop. Wind and waves vary by season (no tides), affect coastal/sea work and ferry operations, and can be anticipated through 2000s-era forecasts that occasionally miss. Once the player pays to repair their broken boat at the shipyard, the `sea` zone (`near_sea` and `open_sea`) opens up as a weather-gated, fuel-costing, higher-return fishing loop that helps pay off the Phase 8 loan.

## Scope

In:
- Sea state (wind/wave severity) with seasonal bias (winter NW monsoon, calmer summer), advancing on the existing 4-hour weather slot.
- Sea weather effects: departure and open-sea restrictions, breakwater/sea fishing penalties and storm hazard, coastal/sea wind-chill temperature penalty, and passenger ferry cancellation status.
- Lump-sum boat repair at `shipyard` (pay once, ready after `repair_days` at 09:00).
- Opening the `sea` zone with two locations (`near_sea`, `open_sea`), sea travel rules (ownership + repair + weather gate + departure fuel cost; return always allowed), and boat fishing actions using the existing 4 fish species with multi-fish catches and upgraded catch weights.
- 2000s forecasts: TV/radio forecast at `home` (scheduled broadcast windows), harbor weather board at `fishing_dock` and `auction_house` (always readable), and ferry cancellation notice at `passenger_pier`.
- Core module `sea`, save compatibility (save version 1), CLI, UI, and smoke playtest coverage.

Out:
- Tides (East Sea tidal range is negligible).
- Village PA loudspeaker broadcasts.
- New fish species, bait, fishing rods, boat upgrades, or fuel items (existing 4 fish species only; `ActionDef` catch counts stay data-driven so many species can be added later).
- Riding the passenger ferry to the mainland.
- Sea rescue fees, boat damage/maintenance after repair, or house rent renewal.

## Approved decisions (2026-12-16)

1. **Lump-sum boat repair**: pay a single lump sum (`3,000,000 KRW`, provisional — used-parts engine overhaul rather than a full 12M+ new engine replacement) at `shipyard` to repair the broken boat (no multi-stage parts/progress bar).
2. **Open the `sea` zone with two locations**: `near_sea` (앞바다) and `open_sea` (먼바다), connected as `fishing_dock` ↔ `near_sea` ↔ `open_sea`.
3. **Reuse existing 4 fish species** (`halfbeak`, `rockfish`, `black_rockfish`, `black_sea_bream`) with multi-fish catch counts and upgraded weights, plus per-departure fuel cost in cash. Keep catch tables purely data-driven for future species expansion.
4. **Forecast channels**: `home` TV/radio broadcasts + `fishing_dock`/`auction_house` harbor board + `passenger_pier` ferry status.

## Sea state and seasonal weather

Add `SeaState` enum (ordered by severity, serialized as `snake_case`):
- `Calm` (`잔잔함`, level 0): ideal sea, all departures and ferry normal.
- `Breezy` (`너울`, level 1): light swell; `near_sea` and `open_sea` open; minor fishing penalty.
- `Choppy` (`풍랑`, level 2): rough swell; `near_sea` open with penalty, `open_sea` departure blocked, ferry runs with warning or cancels at `Rough`.
- `Rough` (`높은 파도`, level 3): all departures from `fishing_dock` blocked; ferry cancelled; breakwater fishing heavily penalized; returning from sea takes longer and risks injury/stress.
- `Storm` (`폭풍`, level 4): all departures blocked; ferry cancelled; breakwater fishing blocked (`파도가 너무 거세다`); being at sea incurs heavy return time, stress, and wave injury risk.

Seasonal bias lives in `content/sea.json` as 12 monthly weight tables (Jan–Dec) for `[Calm, Breezy, Choppy, Rough, Storm]`, reflecting East Sea / Ulleungdo patterns:
- Winter (Nov–Feb): strong NW monsoon → higher `Choppy`/`Rough`/`Storm` weights.
- Spring/Autumn (Mar–May, Sep–Oct): mixed fronts → moderate `Breezy`/`Choppy`, occasional `Rough`.
- Summer (Jun–Aug): mostly `Calm`/`Breezy`, rare summer `Storm`.

Transition rule (every 4-hour weather slot, synchronized with `Weather`):
- Sea state has persistence: 40% chance to stay at the current level, 35% chance to move at most ±1 step toward a monthly-weighted target, 25% chance to shift up to ±2 steps toward the target.
- When `WeatherKind` is `Windy`, `Rain`, or `Snow`, minimum target level is bumped by +1 (clamped to `Storm`).

## Rolling schedule and forecasts

To make forecasts genuinely predictive while keeping full determinism and save/load stability:
- `SeaWeatherState` keeps a rolling queue of upcoming 4-hour sea states for the next **12 slots** (48 hours = today remaining + tomorrow + day after tomorrow), plus a pre-rolled **forecast summary** for `today`, `tomorrow`, and `day_after_tomorrow` (each holding peak sea state and whether precipitation is expected).
- At game start, fill the 12-slot queue and build the initial forecast.
- Every 4-hour weather slot: pop the front slot as the new active `SeaState`, push one new slot to the back using the core RNG.
- Every midnight (00:00): refresh the forecast summaries from the queue. For each day's forecast, apply an accuracy roll using the core RNG:
  - `today`: 90% accurate, 10% off by ±1 sea level.
  - `tomorrow`: 80% accurate, 20% off by ±1 sea level.
  - `day_after_tomorrow`: 65% accurate, 35% off by ±1–2 sea levels.
- Forecasts are never re-rolled when read; checking TV/radio or the harbor board reads the stored forecast for the current day.

### Forecast access points

1. **TV / Radio at `home`**:
   - New action `watch_weather_forecast` (`일기예보 듣기`) at `home`: 5 minutes, 100% success, free.
   - Available during broadcast windows (`07:00–09:00`, `12:00–13:00`, `19:00–21:00`). Outside those windows it is locked with `예보 방송 시간이 아니다 (07–09, 12–13, 19–21시)`.
   - Logs today's remaining sea state, tomorrow's forecast, and day-after-tomorrow's forecast.
2. **Harbor weather board (`weather_board: true`)**:
   - Set on `fishing_dock` and `auction_house`.
   - Displayed directly in the UI location panel (and CLI `sea`/`forecast` view) with no time cost: current sea state, departure status (`앞바다/먼바다 출항 가능 여부`), and today/tomorrow marine forecast.
3. **Passenger ferry notice (`ferry_pier: true`)**:
   - Set on `passenger_pier`.
   - Displayed in the UI/CLI when at `passenger_pier`: today's ferry status (`정상 운항` when sea state ≤ `Choppy`, `풍랑으로 결항` when `Rough` or `Storm`).

## Sea weather gameplay effects

1. **Exposed coastal & sea wind-chill**:
   - Add optional `coastal: bool` (default false) and `sea: bool` (default false) to `LocationDef`.
   - Coastal locations (`passenger_pier`, `fishing_dock`, `breakwater`) and sea locations (`near_sea`, `open_sea`) get an extra temperature target penalty when exposed:
     - `Breezy`: −2, `Choppy`: −5, `Rough`: −9, `Storm`: −14 (on top of existing outdoor/coat rules).
2. **Fishing success & hazard**:
   - Actions with `sea_affected: bool` (set on `breakwater_fishing`, `near_sea_fishing`, `open_sea_fishing`):
     - Sea state chance modifier: `Calm` +0, `Breezy` −5, `Choppy` −15, `Rough` −30, `Storm` blocked (`파도가 너무 거세 작업을 할 수 없다`).
     - This modifier stacks with body condition modifiers (still subject to the existing −40% total penalty floor and 95% cap).
     - On failure in `Choppy` or worse, add extra stress (+2/+4) and pain (+2/+5) to reflect rough swells.
3. **Sea travel time & hazard**:
   - Sea connections (`sea_travel: bool` on `ConnectionDef`):
     - Travel time penalty: `Breezy` +10%, `Choppy` +25%, `Rough` +50%, `Storm` +80%.
     - Returning in `Rough` adds stress +3 and pain +2; returning in `Storm` adds stress +6, pain +5, and health −5.

## Boat repair

State in `BoatState` (inside `sea` module):
- `status`: `Broken`, `InRepair { ready_on: Date }`, `Ready`
- Note: ownership remains owned by `FinanceState.boat_owned` (single source of truth). If `finance.boat_owned` is `false` (sold by Suhyup), the boat cannot be repaired or used regardless of `BoatState`.

Rules (`content/sea.json`):
- `repair_cost_krw`: `3000000` (provisional — used-parts engine overhaul at the shipyard)
- `repair_days`: `3` (calendar days; ready at 09:00 on `today + repair_days`)
- `repair_handover_minutes`: `30`
- `shipyard_opens_hour`: `8`, `shipyard_closes_hour`: `18`
- New location flag `boat_repair: true` on `shipyard`.
- New command `repair_boat()`:
  - Reject before any change if: not alive, not at `shipyard`, outside 08:00–18:00, `!finance.boat_owned` (`배가 없다`), already `InRepair` (`수리가 진행 중이다`), already `Ready` (`배는 이미 수리되었다`), or wallet `< repair_cost_krw` (`돈이 모자란다`).
  - Deduct `repair_cost_krw` from wallet, set `InRepair { ready_on: today + repair_days }`, tick `repair_handover_minutes` (1 turn), log handover message with completion date.
- At 09:00 each day (in `tick_minute`): if `InRepair { ready_on }` and `today >= ready_on` and `finance.boat_owned`, set `status = Ready` and log completion message.

## Sea zone and boat fishing

### Locations (`content/locations.json`)
Add two locations in `zone_id: "sea"`:
1. `near_sea` (`앞바다`): sheltered `false`, `sea: true`, map `{ "x": 8, "y": 14 }`. Connected to `fishing_dock` (25 min, `outdoor: true`, `sea_travel: true`) and `open_sea` (35 min, `outdoor: true`, `sea_travel: true`).
2. `open_sea` (`먼바다`): sheltered `false`, `sea: true`, map `{ "x": 10, "y": 17 }`. Connected to `near_sea` (35 min, `outdoor: true`, `sea_travel: true`).

Note: `zones.json` already has `"sea"`, so once these two locations exist, `GameView.zones` automatically marks `바다` as playable on the full island map.

### Sea travel gating (`perform_travel`)
When traversing a `sea_travel: true` connection:
- **Outbound** (`fishing_dock` → `near_sea`):
  - Requires `finance.boat_owned` (`배가 없어 출항할 수 없다`).
  - Requires `boat.status == Ready` (`배가 고장 나 출항할 수 없다` / `배를 수리하는 중이다`).
  - Requires `sea_state <= Choppy` (`파도가 거세 출항이 통제되었다`).
  - Requires wallet ≥ `fuel_cost_near_krw` (`10000` KRW; `기름값이 모자란다`). Deducts fuel cost before ticking.
- **Further outbound** (`near_sea` → `open_sea`):
  - Requires `sea_state <= Breezy` (`너울이 거세 먼바다로 나갈 수 없다`).
  - Requires wallet ≥ `fuel_cost_open_krw` (`15000` KRW; `기름값이 모자란다`). Deducts fuel cost before ticking.
- **Inbound** (`open_sea` → `near_sea`, `near_sea` → `fishing_dock`):
  - Always allowed (even if weather turned `Rough`/`Storm` or boat was sold at 16:30 while at sea — player is never stranded at sea). No extra fuel cost.
- **Emergency rescue from sea**:
  - If health hits 0 at `near_sea` or `open_sea` and player survives, existing emergency transfer moves player to `health_center` with a log note that neighbors towed the boat back to `fishing_dock`.

### Boat fishing actions (`content/actions.json`)
Extend `ActionDef` with optional:
- `catch_count_min: u32` (default 1)
- `catch_count_max: u32` (default 1)
- `sea_affected: bool` (default false)
- `broadcast_windows: Vec<(u32, u32)>` (optional list of `[start_hour, end_hour)` windows for TV/radio forecast)

Add two actions:
1. `near_sea_fishing` (`앞바다 배 낚시`) at `near_sea`:
   - `outdoor: true`, `sea_affected: true`, `base_minutes: 120`, `base_success_chance: 55`
   - Modifiers: `skill:fishing` +5/pt, `trait:sea_legs` +5
   - `catch_count_min: 2`, `catch_count_max: 3`
   - Catch table: `halfbeak` 30 (−2/skill), `rockfish` 45 (+1), `black_rockfish` 22 (+2), `black_sea_bream` 8 (+1)
   - Success: fishing skill +1, stress −2; Failure: stress +3, pain +2
2. `open_sea_fishing` (`먼바다 배 낚시`) at `open_sea`:
   - `outdoor: true`, `sea_affected: true`, `base_minutes: 150`, `base_success_chance: 45`
   - Modifiers: `skill:fishing` +5/pt, `trait:sea_legs` +5
   - `catch_count_min: 3`, `catch_count_max: 5`
   - Catch table: `halfbeak` 10 (−1/skill), `rockfish` 30 (0), `black_rockfish` 38 (+2), `black_sea_bream` 22 (+2)
   - Success: fishing skill +2, stress −2, pain +2; Failure: stress +5, pain +4

Also mark existing `breakwater_fishing` with `sea_affected: true`.

When `catch_count_max > 1`, roll a uniform count in `catch_count_min..=catch_count_max` and roll the catch table that many times; overflow beyond bag capacity follows the existing Phase 2 free-grant rule (keep what fits, log how many were left behind).

## Save compatibility

Save format stays `version: 1`. Add optional `#[serde(default)]` fields to `SaveState`:
- `sea: Option<SeaWeatherState>` — if missing (old save), initialize deterministically from current date/weather without disturbing earlier fields.
- `boat: BoatState` — defaults to `Broken`.

## Architecture & UI

- Core: new module `crates/nagari-core/src/sea/` (`mod.rs`, `def.rs`, `tests.rs`) owning `SeaConfig` (`content/sea.json`), `SeaState`, `SeaWeatherState`, `ForecastSummary`, and `BoatState`.
- Session: `session/sea.rs` for `repair_boat`, sea travel checks/costs, and forecast formatting; `tick.rs` advances sea state on 4-hour slots, refreshes forecasts at midnight, and completes boat repair at 09:00.
- Shell (`src-tauri`): add IPC command `repair_boat` (with autosave).
- UI (`src/`):
  - Top bar: show sea state label alongside weather when relevant or always (`맑음 · 잔잔함` or compact sea indicator).
  - Left column: compact boat status line under `수협` (`배: 고장` / `배: 수리 중 (M/D 완료)` / `배: 출항 가능` / `배: 없음`).
  - Location panel (`src/ui/sea.ts`):
    - At `shipyard`: boat repair section with cost, duration, and `수리 맡기기` button.
    - At `fishing_dock` / `auction_house`: harbor weather & departure board.
    - At `passenger_pier`: ferry status notice.
  - Travel list (`갈 곳`): show locked reason and fuel cost for sea destinations (`앞바다 (유류비 10,000원)` or locked reason).
- CLI (`crates/nagari-cli`): add `repair` command and `sea` status display.

## Verification

- Unit tests for seasonal sea transitions, rolling 48h queue, forecast accuracy/determinism, boat repair lifecycle (including Suhyup boat sale edge case), sea travel gating & fuel costs, multi-fish catch overflow, and old save restoration.
- Balance check: confirm boat repair (3,000,000 KRW) is reachable within months 6–8 of year 1, and boat fishing meaningfully accelerates loan payoff without breaking survival pressure.
- `cargo fmt --all`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm build`, `pnpm playtest:smoke`.
- Manual acceptance in `pnpm tauri dev`.
