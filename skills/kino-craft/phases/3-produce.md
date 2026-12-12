# Phase 3 — Pose-to-Pose Production

Work directly in the **single production scene** validated in Phase 2 — do **not** create a separate throwaway `block.kino.json` or standalone blocking SVGs when one scene can progress cleanly from `@anchor` layout -> full timeline keyframes -> `kino_preview` review. Keep timing decisions separate from easing polish so curves never dissolve into uniform `ease-out` mush.

## Pass 1 — Timing & Structure (Lightweight Blocking)

1. **Set `vars`, `markers`, and `meta` first:**
   - Translate Phase 1 `MATERIAL` into OKLCH-balanced `vars` (`ground`, `support`, `ink`, `accent`). Remember the **70 / 25 / 5 budget** (area AND time: the accent is spent on 1–3 key events, not plastered everywhere).
   - Anchor `markers` to your `ARC` beats (or `kino beats track.wav` downbeats; lead audio transients by **1–2 frames@24 = 40–80 ms** at the *contact* frame, never behind).
   - Save `meta.treatment` and `meta.spark`.
2. **Lock beats before smoothing:**
   - For dense multi-shot timelines, step key poses at `markers` with `hold` first before adding curves. For a single short clip (`<= 20s`) already validated at `@anchor`, keyframe the full beat timeline directly in the same scene using intentional arrival curves from Pass 2.
   - Verify reading time for every `read`-role text: `T_hold >= L + chars/15 + 0.5s` (`L = 0.25s` if eye-trace continues, `0.5s` after a hard cut; minimum `0.83s`, single word `1.2s`).
   - Enforce **one primary focus per beat** (≤2 primary moving nodes at once; chain next arrival at 20–50% of previous travel).
   - First frame (`t = 0`) must already carry visual intent — never empty black fade-in.
3. **Verify rhythm shape early:**
   ```sh
   kino check scene.kino.json
   kino inspect scene.kino.json --rhythm
   ```
   Confirm energy peaks land at 60–85%, rest holds exist (20–40% of duration, ≥1 hold of ≥1.0s in clips ≥8s), and `arc_match` aligns with `ARC`.

## Pass 2 — Intent-Based Splines & Material Finish

An `ease` shapes the move that starts at its key, so put the arrival curve on the earlier key.

Replace `hold` only where motion is physically motivated. **Never** assign one global ease to the whole file.

| Intent | Curve / Technique | Typical Duration |
|---|---|---|
| Hard cut / punctuation | `hold` (1-frame cut, default transition) | 0 ms |
| Arrival from off-frame / clip-box mask reveal | `snappy` (`out_expo`, fast entry, long settle) | 300–550 ms |
| Heavy hero block / camera settle | `heavy_settle` (inertia start, long tail) | 800–1300 ms |
| Exit off-frame | `whip_in` / `in_expo` (~2/3 of entry duration) | 180–320 ms |
| Transfer / cut-on-peak whip-pan | `whip` (symmetric peak at `u=0.5`, cut at peak) | 250–450 ms |
| Editorial snap with subtle life | `snap_overshoot` (~3% overshoot) or spring `ζ >= 0.72` | 250–400 ms |
| Playful elastic mass (only if lens allows) | `spring` `ζ = 0.4–0.55` + `sx * sy = 1` squash | 400–750 ms |
| Continuous drift / ticker / scroll | `linear` (never for arrivals) | segment |
| Handcrafted / riso / zine cadence | `on_twos` (12 fps global) or `on_threes` (8 fps global) | segment |

- **Follow Rule 1-3-1:** Apply the chosen kinetic motor consistently across scenes, varying at most 3 parameters, with 1 deliberate climax rupture (e.g., 1-frame polarity inversion on the downbeat).
- **Avoid flat clip-art:** Load `reference/material-finish.md` for paper/concrete GPU noise, axonometric `defs`, `multiply` overprint, Slang shaders (`<12 lines`, `resolution: 0.5`), or optical depth when the lens calls for tangibility.
- **Check typography craft:** Load `reference/motion-grammar.md` if animating variable axes (`opsz`, `GRAD`), glyph staggers (≤12 chars only, ≤0.5s total), or Gerstner/Swiss grids.

## Pass 3 — Pre-Critique Verification & Export

```sh
kino check scene.kino.json --taste
kino inspect scene.kino.json --rhythm
kino inspect scene.kino.json --at @anchor
kino sheet scene.kino.json --frames 9 -o sheet.png
kino frame scene.kino.json --at @anchor -o anchor.png
```

- Fix all hard errors (`missing_asset`, `empty_time_window`, `resolve_failed`, `unresolved_placeholder`, `wcag_flash_risk`, `ultrafast_check` errors — `kino render` / `kino_render` refuses scenes with errors) and clear real warnings (`out_of_bounds`, `text_clipped`, `text_overlap`, `keyframe_outside_window`, `keyframe_after_end`, `ease_on_last_key`, `image_upscale`) before handing off to Phase 4.
- Via MCP, the commands above are `kino_check {"scene":"...","taste":true}`, `kino_inspect {"scene":"...","rhythm":true}`, `kino_inspect {"scene":"...","at":"@anchor"}`, `kino_preview {"scene":"...","frames":9}`, and `kino_preview {"scene":"...","at":"@anchor"}`.
- If the scene uses GPU shaders or `video` clips (`rhythm.shader_driven == true`), run `kino inspect scene.kino.json --visual --samples 36` (MCP: `kino_inspect { visual: true, samples: 36 }`) to measure real pixel-diff motion energy AND actual WCAG text contrast against the rendered GPU pixels behind every headline.
- **Seamless loop check (when looping):** run `kino loop scene.kino.json -o loop_diff.png` (MCP: `kino_preview { loop: true }`) to verify PSNR (`>= 32 dB`) and inspect the 4× diff heatmap between `t = 0s` and `t = duration - 1/fps`.
- **Fast incremental & bitrate-controlled delivery:** pass `--bitrate 6M --max-bitrate 8M`, `--workers auto`, and `--keep-parts` to `kino render` / `kino_render` so 1080p60 masters stay compact (~3–6 MB) on the zero-copy GPU encode path and subsequent text/outro edits only re-render changed frames. (Note: `--crf` forces CPU readback in `ultrafast` and is significantly slower than `--bitrate`.)
