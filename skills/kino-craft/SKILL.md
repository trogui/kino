---
name: kino-craft
description: Compose distinctive, studio-grade motion graphics and video scenes with the kino CLI/MCP. Enforces anti-slop direction, 3-phase style exploration, rhythm inspection, and closed-loop visual verification.
---

# kino-craft (Layer 2 — Agent Craft Pack)

`kino` is a domain-agnostic motion engine (`kino-core` + GPU/CPU backends). This skill lives **above** the engine to stop AI agents from regressing to generic, repetitive "AI motion slop".

## 1. Anti-Slop Blacklist (Never default to this combo)

Unless the user explicitly asks for it, **never** combine:
- Dark slate `#0f172a` background + purple/cyan radial glow
- Centered sans-serif headline + translucent dark rounded cards
- Identical 0.4s `out_cubic` slide-up on every element
- Zero pauses / constant uniform motion from `0s` to `end`

If you feel tempted to reach for that default, run `kino spark` first and commit to a radically different polarity, framing, and lens.

## 2. Composable Direction Lenses

Pick **one** primary lens in `lenses/` (never average all 5 together):
1. `lenses/swiss-editorial.md` — Asymmetric grid, bleeding display type, warm paper + single ink accent, sharp whip/snappy cuts.
2. `lenses/analog-print.md` — 12fps stepped *on-twos* (`on_twos` / `steps`), tactile grain (`0.08–0.10`), risograph/editorial print palette.
3. `lenses/technical-brutalist.md` — Hairline rules (`1–2px`), monospace telemetry, `scramble` & `number` counters, beat-locked percussive hits.
4. `lenses/essay-atmospheric.md` — Embedded `video` footage, widescreen `2.39:1`, slow camera drift, soft masks, long breathing holds, ambient `audio`.
5. `lenses/tactile-elastic.md` — Physical weight (`spring` / `heavy_settle`), living GPU shaders + frosted `glass` refraction, warm organic palettes.

## 3. Mandatory 3-Phase Production Loop

### Phase A — Brief Treatment (5–6 hard decisions before writing JSON)
State in 5 short lines:
1. **Lens & Aspect Ratio** (e.g., `swiss-editorial`, `9:16`)
2. **Color Polarity** (max 3 colors: ground, ink, 1 signal accent)
3. **Typography Pair** (display/serif vs mono/sans, scale contrast ≥ 3:1)
4. **Rhythm & Pauses** (where the violent hit happens, where the 1.2s+ still hold happens)
5. **Camera / Finish** (locked tripod vs push-in, grain/bloom/zero-blur)

### Phase B — 3 Style Frames (`kino compare`)
Before animating a full timeline, build **3 divergent style-frame drafts** (`v1`, `v2`, `v3`) testing genuinely different framing, polarity, or typography at the hero moment, then render them side-by-side:
```sh
kino compare draft_a.kino.json draft_b.kino.json draft_c.kino.json --at 2.0s -o compare.png
```
Inspect `compare.png`, pick the strongest visual direction, and discard the other two.

### Phase C — Full Timeline + Closed-Loop Critique
1. Author the full scene using `markers`, `defs`/`use`/`repeat`, `taffy` layout, and contrasting curves (`whip`, `snappy`, `heavy_settle`, `spring`, `on_twos`).
2. Validate and check rhythm **before** rendering video:
   ```sh
   kino check scene.kino.json
   kino inspect scene.kino.json --rhythm
   kino inspect scene.kino.json --at @hero
   kino sheet scene.kino.json --frames 9 -o sheet.png
   ```
3. Critique `sheet.png` + `--rhythm` honestly:
   - Are >75% of segments using the same ease or duration? Fix pacing contrast.
   - Is `rest_ratio < 0.15`? Add deliberate stillness so text reads with authority.
   - Is `slide_syndrome_risk` medium/high? Break center symmetry.
4. Check changes with `kino diff old.kino.json new.kino.json`, then export once:
   ```sh
   kino render scene.kino.json -o out.mp4
   ```

## 4. Core Motion Craft Rules
- **Staging:** Lead the eye to ONE primary action per beat; never enter 6 unrelated elements at the same timestamp.
- **Anticipation & Weight:** Pair fast arrivals (`whip` 180–250ms or `snappy` 350ms) with slow settles (`heavy_settle` 800ms) or complete holds.
- **Contrast of Scale:** Pair giant bleeding type (`120–240px`) with crisp micro-annotations (`20–24px`), not medium-on-medium.
- **Audio Lock:** When audio exists, run `kino beats track.wav` and anchor `markers` directly to real downbeats.
