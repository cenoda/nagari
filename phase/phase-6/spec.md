# Phase 6 Specification — Cooking, Groceries, Home Storage

## Objective

Make eating a daily choice. The player buys ingredients at Nonghyup Mart, keeps things in a storage box at home, and cooks recipes of two or three ingredients with a new cooking skill that can fail. The player can also leave cash at home. Phase 7 (night theft) will steal from that storage and that cash; this phase only builds them.

Phases 1–5 stay as they are except where this spec replaces the four Phase 3 single-fish cook actions.

Decisions confirmed by the decision-maker:

- (2026-12-13, `design.md`) Phase 6 scope: cooking skill, recipes of 2–3 ingredients, mart ingredients, home storage, cash kept at home. Out: spoilage, cookware, fuel, learning recipes.
- (2026-12-13) Fish recipes come in per-fish variants: every fish gets its own version of each fish recipe (e.g. 우럭 매운탕, 감성돔 지리). Recipes are data, so more dishes and variants can be added later by editing JSON only. Ship a small set now; do not build anything that only a future dish would use.
- (2026-12-13) Cooking can fail. A failed cook still uses the ingredients and gives about half the effect.
- (2026-12-13) Cooking at home counts ingredients in the bag **and** in the home storage.
- (2026-12-13) Home storage accepts any item. Its display name is `집 보관함`.

Planning defaults (provisional tuning, change freely during balancing):

- Storage capacity 20. Store, take, stash cash, and withdraw cash each take 1 minute and one turn.
- Starting cooking skill 1. Each skill point adds 4% to recipe success.
- Basic seasoning (salt, gochujang, doenjang, oil) is assumed to be in the kitchen and is not an item.

## Scope

### In Scope

1. **Ingredient items (`content/items.json`)**
   - Seven carried items, no slot, warmth 0, no durability. One item is one meal's portion as sold at an island mart in 2007.

     | id | name | mart price (KRW) |
     |---|---|---|
     | `instant_rice` | 즉석밥 | 1,200 |
     | `ramyeon` | 라면 | 700 |
     | `eggs` | 계란 (two eggs per item) | 500 |
     | `tofu` | 두부 | 1,200 |
     | `radish` | 무 | 1,000 |
     | `bean_sprouts` | 콩나물 | 800 |
     | `kimchi` | 포장 김치 | 2,000 |

   - Write a short Korean description for each in the tone of the existing items.

2. **Buying at the mart (`content/actions.json`)**
   - One action per ingredient: `buy_<id>`, named `<name> 사기`, at `nonghyup_mart`, indoor, `cost_krw` = price, `base_minutes` 5, `base_success_chance` 100, `opens_at_hour` 8, `closes_at_hour` 18. Success grants one of that item. Failure is unreachable; copy the success message and grant nothing.
   - `mart_noodles` stays as it is.
   - New core rule: a paid action (`cost_krw > 0`) whose success `grant_items` would not all fit in the bag is rejected before the roll, spending no time and no money. The view locks it with a core sentence (`가방에 자리가 없다`). Unpaid actions keep the Phase 2 leftover rule, so `shore_fishing` with a full bag still leaves the fish behind.

3. **Recipes as actions with ingredients**
   - `ActionDef` gains `ingredients: [{ id, count, key }]` (default empty; `key` defaults to false). Existing actions keep loading.
   - Where ingredients are counted: carried items, plus the storage items when the player stands at the storage location. Worn items never count.
   - Listing: if any `key: true` ingredient is short, the action is omitted from `GameView.actions`. If only non-key ingredients are short, the action is listed and locked with a core `blocked_reason`, for example `재료가 모자란다: 두부 1개, 무 1개`. An action with no key ingredient is always listed at its location.
   - `ActionView` gains `ingredients_text: Option<String>` written by the core, for example `재료: 우럭 1, 무 1, 두부 1`. `None` for actions without ingredients.
   - `perform_action` checks ingredients after hours and `requires_item` and before money. Missing ingredients return a session error and change nothing.
   - Ingredients are consumed on **both** success and failure, after the roll. Consumption takes the lowest uids first across bag and storage together. Do not also list ingredients in `consume_items`.
   - The loader rejects: an ingredient id that is not an item, `count` below 1, the same id twice in one action, and an action that has both `ingredients` and `requires_item`.
   - New skill id `cooking`, label `요리` (add it to `skill_label`). `Player::starter` sets it to 1. A save without it reads as 0; that is fine.

4. **The recipe set**
   - Remove `cook_halfbeak`, `cook_rockfish`, `cook_black_rockfish`, and `cook_black_sea_bream`. Their role moves to the fish recipes below. Update or replace the Phase 3 tests that used them.
   - Every recipe: `location_id` `home`, indoor, no hours, `chance_modifiers` `[{ "source": "skill:cooking", "per_point": 4 }]`.
   - Success: listed hunger and stress, listed temperature, and `skill_gain` cooking +1 where marked. Failure: the listed failure hunger (half of success, rounded toward zero), stress +2, no temperature, no skill gain, and a message that the dish came out badly (burnt, too salty, undercooked; vary it per dish).
   - Non-fish recipes (no key ingredient, always listed at home):

     | id | name | ingredients | min | base % | hunger S / F | stress S | temp S | skill +1 |
     |---|---|---|---|---|---|---|---|---|
     | `cook_ramyeon` | 라면 끓이기 | ramyeon, eggs | 15 | 95 | −20 / −10 | −2 | +1 | no |
     | `cook_egg_rice` | 계란밥 | instant_rice, eggs | 15 | 90 | −18 / −9 | −2 | 0 | no |
     | `cook_bean_sprout_gukbap` | 콩나물국밥 | bean_sprouts, instant_rice | 30 | 75 | −26 / −13 | −3 | +2 | yes |
     | `cook_kimchi_stew` | 김치찌개 | kimchi, tofu, instant_rice | 40 | 65 | −34 / −17 | −5 | +2 | yes |

   - Fish recipes. The fish is the only `key: true` ingredient, so a variant appears only when that fish is in the bag or the storage.
     - Grill set `cook_<fish>_grill`: fish + `instant_rice`, 30 min, base 70, temp +1, skill +1.
     - Stew `cook_<fish>_stew`: fish + `radish` + `tofu`, 45 min, base 55, temp +2, skill +1.

     | fish | grill name | grill hunger S / F | grill stress S | stew name | stew hunger S / F | stew stress S |
     |---|---|---|---|---|---|---|
     | `halfbeak` | 학공치구이 밥상 | −22 / −11 | −3 | 학공치 맑은탕 | −30 / −15 | −4 |
     | `rockfish` | 볼락구이 밥상 | −28 / −14 | −3 | 볼락 매운탕 | −36 / −18 | −4 |
     | `black_rockfish` | 우럭구이 밥상 | −35 / −17 | −4 | 우럭 매운탕 | −42 / −21 | −5 |
     | `black_sea_bream` | 감성돔구이 밥상 | −35 / −17 | −8 | 감성돔 지리 | −42 / −21 | −10 |

   - Why these numbers: `mart_noodles` buys 25 hunger for 6,000 KRW with no risk. 김치찌개 costs 4,400 KRW of ingredients for 34 hunger, but needs a mart trip in opening hours, bag space, 40 minutes, and a 69% roll at the start (65 + 1×4). Cooking is the cheap way to eat; the price is time, planning, and failure. A 20,000 KRW bream is still worth more sold than eaten; cooking it buys a large stress drop, not hunger.
   - Adding a dish later means adding an action entry (and items if needed). No code change.

5. **Home storage and cash at home**
   - `content/locations.json`: a location may have `storage: { "name": "집 보관함", "capacity": 20 }`. Set it on `home` only. The loader rejects more than one location with storage, capacity below 1, and an empty name.
   - Session state: `storage_items` (item instances that keep their uids) and `stored_cash_krw` (≥ 0). Cash at home belongs to the storage location.
   - New core commands, each 1 minute and one turn, each rejected without spending time when the player is hospitalized or dead, not at the storage location, or the request is invalid:
     - `store_item(uid)`: move a carried item (not a worn one) into storage. Rejected when storage is full.
     - `take_item(uid)`: move a stored item into the bag. Rejected when the bag is full.
     - `stash_cash(amount)`: move cash from 소지금 to storage. `amount` ≥ 1 and ≤ 소지금.
     - `withdraw_cash(amount)`: the reverse. `amount` ≥ 1 and ≤ stored cash.
   - Each writes one log line (e.g. `털모자를 집 보관함에 넣었다.`, `집 보관함에 10,000원을 넣었다.`). Money changes show in `latest_changes` the same way as other money changes.
   - `GameView` gains `storage: Option<StorageView>`, present only at the storage location: `name`, `capacity`, `count`, `cashKrw`, `items` (uid, itemId, name, durability, maxDurability, `canTake`). `canTake` is false when the bag is full or the player cannot act.
   - Carried `ItemView` gains `can_store`: true only at the storage location, with room, when the player can act.
   - Away from home the storage and its cash are not shown. Nothing happens to them in this phase.

6. **Save (`save.rs`)**
   - Add `storage_items` and `stored_cash_krw` to `SaveState` with `#[serde(default)]`. Keep `version` 1: a Phase 5 save loads with empty storage and 0 stored cash. This is a defaulted field, not a migration.
   - Restore rejects: a stored item id not in content, a uid that appears twice across worn, carried, and stored items, a stored uid not below the inventory's next uid, and negative stored cash. Storage above the content capacity is not rejected; it just cannot take more.
   - Round trip and RNG continuity tests from Phase 5 must still pass with storage in use.

7. **Shell (`src-tauri`)**
   - Four new IPC commands that call the core: `store_item(uid)`, `take_item(uid)`, `stash_cash(amount)`, `withdraw_cash(amount)`. They return `{ view, autosave_error }` and autosave on success, like the other mutating commands. No rules in the shell.

8. **Frontend (`src/`)**
   - Actions: lock a button when `blockedReason` is set and print that sentence, the same way a closed or unaffordable action is locked. Show `ingredientsText` in the action's meta line. Precedence when several apply: closed reason, then blocked reason, then price.
   - At home (`storage` present), under 들고 있는 것:
     - Each carried item with `canStore` gets a `보관함에 넣기` button.
     - A `집 보관함 (count/capacity)` section lists stored items with `꺼내기` (locked when `canTake` is false), and says it is empty when it is.
     - A cash row: `보관함에 둔 돈 N원`, a whole-number input, `넣기`, `꺼내기`. The UI only parses the input; empty or non-numeric input disables both buttons. The core decides everything else and its error string is shown as other errors are.
   - Identical items (same id and same durability) are shown as one row, e.g. `콩나물 ×4`, in both the bag and the storage list (added after the decision-maker's manual check, 2026-12-14). The core groups them: `ItemView` and `StoredItemView` gain `count`, and `uid` is the lowest uid of the group, which is the one equip, store, and take act on. Each item still takes its own bag or storage slot.
   - These buttons do not use number keys. Add types to `src/types.ts`.

### Out of Scope

Food spoilage, cookware, fuel, learning or unlocking recipes, eating raw food, cooking anywhere but home, selling ingredients back, buying straight into storage, storage anywhere but home, dropping items, the night thief, banks and accounts, fatigue and sleep, and new NPCs. Do not add placeholders for any of them.

## Technical Constraints

- Same boundaries as earlier phases. All rules in `nagari-core`; the shell forwards; the UI renders `GameView`.
- No new crates or npm packages.
- The only new randomness is the existing success roll. The same seed and commands still replay exactly, including cook failures.
- All new content fields default to "absent" or "nothing", so actions and locations without them load unchanged.

## Verification Criteria

1. `cargo test --workspace` covers:
   - Loader: committed content loads; an unknown ingredient id, `count` 0, a duplicate ingredient, `ingredients` together with `requires_item`, two storage locations, and capacity 0 are rejected.
   - Buying at 08:00 grants the item and takes the price; at 07:00 and 18:00 it is closed and changes nothing; with a full bag it is rejected with no time or money spent, and the view shows the blocked sentence.
   - A recipe with every ingredient in the bag succeeds: ingredients leave, hunger delta matches the table, cooking skill +1 where marked. A forced failure still consumes the ingredients and applies the failure deltas.
   - Ingredients split between bag and storage are found and consumed lowest uid first. Storage items do not count away from home.
   - A fish variant is omitted without its fish and listed with it (fish in bag or in storage). A non-fish recipe missing an ingredient is listed with `blocked_reason` and rejected without spending time.
   - `store_item`, `take_item`, `stash_cash`, `withdraw_cash`: success paths take 1 minute; full storage, full bag, a worn uid, amount 0, amount over the balance, and being away from home are rejected without time passing; hospitalized and dead are rejected.
   - Save: storage items and stored cash round-trip; a Phase 5-shaped save without the new fields loads with empty storage; duplicate uid across bag and storage is rejected.
   - Same seed, same commands, same results, with cooking and storage in the command list.
2. `cargo fmt --all`, `cargo clippy --workspace` (no warnings), `pnpm build` pass.
3. Manual check by the decision-maker in `pnpm tauri dev`. Start with `새 게임` from the save screen. Times assume no rain or wind.
   1. At 07:00 at home: 라면 끓이기, 계란밥, 콩나물국밥, 김치찌개 are listed and locked with a missing-ingredient sentence and show their ingredients. No fish dish is listed. `집 보관함 (0/20)` and `보관함에 둔 돈 0원` are shown.
   2. Put 10,000 into storage: 소지금 30,000 → 20,000, stored 10,000, one minute passes. Take 5,000 back. Put the 털모자 into storage and take it back.
   3. Rest once (past 08:00), walk to 농협 마트. Buy 라면, 계란 ×2, 즉석밥, 무, 두부, then 콩나물 or 김치 until the bag is full. The next buy is locked with `가방에 자리가 없다`, and 소지금 did not drop for it.
   4. Walk home. Put both 계란 into storage. 라면 끓이기 is unlocked and cooks with a 계란 from storage (storage count drops by one). Cook 계란밥 with the other. Each cook shows its success chance; if one fails, the ingredients are still gone and the log says the dish came out badly.
   5. Keep the 무 and 두부. Catch a fish at 방파제 and come home. That fish's 구이 밥상 and 탕 are listed (구이 밥상 is locked if no 즉석밥 is left); no other fish's dishes are. Put the fish in storage: both stay listed. Cook the 탕; the fish, 무, and 두부 are used and 요리 skill rises on success.
   6. Close and relaunch: storage items and stored cash are as you left them.
4. Do not push until this manual check has passed.
