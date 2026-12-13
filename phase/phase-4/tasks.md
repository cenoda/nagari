# Phase 4 Tasks

Status: **Done (2026-12-13).** Manual check passed and the decision-maker approved the Full Map and its background. Decisions are in `spec.md`. Do not reopen scope.

## Milestones

### 4.1 Set up and verify the production pipeline
- [x] Select `M-P1` for small icons and verify native 16×16 RGBA export using its standalone ONNX runner
- [x] Record the local setup, sample settings, and export steps in `pipeline.md`
- [x] Verify the separate larger-art workflow with a real Stability Matrix sample and native-grid cleanup

### 4.2 Decide which assets are needed now
- [x] List the assets needed for the first Full Map and keep optional assets out of the production list
- [x] Confirm the intended use, native dimensions, and display scale for each asset (map background: 640×400, 1×)
- [x] Verify redistribution terms before approving assets for the repository

Approved asset scope: **one map background image.** The player portrait, zone icons, item icons, weather icons, equipment-slot icons, and location thumbnails are excluded from this delivery.

- Background: `public/art/scenes/island_full.png`, used only as the Full Map overlay background. Zone names, the current-zone marker, the planned/locked state, and the close control stay in UI (SVG/CSS/text).
- The artwork must contain no zone names, current-location marker, locked-zone marks, or travel paths. It must include sea margin where the `바다` label can be placed.
- Rough relative zone placement is decided before generation. Exact anchor coordinates, source resolution, and display scale are confirmed after the large-art sample and a check at the minimum window (`960×600`). Where anchor data lives is decided in the implementation spec, not in the asset list.
- Color: start with low-saturation color. The map must not collide with the UI caution/danger and positive/negative colors, and labels must stay legible in both light and dark themes.
- Approved: 640×400 native, shown at 1× in the Full Map. Redistribution terms are checked (see 4.3).

### 4.3 Generate, integrate, and verify the approved assets
- [x] Show all 11 zones, distinguish playable from planned zones, and mark the current zone using core-provided state
- [x] Open the Full Map from the `전체 지도` button under the minimap and close it (button, Escape, outside click) without spending time or a turn; preserve existing travel controls
- [x] Move zone names, provisional anchors, and playable state out of TypeScript: anchors live in `content/zones.json`, and core sends `GameView.zones` (`playable` = the zone has locations)
- [x] Show a zone's description when its label is selected; ignore number-key choices while the map is open
- [x] Run the build checks in `spec.md` (`pnpm build`, `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`)
- [x] Render the candidate background in the Full Map: SVG `<image>` from `/art/scenes/island_full.png`, viewBox 160×100, drawn at 640×400 CSS px (1×, `image-rendering: pixelated`); fits the 960×600 minimum window. Zone anchors in `content/zones.json` follow the candidate's review placement
- [x] Redistribution checked: Qwen-Image-2512, its unsloth GGUF, and Qwen2.5-VL-7B are Apache-2.0 with no output restrictions; CivitAI model 144684 (PixelArtRedmond, artificialguybr) allows commercial use of generated images and no credit (`allowCommercialUse: Image`, `allowNoCredit: true`). The PNG is in `public/art/scenes/island_full.png` with a `CREDITS.md` entry
- [x] Check 1× rendering on the decision-maker's display: at Windows scaling other than 100%, 1 CSS px is not an integer number of device pixels
- [x] Follow the spec's click order and verify `07:00 → 07:12 → 07:16`, all 11 zone labels, and the current-zone marker
- [x] Get the decision-maker's manual sign-off on the map and the first approved art result
- [x] Update `design.md` when Phase 4 is actually done

## Out of Scope Reminder

Cooking expansion, save/load, NPCs, shops, boat fishing, playable new zones, tile movement, and a full island asset inventory.
