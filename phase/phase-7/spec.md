# Phase 7 — Fatigue, rhythm, sleep and overnight theft

Draft for approval. Only the direction in design.md is settled. All tuning below is proposed. The goal is a daily choice between staying out, sleeping poorly nearby and returning home. Keep the tone quiet.

## Daylight

Add bundled content/solar_terms.json with a terms array. Each row has name (unique nonblank Korean term), month, day, sunrise_minute and sunset_minute (integers in local time). Require 24 strictly increasing distinct annual dates valid in a common year and 0 <= sunrise < sunset < 1440. Reject malformed content at load. Use these fictional fixed dates and clock targets in calendar order, converting times to minutes in JSON.

| Month | First term day, rise, set | Second term day, rise, set |
|---|---|---|
| Jan | 06 07:35 17:15 | 20 07:30 17:30 |
| Feb | 04 07:20 17:45 | 19 07:00 18:00 |
| Mar | 06 06:40 18:15 | 21 06:20 18:30 |
| Apr | 05 06:00 18:45 | 20 05:40 18:55 |
| May | 06 05:20 19:10 | 21 05:05 19:20 |
| Jun | 06 05:00 19:30 | 21 05:00 19:40 |
| Jul | 07 05:05 19:40 | 23 05:15 19:30 |
| Aug | 08 05:30 19:15 | 23 05:45 18:55 |
| Sep | 08 05:55 18:35 | 23 06:10 18:10 |
| Oct | 08 06:20 17:50 | 23 06:35 17:30 |
| Nov | 07 06:50 17:15 | 22 07:05 17:05 |
| Dec | 07 07:20 17:00 | 22 07:30 17:05 |

Interpolate each clock independently between neighboring anchors A and B using actual calendar days d since A over span D, including leap day and adjacent years. Floor ((D-d)*A + d*B)/D. Day is [sunrise, sunset). Night runs from sunset to the next sunrise. For each interval [t,t+1), use conditions at t, then advance clock, tick weather and existing vitals, apply physiology and absence for that interval, then settle theft if the new clock reaches sunrise. Midnight never resets absence. Views, saves, loads and zero-minute commands never tick or roll.

## Physiology

Add Vitals.fatigue (0–100, starts 0), VitalKind and the sixth body row. Use Korean copy by band. 0–39 rested (fine), 40–69 tired (caution), 70–89 exhausted and 90–100 barely awake (danger). Show fatigue changes through existing feedback. No forced collapse, damage or extra duration penalty.

Keep rhythm as a hidden alignment score in hundredths, initially 7500, clamped to 0–10000. Each minute awake at night costs 3, asleep by day costs 4, asleep at night restores 2, awake by day leaves it unchanged. Use pre-minute rhythm for awake gain. Use the command-start band for action checks and for the entire sleep attempt's latency and recovery rate.

| Rhythm | Awake fatigue units/min | Check points | Extra latency (min) | Sleep recovery units/min |
|---|---:|---:|---:|---:|
| 0–3999 | 10 | -5 | 30 | 12 |
| 4000–7999 | 8 | 0 | 10 | 15 |
| 8000–10000 | 7 | +3 | 0 | 18 |

Use 100 units per fatigue point. Clamp total units to 0–10000 each minute, storing the quotient in fatigue and the remainder separately. Thus 960 neutral awake minutes add 76.80 points. Starting at fatigue 80 and rhythm 7500, eight hours entirely at night at home end at 11.45 fatigue points (80 + 15×0.08 − 465×0.15).

For actions with base chance strictly between 0 and 100, add rhythm points and fatigue penalty (0 below 70, -10 at 70–89, -20 at 90+) to existing modifiers before final clamp. Share this calculation between preview and roll. Preserve existing rules for base 0/100, travel, catch selection, emergencies and theft. Never serialize rhythm in GameView, summaries or IPC, or label its modifiers. Give indirect Korean flavor on affected checks or sleep, e.g. unusual clarity or difficulty settling. No extra RNG for text.

## Sleep

Add optional boolean sleep_spot (default false) to locations.json, true only at home initially. Identify home by the unique storage location, independently of sleep_spot. With no storage skip theft. Reject ambiguous multiple storage locations. Existing rest_at_home remains an awake action.

Expose perform_sleep(minutes) for 1 to 12 hours in 60-minute steps (60..=720) only at a sleep_spot while normal actions are allowed. Reject non-sleep locations, other values or invalid status before mutation, RNG or autosave. Each accepted attempt costs one turn and exactly the chosen time budget including latency, unaffected by action duration modifiers. Compute latency once as 5 + band extra + 20 if daytime + 20 if fatigue below 40 (sum all applicable terms). Spend min(latency, budget) awake, then sleep for the remainder. Keep ticking rhythm, weather, hunger, temperature, clothing and other existing effects throughout. No direct health or hunger benefit. If health reaches zero, stop after that minute, resolve the existing emergency once and report actual elapsed time. Preserve other commands' emergency timing.

Report actual awake delay and time slept in Korean, including failure to fall asleep. Keep earlier weather and theft events in latest_events. Example at neutral rhythm and fatigue 50 at night, a 60-minute attempt yields 45 minutes asleep at home.

## Overnight theft

Count away minutes only at night. All travel minutes count as away, including indoor routes and both endpoints' journeys. Otherwise count by current location regardless of sleep. At sunrise use the entire preceding night's length N in minutes and accumulated absence A, even if already home. No retroactive absence for old saves. Reset A on every settlement, including skips.

Eligible losses are one stored instance if at least two are stored, or floor(stored_cash_krw / 5) if at least 5 won are stored. Protect the last item and never touch carried goods, equipment or wallet. If A is zero or neither category qualifies, skip RNG. Otherwise draw roll_below(10*N) once and succeed iff the result is below A. This gives 10% for a full night and 5% for half. On success choose one category, using roll_below(2) only if both qualify (0 cash). For items draw a uniform index in ascending uid order and remove that exact instance. Log only actual loss with item name or amount immediately, even away. No confrontation, suspect, investigation or recovery.

Move all four validated storage transfers before their minute tick so a sunrise cannot invalidate a pending index or withdrawal. Use post-transfer balances for theft. Preserve existing action cost, ingredient and outcome order. Never roll on view construction or repeat settlement on loading at sunrise.

## Persistence and interface

Keep version 1. Default missing player.vitals.fatigue and SaveState.fatigue_remainder, night_away_minutes to zero, rhythm_hundredths to 7500. Validate ranges including remainder 0–99 (zero at fatigue 100), absence 0 by day and at most elapsed night minutes by night. Restore exactly without RNG draws. Sleep is atomic, with no pending command in saves.

Return daylightLabel, sunriseText and sunsetText for today plus sleepOptions (1..=12 hour options with minutes and label, empty outside a sleep_spot or when unavailable) in GameView. Use Korean text from Rust. Place daylight by the clock and show a single sleep action inside the action list when at a sleep_spot; selecting it opens a modal to pick the exact hours to sleep, preserving shortcuts and light/dark readability. No projected sleep duration or hidden state in tooltips. Use the existing shell mutation and autosave result shape. No new dependencies, network, assets, banking, sea weather, NPCs, new locations or generic event engine.
