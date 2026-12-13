# Phase 4 Specification — Full Map and Pixel Art Pipeline

## Objective

Keep the current minimap and travel rules. The `전체 지도` button under the minimap opens the Full Map, which shows all 11 planned zones, including the eight that are not playable yet. Establish a local workflow for turning generated art into clean pixel assets. Defer cooking expansion.

## Delivery Order

1. Verify the local production workflows with samples.
2. Approve the minimum asset list and native dimensions for the current Full Map.
3. Generate and integrate the approved assets, then run the Full Map verification.

## Approved Asset Scope

Decided by the decision-maker for this delivery.

- This delivery ships exactly **one image: the Full Map background**, `public/art/scenes/island_full.png`. No other image asset is in scope; the player portrait, zone icons, item and weather icons, equipment-slot icons, and location thumbnails are out.
- The background carries no zone names, current-location marker, locked-zone state, or travel paths. Labels, state, marker, and the close control are UI (SVG/CSS/text).
- The background reserves sea margin so the `바다` label has a place to sit.
- Rough relative zone placement comes first. Exact anchor coordinates, source resolution, and display scale are confirmed only after the large-art sample and a minimum-window (`960×600`) check. Anchor storage location is chosen in the implementation spec.
- Try low-saturation color first. It must not compete with the caution/danger and positive/negative UI colors, and labels must stay legible on both light and dark themes.

## Scope

### In Scope

1. **Full Map**
   - Show the three playable zones and the eight planned zones from `design.md`. Distinguish the two groups and mark the player's current zone.
   - Open the Full Map with the `전체 지도` button directly under the minimap (minimap nodes stay travel controls, so the map does not open from a minimap click) and provide an explicit close control. Escape and clicking outside the map also close it, and number-key choices are ignored while it is open. Opening and closing are UI-only and spend no game time or turn. The Full Map does not initiate travel. Existing minimap destinations and travel controls keep their behavior.
   - Planned zones are map labels or artwork, not new destinations. Do not add playable locations or connections for them. Obtain the current zone from core-provided state, not from frontend travel rules.
   - Implementation decision: each zone in `content/zones.json` carries its Full Map label anchor as `map: { x, y }` on a 0–100 grid (core rejects values outside it). `GameView.zones` lists every zone with its name, description, anchor, `playable` (the zone has at least one location), and `current`. The frontend only draws that list. Selecting a zone label shows its description in the map footer; it spends no time and does not travel. The anchors are provisional until checked against the approved background.
   - Keep labels and the open/close interaction verifiable without waiting for final artwork. Do not commit placeholder art.

2. **Pixel art pipeline**
   - Use AnticPan's `mini-pixel-art` `M-P1` for small, transparent 16×16 item and map icons. Keep the downloaded weights and standalone runner outside the game repository. This is not an SD checkpoint and does not load in standard ComfyUI. The browser demo validated the model choice and the standalone ONNX runner verified native export locally. See `pipeline.md`. This delivery ships no small icon, so `M-P1` remains a verified workflow rather than a shipped output.
   - Reference sample: browser WebGPU, `M-P1`, `diagonal fishing rod with a small silver reel`, 8 images, 16 steps, guidance 1.5, reported batch seed 4180225. The sample establishes the small-icon workflow, not a playable fishing rod. Native 16×16 output does not need grid conversion; still inspect edges, palette, and transparency.
   - For larger assets, keep the separate Stability Matrix workflow, starting with SD-family models. Exact model and dimensions depend on sample review.
   - Record the model/version and generation settings, then document the conversion from generated image to a clean native pixel grid. Review alignment, silhouette, palette, and edges at native size and at an integer zoom. Where a generated image has inconsistent pseudo-pixels, clean it up rather than treating nearest-neighbor resizing alone as a conversion. Check transparency for assets that need it.
   - Separately verify in-game display: preserve hard pixel edges without smoothing or fractional scaling on the tested display. Keep map labels legible independently of the artwork.
   - Record the review outcome and choose final asset dimensions only after inspecting real samples. Do not mark the art verification complete before an approved asset has been displayed in-game.

### Out of Scope

- Changing the minimap's travel behavior, tile movement, unlocking new zones, and adding boat travel.
- Cooking skills or recipes, save/load, NPCs, equipment shops, and a complete island asset inventory.

## Technical Constraints

- Core owns game state and travel; the frontend owns rendering and the Full Map open/closed state. Do not duplicate game rules in TypeScript.
- Generation is an offline production step, not a runtime dependency. Verify redistribution terms before committing art; credit external assets per `AGENTS.md`. If terms are unclear, do not add the asset.
- No new dependencies without agreement.

## Verification Criteria

1. Run `pnpm build`. If core or shell code changes, also run `cargo fmt --all`, `cargo clippy --workspace`, and `cargo test --workspace`.
2. In `pnpm tauri dev`, use this click order. The travel clock example assumes clear or cloudy weather and no vital penalties; if starting in rain or wind, start a separate new game for the base-time check before proceeding.
   1. Click `새 게임`. Confirm `07:00` at `주인공 집`. Open the Full Map with the `전체 지도` button without clicking a destination. Confirm all 11 zones are shown: three playable and eight planned. `마을` is marked current. Confirm the time remains `07:00`, and selecting or inspecting a planned zone does not travel.
   2. Click the Full Map close control. Confirm `07:00`, then click `마을회관` in the existing travel choices. The outdoor link in `content/locations.json` is 12 base minutes, so arrival is `07:12`. Reopen the map: `마을 중앙` is current and the clock still reads `07:12`.
   3. Close the map and click `농협 마트`. The link is 4 base minutes, so arrival is `07:16` and the current zone remains `마을 중앙`. `국수 한 사발` is still closed: `content/actions.json` opens it at `08:00`. Reopen and close the Full Map without changing the time.
   4. Once real art is approved, inspect the source sample, converted asset, and rendered result. Check the native grid and integer-scaled display for blended edges, misaligned pixels, and transparency defects where applicable.
3. Do not mark Phase 4 done until the decision-maker has checked the Full Map and the first approved in-game art result.
