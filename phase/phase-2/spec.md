# Phase 2 Specification — Inventory & Clothing

## Objective

Add carried items and the nine worn slots to the existing vertical slice, and make clothing change how cold or hot the player becomes. A player can see what they are wearing, change clothes, wear out their underwear, get a plain replacement at the village hall, and have their comfort temperature drift because of the weather and the clothes they have on.

Phase 1 stays as it is: minute clock, weather, travel, actions, vitals, and the current three zones. This phase does not add shops, NPCs, save/load, or the other eight zones.

Three decisions in this spec were confirmed by the decision-maker (2026-12-09):

- Phase 2 scope is inventory and clothing (7 clothing slots + 2 equipment slots).
- A new game gets a fresh seed from the shell. The core stays deterministic for that seed.
- The portrait is drawn by the decision-maker with a local image model. This phase does not add the image.

## Scope

### In Scope

1. **Fresh seed at the shell (`src-tauri`)**
   - `new_game(seed: Option<u64>)` already exists. When `seed` is `Some`, use that value.
   - When `seed` is `None`, the shell builds a seed from the local clock (`SystemTime` unix millis cast to `u64`) and passes it into `GameSession::new`. The core does not read the clock.
   - App startup uses the same helper, so the first session is not stuck on `DEFAULT_SEED`.
   - `DEFAULT_SEED` stays in the core for tests and for an explicitly passed seed.
   - `GameView` includes `seed`. The UI does not print it on the status line.

2. **Item data (`content/items.json`)**
   - New file, loaded with the existing three JSON files. `src-tauri/tauri.conf.json` already bundles `content/*.json`.
   - `items[]`: `id`, `name`, `description`, `slot` (`hat` | `coat` | `top` | `bottom` | `underwear` | `socks` | `shoes` | `tool` | `bag`), `warmth` (i32, clothing only; tools and bags use 0), `capacity` (u32, bags only; extra carried items), `max_durability` (u32, underwear only).
   - `carry_limit` (u32): how many unequipped instances the player can hold with no bag.
   - `starter[]`: `{ id, equipped }` applied when a session starts. Equipped starter rows must cover every clothing slot the design requires at dawn, including underwear.
   - The loader rejects duplicate ids, unknown slots, a bag without `capacity >= 1`, underwear without `max_durability >= 1`, a starter id that does not exist, two starter rows equipped in the same slot, and a starter `equipped: true` on an item with no slot.

3. **Inventory and equipment (`nagari-core`)**
   - Owned items are instances, not stacks: `{ uid, item_id, durability }`. `uid` comes from a session counter starting at 1. No RNG.
   - Equipped items sit in the nine slots and do not count toward `carry_limit`. Unequipped items do.
   - An equipped bag adds its `capacity` to `carry_limit`.
   - Tools occupy the `tool` slot and have no stat effect in this phase.
   - `equip(uid)` moves that instance into its slot. The previous item in that slot returns to the bag. Cost: 1 minute, no roll, then the usual passive drift and weather tick. Rejected when hospitalized or deceased, when the uid is missing, or when the item has no slot.
   - `unequip(slot)` moves that slot's item into the bag. Cost: 1 minute, same time rules. Rejected when the bag is full, the slot is empty, or the slot is `underwear`.
   - Underwear cannot be taken off. The slot becomes empty only when the worn pair's durability hits 0 and the instance is removed. Putting on another pair is `equip`, which swaps.
   - Worn underwear loses 1 durability per 180 minutes of elapsed time. At 0 it is removed and the log says it wore out. Laundry is the repair path: `ActionOutcome.restore_worn_underwear` (default false) sets the worn pair back to `max_durability`. `do_laundry` success sets this flag. If nothing is worn, the flag does nothing.
   - Entering `village_hall` while the player owns no underwear instance (worn or carried) grants one `cotton_underwear` at full durability, unequipped, and logs that the hall sent a basic supply. No cost, no turn of its own (it happens as part of the travel that arrived). If the bag is full, the supply is equipped into the empty underwear slot instead.

4. **Comfort temperature**
   - Phase 1 drifts `vitals.temperature` toward 50. Phase 2 drifts it toward a comfort target, still 1 point per 60 minutes, still clamped to 0..=100. 50 stays "comfortable".
   - Provisional formula (tune later, do not invent a second system):
     - Sheltered location: `target = 50`.
     - Exposed location: `target = clamp(50 + (ambient_c - 24) * 2 + warmth_sum, 0, 100)`. (Neutral was 16 in the first draft; changed to 24 after the manual check because March daytime ambient is ~13–15°C and 16 made the breakwater warmer than home.)
     - `warmth_sum` is the sum of `warmth` on equipped clothing. Bag and tool add 0.
     - Exposed and raining, with no coat equipped: subtract 8 before the clamp.
   - Locations gain required `sheltered: bool`. Shelter is the place itself, not the action's `outdoor` flag. Set `sheltered: true` on `home`, `neighbor_house`, `shared_warehouse`, `village_hall`, `health_center`, `nonghyup_mart`, `post_office`, `police_box`, `auction_house`, `shipyard`. Set `false` on `alley_laundry`, `passenger_pier`, `fishing_dock`, `breakwater`.
   - While walking an `outdoor: true` route, the target is computed as exposed even if the origin is sheltered (decided after the manual check). After arrival the destination's shelter applies.
   - Direct `temperature` deltas on action outcomes stay as they are and apply before the drift.

5. **Action grants**
   - `ActionOutcome` gains `grant_items: [{ id, count }]` (default empty) and `restore_worn_underwear` (default false). Existing actions keep loading.
   - Each granted count creates that many instances. If they do not fit in the bag, the outcome still applies vitals and money, the items that fit are kept, and the log says the rest were left behind. Grant ids must exist at load time.
   - No new shop action. Do not convert `mart_noodles` into an item.

6. **Starter clothes**
   - Real clothes for a March morning, not placeholders. Provisional warmth, summing to 14. A clear March noon (~15°C) on the breakwater with the coat on sits a little cold (`50 + (15 - 24) * 2 + 14 = 46`):

     | id | slot | name | warmth | notes |
     |---|---|---|---|---|
     | `cotton_underwear` | underwear | 면 속옷 | 1 | `max_durability` 100, worn |
     | `knit_shirt` | top | 긴소매 셔츠 | 4 | worn |
     | `work_trousers` | bottom | 작업 바지 | 3 | worn |
     | `cotton_socks` | socks | 면 양말 | 1 | worn |
     | `rubber_shoes` | shoes | 고무신 | 1 | worn |
     | `spring_coat` | coat | 봄 외투 | 4 | worn |
     | `wool_cap` | hat | 털모자 | 2 | carried, not worn |
     | `cloth_bag` | bag | 천 가방 | 0 | worn, `capacity` 4 |

   - No hand tool at the start. `carry_limit` is 6 before the bag.
   - `do_laundry` success also sets `restore_worn_underwear: true`.

7. **IPC and UI**
   - Shell commands, no rules in the shell: `equip_item(uid: u64)`, `unequip_item(slot: String)`. Both return `GameView` or the existing session error string.
   - `GameView` adds `seed`, `carryCount`, `carryLimit`, `equipped: SlotView[]` (fixed order: hat, coat, top, bottom, underwear, socks, shoes, tool, bag), and `carried: ItemView[]`. Slot and item views carry display names, warmth, durability when the item has it, `uid`, and `canUnequip` / `canEquip` from the core. The UI does not decide those flags.
   - Left column, under the body readout: one line per slot, names only. Empty slot text comes from the core.
   - Story column, under actions: carried items as equip buttons, and unequip buttons for slots with `canUnequip`. These are not part of the 1–9 choice keys.
   - Portrait frame stays the empty grid. Do not add an image file in this phase.

### Out of Scope

- Shops, prices, operating hours, NPC schedules, dialogue, save/load, food spoilage, and the remaining eight zones.
- Tool bonuses, bag contents as a separate container, item stacking, trading, and dropping items on the ground.
- Condition-specific portraits (cold, tired, and so on) and any generated image. The decision-maker will try a local image model separately. Target if they commit one later: a single 32×32 PNG in the existing portrait frame. If that model's license forbids redistributing outputs, the file does not get committed. No `CREDITS.md` line for a self-made image; an external asset still follows `AGENTS.md`.

## Technical Constraints

- Same boundaries as Phase 1. New rules live in `nagari-core`. `src-tauri` only passes the seed and the two new commands. The UI only renders `GameView`.
- No new crates. `serde` on the new item structs is enough.
- Seeds and instance ids are deterministic. The shell is the only place that reads the clock, and only to choose a seed when the caller did not pass one.
- Existing `actions.json` must still load. New outcome fields default to "do nothing".
- Provisional numbers in this spec are Phase 2 tuning, the same way Phase 1's 60% survival chance is tuning.

## Verification Criteria

1. `cargo test --workspace` covers:
   - The same explicit seed and the same commands still produce the same state, including instance uids.
   - Equip swaps a slot, costs 1 minute, and refuses underwear unequip.
   - Carry limit counts only unequipped items and grows by the worn bag's `capacity`.
   - Exposed comfort target matches the formula, including the rain-without-coat penalty. A sheltered location keeps the target at 50.
   - Underwear durability reaches 0, the instance is removed, and arriving at `village_hall` with none left grants `cotton_underwear`.
   - `do_laundry` success restores worn underwear to `max_durability`.
   - The loader rejects a missing starter id and a bad slot. Committed `content/` loads.
2. `cargo clippy --workspace` and `cargo fmt --all` are clean.
3. `pnpm build` passes in strict TypeScript.
4. `pnpm tauri dev`: change into the cap, walk to the breakwater, and see the comfort text move colder than the same wait spent at home. A second new game does not repeat the first game's weather by default.
