# Phase 3 Specification — Fish, Cook, Sell, Opening Hours

## Objective

Make shore fishing pay in fish instead of cash. The player sells that fish at the auction house, or cooks it at home. Nonghyup Mart and the auction house buy-and-sell actions close at 18:00.

Phase 1 and Phase 2 stay as they are: minute clock, weather, travel, vitals, clothing, and the current three zones. This phase does not add a shop catalog, NPCs, save/load, a grid bag, the other eight zones, or a boat.

Nine decisions were confirmed by the decision-maker (2026-12-09):

- Phase 3 is fish, selling, home cooking, and opening hours. Grid bag, NPCs, save/load, the other eight zones, and seasonal clothes are out.
- Fish is sold at the auction house (`auction_house`) only. Nonghyup Mart keeps selling a meal, not the catch.
- Both counters close at 18:00. Leaving the auction house open overnight would make fishing cash again.
- Opening hours are 08:00–18:00. 08:00 is open. 18:00 is closed.
- Closing hides buy and sell. An action that already started runs to the end. Walking into the building still works.
- A successful cast gives one fish, not cash and not a fixed two fish. Which fish is a second core roll, weighted by the fishing skill, so a high roll can be a fish that sells for more. Fishing stays a poor wage next to the existing cash jobs. Failure still gives no fish. A rod is not required.
- Cooking is at home only for now. One carried fish, no raw eating, no cook failure, no pot, no fire.
- The mart still sells only noodles. Clothes, tools, and bait need a later counter, either inside Nonghyup or as its own shop. Do not build that counter in this phase.
- Boat fishing is planned. Do not add a boat, the sea zone, or a second fishing action. The catch table is data on this one action so a later boat action can grow a second table without a new rule.

## Scope

### In Scope

1. **Fish items (`content/items.json`)**
   - Four carried items, no slot, warmth 0, no durability. Real March breakwater fish, not placeholders.

     | id | name | sell price | cook hunger |
     |---|---|---|---|
     | `halfbeak` | 학공치 | 1,500 | −12 |
     | `rockfish` | 볼락 | 3,500 | −18 |
     | `black_rockfish` | 우럭 | 8,000 | −25 |
     | `black_sea_bream` | 감성돔 | 20,000 | −25 |

   - Prices live on the sell actions, not on the item. Hunger lives on the cook actions. The table above is the one both must match.
   - Why these prices: a starter cast (fishing 2, `sea_legs`) succeeds 55% of the time (`40 + 2×5 + 5`). At fishing 2 the expected fish sells for 4,040 KRW, so one 150-minute cast expects `0.55 × 4040 = 2222` KRW before the walk. Selling adds 10 minutes plus the 16-minute round trip (`breakwater` → `fishing_dock` 6, `fishing_dock` → `auction_house` 2, and the same 8 minutes back). 176 minutes for 2,222 KRW is about 758 KRW per hour. The worst existing cash job, `unload_catch`, expects 3,750 KRW per hour at the starter muscle of 30 (`20 + 30×1 = 50%` of 15,000 over 120 minutes). Fishing is about a fifth of that. A 20,000 KRW bream is the lucky tail (6% of successes, about 3% of casts), not a wage. `mart_noodles` still buys 25 hunger for 6,000 KRW, so cooking a bream is worse than selling it, and cooking a halfbeak (12 hunger, worth about 2,880 KRW of noodles) beats selling it for 1,500.

2. **Catch table on `shore_fishing`**
   - Remove `money_krw: 9000` from the success outcome. Keep muscle +1, stress −4, and fishing skill +1. Failure stays stress +4, pain +2, hunger +3, and grants nothing.
   - One fish per success. Rewrite the success message so it no longer says two fish. The core appends the caught fish's name to the log. The old "두 마리" line was the cash shortcut; one fish keeps the bag and the cook rule simple, and stops one lucky cast from landing two bream.
   - `ActionDef` gains `catch_table` (default empty). A non-empty table is rolled only after a successful percent roll, with the existing `CoreRng::pick_weighted`. Empty tables grant nothing extra, so every current action still loads.
   - A row is `{ id, weight, skill_bonus }`. Effective weight is `max(0, weight + fishing_skill × skill_bonus)`. If every weight is 0, grant the first row. Provisional rows, written so fishing 0 sums to 100 and each point of fishing moves weight off the cheap fish:

     | id | weight | skill_bonus | fishing 0 | fishing 2 | fishing 10 |
     |---|---|---|---|---|---|
     | `halfbeak` | 62 | −4 | 62 | 54 | 22 |
     | `rockfish` | 24 | +1 | 24 | 26 | 34 |
     | `black_rockfish` | 10 | +2 | 10 | 14 | 30 |
     | `black_sea_bream` | 4 | +1 | 4 | 6 | 14 |

   - At fishing 16 or more the halfbeak weight clamps to 0. That is intended.
   - The loader rejects a catch id that is not an item, a row whose weight is below 1, and a table whose fishing-0 weights sum to 0.
   - If the bag is full, the existing leftover note applies and the skill gain still happens. No new overflow rule.

3. **Selling and cooking as actions, not a shop type**
   - No `shops.json`, no buy/sell command, no price field on items. Sell and cook are ordinary actions so the shell stays thin.
   - `ActionOutcome` gains `consume_items: [{ id, count }]` (default empty). Existing actions keep loading.
   - Consume runs only on the outcome that actually applied, after the roll, and only if `requires_item` was satisfied before the roll. Remove the lowest uids first, `count` of them. Do not consume on a failed roll.
   - `ActionDef` gains `requires_item` (default none). When set, the action is omitted from `GameView.actions` unless the player carries at least `count` of that id (worn items do not count). `perform_action` still rejects a missing item without spending the turn. Carrying one fish shows that fish's sell and cook actions; carrying two shows them once, and the second fish remains after the first is used.
   - Sell actions, all at `auction_house`, `base_success_chance` 100, `base_minutes` 10, indoor, `requires_item` count 1. Success consumes one fish and pays the table price. Money is the only success delta. One action per fish: `sell_halfbeak`, `sell_rockfish`, `sell_black_rockfish`, `sell_black_sea_bream`. Names are `학공치 내다 팔기` and the same shape for the other three.
   - Cook actions, all at `home`, same 100 / 10-minute shape is wrong for a meal: use `base_minutes` 30, indoor, 100%. One action per fish: `cook_halfbeak` and the same shape. Success consumes one fish, applies the table hunger, stress −2, temperature +1. No cook failure is reachable. Failure outcomes exist only because the schema requires them; copy the success message there and leave the deltas at 0, and do not consume on that branch.
   - Hunger on the cook screen will not match the table exactly, because 30 minutes also ticks hunger (+1 per 30 minutes). Tests assert the outcome delta, not the number on screen.

4. **Opening hours**
   - `ActionDef` gains `opens_at_hour` and `closes_at_hour` (both default absent). If one is set the other must be set, `opens_at_hour` must be strictly before `closes_at_hour`, and both are hours 0–23. No overnight window in this phase. The loader rejects a half-set pair, an inverted pair, and an hour outside 0–23.
   - Open when `opens_at_hour <= clock.hour < closes_at_hour`. 08:00 is open. 18:00 is closed. Minutes do not matter.
   - Set both fields to 8 and 18 on `mart_noodles` and on the four sell actions. Cook actions, `unload_catch`, and every other wage action have no hours.
   - A closed action stays in `GameView.actions` with `open: false` and `closed_reason` from the core, for example `08:00에 연다`. The UI prints that string and locks the button the same way it locks an unaffordable action. The UI does not build the sentence. Number keys skip locked buttons, which they already do.
   - An action with `requires_item` that the player does not carry is omitted even during hours. A closed counter with no visible sell row still shows the closed `mart_noodles` row when the player is at the mart; at the auction house with nothing to sell and the counter closed, show one core-provided line on the location actions area is not required. An empty choice list already says there is nothing to do.
   - `perform_action` checks hours before the roll and before spending money or time. A closed action returns a session error and changes nothing.
   - An action that started while open runs to its full modified minutes even if the clock crosses 18:00 during it. The next action sees the closed counter.
   - Travel into `nonghyup_mart` and `auction_house` does not check hours.

5. **What the player can already do, unchanged**
   - `sort_nets`, `unload_catch`, `assist_repairs`, `haul_warehouse_supplies`, and `help_neighbor_chores` still pay cash. The decision was about fishing, not about wages.
   - `mart_noodles` stays a meal, not an item. It only gains hours.
   - No fishing rod, no bait, no tool bonus.

### Out of Scope

- A shop catalog, a second shop, clothes, tools, bait, and any item the mart can hand over. When those are added they need their own counter, either a later Nonghyup aisle or a separate shop, with the same hour rule. Do not leave an empty `shops.json` or unused fields for them.
- Boat fishing, the sea zone, and any fishing action besides `shore_fishing`. A later boat action should be a new action with its own `catch_table`, not a flag on this one.
- NPCs, dialogue, save/load, the other eight zones, food spoilage, a grid bag, item size, and dropping fish on the ground.
- Cooking anywhere but `home`, raw fish, a cook failure that consumes the fish, pots, fuel, and recipes that take more than one item.

## Technical Constraints

- Same boundaries as Phase 1. New rules live in `nagari-core`. No new shell command. The UI only renders `GameView`.
- No new crates.
- `catch_table` uses the session `CoreRng` after the success roll, so the same seed and the same commands still replay, including which fish was caught.
- New `ActionDef` and `ActionOutcome` fields default to "absent" or "do nothing". Committed actions other than `shore_fishing` and `mart_noodles` must still load unchanged.
- Provisional prices, weights, and cook hunger are Phase 3 tuning, the same way Phase 1's 60% survival chance is tuning.
- Do not promise a wage from fishing. The numbers in section 1 are the check. If a tuning change makes the expected starter hourly rate reach `unload_catch`, it no longer matches this spec.

## Verification Criteria

1. `cargo test --workspace` covers:
   - The same seed and the same commands still produce the same state, including which fish a successful cast grants.
   - At fishing 0 and fishing 2, a scripted weighted roll hits the weights in the table above. The loader rejects a catch id that is not an item.
   - `shore_fishing` success grants one fish, adds no money, and still raises muscle, lowers stress, and grants 1 fishing skill. Failure grants no fish and no money.
   - Selling consumes the lowest uid of that fish, pays the table price, and refuses when the fish is missing without advancing the clock.
   - Cooking at `home` consumes one fish and applies the table hunger. The same action is unavailable at the auction house. A failed roll does not consume.
   - `mart_noodles` and a sell action are open at hour 8 and hour 17, closed at hour 7, hour 18, and hour 23. Starting `mart_noodles` at 17:50 still applies the meal after the clock passes 18:00. Calling it at 18:00 spends no time and no money.
   - Travel into the mart at 07:00 and at 19:00 succeeds. `unload_catch` still runs at 19:00.
   - Committed `content/` loads. An action with only one of the two hour fields does not.
2. `cargo clippy --workspace` and `cargo fmt --all` are clean.
3. `pnpm build` passes in strict TypeScript.
4. `pnpm tauri dev`, in this order. Times below assume no rain and no wind; rain makes outdoor walks 50% longer, so if the status line shows rain or wind, wait for a clear or cloudy hour before checking a clock time.
   1. Start a new game. The status line reads 07:00. Walk 주인공 집 → 마을회관 → 농협 마트 (12 + 4 minutes, arrival 07:16). `국수 한 사발` is on screen, locked, and its warning is the core's closed sentence, not a price sentence. Do not click it.
   2. Walk back to 주인공 집 (16 minutes, 07:32) and click `집에서 쉬기` once (60 minutes, 08:32). Walk to the mart again (16 minutes, 08:48). `국수 한 사발` is unlocked. Do not buy it yet.
   3. Walk to 방파제 and click `방파제 낚시`. On a success, the log names one fish, 소지금 does not change, and that fish appears under 들고 있는 것. On a failure, no fish appears and 소지금 still does not change. Repeat until one cast succeeds. Four failures from a 09:00 start can push the successful cast past 18:00; that is not a bug. Hold the fish.
   4. Walk to 수협 위판장 before 18:00. Only the sell action for the fish you are holding is listed. Click it. 소지금 rises by that fish's price (1,500 / 3,500 / 8,000 / 20,000) and the fish leaves the bag. The sell action disappears.
   5. Catch another fish the same way, walk home, and click the cook action named for that fish. The fish leaves the bag. The hunger line reads lower than it did before the click. The cook action is gone. There is no cook action at the auction house and no sell action at home.
   6. From home at a morning hour, click `집에서 쉬기` until the clock reads 18:00 or later (eleven rests from 07:00 land on 18:00; hunger will not cross 80 on that path, so each rest stays 60 minutes). Walk to the mart. `국수 한 사발` is locked again. Walk to the auction house with a fish in the bag. Its sell action is listed and locked. `어획물 하역 돕기` is still clickable. Walk home. The cook action is still clickable.
5. Do not push until this manual check has passed.
