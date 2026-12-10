# Reference: Motion Physics, Editing, Titles & Kinetic Grammar

Distilled from classical animation (Thomas & Johnston), cinema editing (Walter Murch, Eisenstein), title design (Saul Bass, Pablo Ferro, Kyle Cooper, Greenberg, Elastic), Swiss/Japanese typography (Müller-Brockmann, Gerstner, Hofmann, Weingart), and kinetic identity systems (DIA Studio, Buck, Ordinary Folk).

## 1. The 15 Physics & Editing Axioms

1. **Design the speed graph, not the value graph.** Aim for `v_peak >= 3` with peak velocity in the first 30% (`t90 <= 0.35`). Symmetric Easy Ease `(0.33, 0, 0.67, 1)` (`v_peak = 1.5`) reads as PowerPoint.
2. **Enter = decelerate, exit = accelerate, symmetric = transfer only.** Objects entering from off-frame already have momentum — never give them an ease-in. Exits run at ~2/3 of entry duration with `whip_in` / `in_expo`.
3. **20/80 velocity asymmetry.** Spend `<= 30%` accelerating and `>= 70%` settling into pose — or build tension slowly and cut violently.
4. **Duration scales with `√distance` and mass.** Doubling travel distance multiplies time by `1.41×`, not `2×` (reference: `300ms` for 25% of canvas width). Heavier/larger blocks move slower.
5. **One primary action per beat (staging).** At most 2 primary nodes moving simultaneously. Chain the next element when the previous has completed **20–50%** of its travel (100% sequential feels robotic; 0% simultaneous feels like a lump).
6. **Stillness is material.** Reserve **20–40%** of total duration as readable rest, with at least one hold `>= 1.0s` in clips `>= 8s`.
7. **Silence before the hit.** Place an `80–250ms` *tension hold* or energy valley (`<= 30%` of peak) immediately before each major impact.
8. **Sync the contact frame, not the start keyframe.** Align arrival (`t90`) or hard cut **1–2 frames@24 (40–80ms) ahead** of audio transients. Visuals lagging audio always feel wrong.
9. **Hard cuts are the default.** A crossfade's midpoint is the lowest-contrast dead zone in the film. Use hard cuts, match cuts, or cuts-on-action; reserve crossfades (`<= 12f@24`) for explicit passage of time or atmosphere.
10. **Cut on motion.** Hide cuts when the focal element moves at `>= 50%` of `v_peak`, matching direction (`±20°`) and apparent screen velocity (`0.7–1.4×`) across the cut.
11. **Eye-trace governs the cut (Murch's Rule of Six).** Incoming focal point lands within `<= 15%` of diagonal (seamless) OR `>= 50%` away (deliberate shock). The middle band feels accidental.
12. **Shock cuts invert `>= 2` axes.** Collide polarity (light<->dark), scale (`>= 3×`), direction (`>= 90°`), density, or tempo simultaneously.
13. **Accelerate toward climax (60–85%), then release.** Metric montage tightens shot durations toward the peak, followed by `>= 0.5s` (up to `2s`) of settling air.
14. **Overshoot is a tonal register, not decoration.** Editorial `0–3%` (`ζ >= 0.8`), brand/product `3–8%` (`ζ ≈ 0.65–0.75`), playful `10–20%` (`ζ ≈ 0.4–0.55`). Never squash glyphs `> 3%`; use `180°` motion blur instead.
15. **Phase-locked stop-motion & flash safety.** Stepped animation runs in global phase (`on_twos` = 12fps, `on_threes` = 8fps) — slow action on twos, fast action on ones, continuous camera optional. **Hard safety limit (WCAG 2.3.1): `<= 3` high-contrast large-area flashes in any 1-second window.**

## 2. Reading Time & Kinetic Typography Math

Declare every text layer's role: **`read`** (must be read), **`glance`** (<3 words, `>= 0.5s`), or **`texture`** (exempt if `<4f`, `<1.2% H`, `> W/s`, or `>50%` cropped). **Cooper's rule:** critical names/titles always get at least one clean `read` exposure.

- **Settled Hold Formula (`read` role):** `T_hold = L + C / r + D`
  - `L`: `0.25s` if eye is already there, `0.50s` after a cut or new region.
  - `C`: characters including spaces (digits count `×1.5`).
  - `r`: `15 cps` standard display, `12 cps` proper names/numbers, `10 cps` expressive/hand-styled.
  - `D`: `0.5s` re-read buffer. **Absolute floor: `0.83s`** (`1.2s` for a single word); **ceiling: `7.0s`** (add `0.5–3% W/s` drift or cut).
- **Clock starts when settled** (`>= 90%` visible and speed `<= W/7 px/s`, i.e., `<= 274 px/s` at 1080p to prevent 24p judder). Faster than `W/2` requires `180°` motion blur and counts as `texture`.
- **Granularity:** Default to **baseline clip-box mask reveal** (`snappy`, `400–650ms`, `80–120ms` line stagger). **Never scale from 0** (`1.04 -> 1.00` settle is allowed). Glyph stagger ONLY on `<= 12` chars or `texture` (`<= 0.5s` spread). Anchor alignment edge or lock glyph positions when animating `wght`/`wdth` so text never reflow-jitters; update `opsz` to apparent screen px on camera zooms; enable `tnum` on counters.

## 3. 8 Master Title Mechanisms (Declare Only 1)
- **M1 Shape Morph (Saul Bass):** One graphic silhouette transforms into the subject (`X becomes Y`).
- **M2 Strip Slicing (*Psycho*):** Duplicate text across `3–7` horizontal mask strips converging with staggered lateral offsets, then broken apart on exit.
- **M3 Syncopated Split-Screen (Pablo Ferro):** Animated `taffy` `fr` tracks on syncopated durations `{6, 9, 15}f`; text lives in only 1 expanded (`3fr`) panel at a time.
- **M4 Diegetic Matter & Jitter (Kyle Cooper):** Deterministic `±1–3px` jitter, `on_twos`, double-exposure `screen`, scratch/dust masks.
- **M5 Fragmented Decoding (*Alien*):** Rectangular mask fragments reveal strokes out of reading order over extreme tracking.
- **M6 Macro Convergence & Pullback (*Stranger Things*):** Camera opens at `8×–20×` macro drift on glyph fragments (`texture`), then eases back to `1×` clean `read` title.
- **M7 Figure as Container (Elastic / Binder):** Giant silhouette or glyph (`0.7–1.0 H`) masks imagery or generative paths; small info text sits outside on the grid.
- **M8 Generative Path Growth (*The Last of Us*):** Seeded SVG `trim_end` branching paths drawing the landscape in `multiply`.

## 4. 8 Compositional Grammars (Anti-Centered-Slide)
- **A1 Tense Third (Bass):** Anchor display edge at `x = 0.333` or `0.667`, baseline at `y = 0.618`; micro-metadata (`1/12` scale) in opposite corner; `>= 45%` coherent void block.
- **A2 Monumental Bleed (Swiss Poster):** Display `0.55–0.8 H` (`tracking -3%`) bleeds `8–20%` off bottom/right, anchored cleanly to col 1; `H/45` mono metadata aligned on the exact same vertical edge (`16:1–20:1` ratio).
- **A3 Gerstner 58-Unit Mobile Grid:** Base unit `u = 1728 / 58 ≈ 29.8px` inside 90% title-safe (`96px` side / `54px` top-bottom); gutter `2u` yields exact integer widths for 2 (`28u`), 3 (`18u`), 4 (`13u`), 5 (`10u`), or 6 (`8u`) columns. Change column count between acts for variety + continuity.
- **A4 Vertical Spine + *Ma* (Japanese Editorial):** Permanent 90°-rotated spine at `x = 0.05–0.08`; insert `8–16f` empty breathing pauses between statements.
- **A5 Syncopated Split (Ferro):** `0–4px` gutters; `taffy` `fr` panels expand for the active focus.
- **A6 Horizontal Band (`0.2 H` at `y = 0.382`):** Action constrained inside one tense band surrounded by flat field.
- **A7 Macro-to-Wide Pullback:** 75% macro `texture` -> 25% pullback to `1×` `read`.
- **A8 Matte Container:** Silhouette/glyph matte + corner metadata outside the matte.

## 5. 12 Reusable Kinetic Motors (Rule 1-3-1)
Pick **1** motor per piece (`<= 3` parameter variations + `1` climax rupture):
`M1 Grid Mitosis` (`taffy` `flex-grow` animated) · `M2 Hinge` (edge-pivoted 2.5D `rotate_x`/`rotate_y` with `perspective`) · `M3 Slice & Shift` · `M4 Ink Bleed` (`12fps` noise-threshold mask) · `M5 Global Spring Chain` · `M6 Gravity Attractor` · `M7 Droste` (logarithmic zoom `s0*(s1/s0)^e(t)`) · `M8 Variable Axis Breathing` (`wght`/`wdth` + `taffy` reflow) · `M9 Global Quantization` (dot lattice + Bayer dither) · `M10 Light Reveal` (narrow `screen` specular sweep) · `M11 Draw-On Construction` (`trim_end` stroke then masked fill) · `M12 Path Metamorphosis`.

## 6. Seamless Loops (Trade-Show / Ambient Playback)
When the piece plays in a loop, treat the wrap from `t = duration` to `t = 0` as a designed cut or match-move: either return to the exact opening pose (visual parity between `t = 0s` and `t = duration - 1/fps`) or hide the loop seam inside a fast whip/wipe landing on frame 0. Never end on a dead fade-to-black that stalls the wall display.
