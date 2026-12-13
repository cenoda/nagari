# Phase 4 Art Pipeline

Production order: verify the tools with samples, approve the minimum asset list, then generate and integrate only that list. Pipeline samples are not game assets.

## Small icons: verified local M-P1 workflow

The standalone [AnticPan runner](https://github.com/AnticPan/mini-pixel-art) is installed outside the game at `D:/projects/nagari-art-pipeline`, revision `b0ba29f8994082ab1af89351bcce9f2d86919269`. Its `.venv` uses Stability Matrix's bundled Python 3.12 and has NumPy 2.5.5, ONNX Runtime 1.32.0, and Pillow 13.0.0. This path uses upstream `m-p1/model.onnx`, not the CivitAI `.safetensors` file or ComfyUI. It runs on CPU and needs no network after setup.

Run from the external tool directory in PowerShell:

```powershell
.\.venv\Scripts\python.exe .\mini_pixel_art_onnx.py --model m-p1 --n 8 --scale 1 --steps 16 --cfg 1.5 --seed 4180225 'diagonal fishing rod with a small silver reel' --out fishing-rod-native.png
```

`--scale 1` writes a native sheet: eight tiles across, 128×16 RGBA. Crop each tile to 16×16 without resizing. The setup produced `fishing-rod-01.png` through `fishing-rod-08.png` in the external directory. The same numerical seed is not a promise of browser parity. Keep the model, runner revision, prompt, seed, and tile index with any approved asset. Review the silhouette at 1× and inspect an integer-scaled preview. Do not import the enlarged preview.

## Larger art: selected Full Map candidate

The decision-maker selected the refined second draft for the Full Map. Keep the source and edited candidates outside the game repository in `D:/projects/nagari-art-pipeline/`:

- `nagari-island-qwen-wide_00001_.png`: generated with Qwen-Image-2512 GGUF Q4_K_M and PixelArtRedmond Qwen LoRA (CivitAI version 2696876, strength 0.9), seed `1484270`, Euler/simple, 20 steps, CFG 4. See `island-map-wide.api.json` for the exact prompt and model wiring.
- `nagari-island-v2-refined.png`: edited 640×400 background without labels. `refine_island_v2.py` reconstructs the subdued palette, north-ridge contour lines, harbor and village, back cove, and school.
- `nagari-island-v2-refined-review-960x600.png`: static review at 1:1 image placement. All 11 temporary labels fit without overlapping. This is not an in-game test or final anchor approval.

Integrated and approved (2026-12-13): the refined candidate ships as `public/art/scenes/island_full.png` at 640×400, shown at 1×, with anchors in `content/zones.json`. Redistribution terms were checked before integration (see `tasks.md` 4.3 and `CREDITS.md`). For future large art, repeat the same checks: redistribution terms, pixel grid at 1× and integer zoom, and placement at the 960×600 minimum window.

## Approval and integration

Keep unapproved PNGs, checkpoints, and tools outside the game repository. The upstream code and weights are MIT, but the upstream `NOTICE` identifies separate terms associated with the training data. Check the applicable terms before publishing outputs. The demo and release share `public/art/`; anything copied there ships. Use `art-work/raw/` and `art-work/staged/` only when local cleanup or comparison is useful. A native PNG that is ready to ship can go directly from the external output folder to `public/art/` after review and redistribution checks. See `ASSETS.md` for the directory roles and add applicable credits. In-game rendering and the Full Map click-through remain separate verification steps.
