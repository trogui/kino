---
name: kino-craft
description: Compose distinctive, studio-grade motion graphics and video scenes with the kino CLI/MCP. Enforces anti-slop direction, exact bundled-font facts, concise iterable scenes (vars, @in, repeat+stagger), rich material finishes, rhythm inspection, and closed-loop visual verification.
---

# kino-craft (Layer 2 — Agent Craft Pack)

`kino` is a domain-agnostic motion engine (`kino-core` + GPU/CPU backends). This skill lives **above** the engine to stop agents from regressing to generic "AI motion slop" and to keep scenes short enough to iterate on.

Benchmark lesson (same briefs, Opus 5.5 with plain Python/Pillow vs. with `kino`): `kino` won on speed (~2 s per preview loop) and timing, but lost on finish whenever the scene was flat vector shapes, and lost on iteration whenever the JSON grew to ~570 lines of copy-pasted nodes. The rules below fix both.

## 1. Bundled fonts (never guess)

Run `kino fonts` (MCP: `kino_utils {"action":"fonts"}`). These are the only faces that ship with ultrafast:

| id | family | class | weights | use for |
|---|---|---|---|---|
| `ultrafast:display` | Fraunces | **serif** (soft old-style display) | 100–900 | hero headlines, big numbers, warm editorial |
| `ultrafast:serif` | Instrument Serif | **serif** (condensed) | 400 only | editorial headlines, pull quotes, italic accents |
| `ultrafast:sans` | Geist | sans (grotesk, default) | 100–900 | body, UI, captions, labels |
| `ultrafast:wide` | Unbounded | sans (wide geometric) | 200–900 | loud short words, stats, posters |
| `ultrafast:mono` | Geist Mono | mono | 100–900 | telemetry, code, counters, tracked labels |

- `display` is a **serif**. For a bold sans headline use `ultrafast:sans` (700–900) or `ultrafast:wide`.
- `ultrafast:serif` ignores `weight`; get contrast from size and italics instead.
- Italic: wrap words in `*stars*`. It is italic only when no `em_*` param is set; with `em_font` the accent face renders upright.
- `ultrafast:wide` is very wide: give it an explicit `box.width` or it wraps early.

## 2. Anti-Slop Blacklist (never default to this combo)

Unless the user explicitly asks for it, **never** combine:
- Dark slate `#0f172a` background + purple/cyan radial glow
- Centered sans-serif headline + translucent dark rounded cards
- Identical 0.4s `out_cubic` slide-up on every element
- Zero pauses / constant uniform motion from `0s` to `end`

If you feel tempted to reach for that default, run `kino spark` first and commit to a radically different polarity, framing, and lens.

## 3. Composable Direction Lenses

Pick **one** primary lens in `lenses/` (never average all 5 together):
1. `lenses/swiss-editorial.md` — Asymmetric grid, bleeding display type, warm paper + single ink accent, sharp whip/snappy cuts.
2. `lenses/analog-print.md` — 12fps stepped *on-twos* (`on_twos` / `steps`), tactile grain (`0.08–0.10`), risograph/editorial print palette.
3. `lenses/technical-brutalist.md` — Hairline rules (`1–2px`), monospace telemetry, `scramble` & `number` counters, beat-locked percussive hits, blueprint/isometric diagrams.
4. `lenses/essay-atmospheric.md` — Embedded `video` footage, widescreen `2.39:1`, slow camera drift, soft masks, long breathing holds, ambient `audio`.
5. `lenses/tactile-elastic.md` — Physical weight (`spring` / `heavy_settle`), living GPU shaders + frosted `glass` refraction, warm organic palettes.

## 4. Concise, iterable scenes (aim for 150–260 lines)

A scene is a program, not a dump. If you are about to paste the 4th near-identical node, stop and use `defs` + `repeat`.

- **`vars` for every global constant.** Palette, type sizes, margins, repeated copy. Changing the accent must be a 1-line edit.
- **`@in` / `@out` inside `defs`.** Keyframes written relative to the node's own window move with it when `repeat` staggers it or `use` shifts it.
- **`repeat` + `stagger`** for lists, bars, grids, chips; `items` carry the data, `{{item.x}}`, `{{i}}`, `{{count}}` fill the template.
- **`scale: [sx, sy]`** for 2D squash/stretch and bar growth (`[1, 0] -> [1, 1]` with `anchor: [0.5, 1]`), instead of animating `box` sizes.
- **`markers`** for every beat (`"hero": "@intro + 0.6s"`); never repeat raw seconds in 10 places.

```json
{
  "vars": { "ground": "#ECE7DC", "ink": "#111111", "accent": "#E63218", "m": 96 },
  "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6, "background": "{{ground}}" },
  "markers": { "title": "0.3s", "bars": "@title + 0.9s", "hold": "@bars + 1.2s" },
  "defs": {
    "bar": {
      "type": "rect", "in": "@bars", "fill": "{{accent}}",
      "box": { "x": "{{item.x}}", "y": "{{item.y}}", "width": 120, "height": "{{item.h}}" },
      "transform": {
        "anchor": [0.5, 1],
        "scale": [ { "t": "@in", "v": [1, 0], "ease": "heavy_settle" }, { "t": "@in + 0.8s", "v": [1, 1] } ]
      }
    }
  },
  "nodes": [
    { "id": "bars", "type": "repeat", "def": "bar", "stagger": 0.12,
      "items": [ { "x": 96, "y": 420, "h": 420 }, { "x": 256, "y": 540, "h": 300 }, { "x": 416, "y": 320, "h": 520 } ] }
  ]
}
```

`vars` substitute `{{name}}` anywhere in the scene (vars may reference other vars); `{{item.*}}`, `{{i}}`, `{{index}}`, `{{count}}` stay reserved for `repeat`/`use` templates. If `kino check` reports a leftover `{{name}}` placeholder, the name is missing from `vars`.

## 5. Visual richness (beat a Pillow script on finish, keep the 2 s loop)

Flat fills on a flat ground read as clip-art. When a brief asks for any of the following, build depth and material explicitly:

- **Architectural / isometric / axonometric diagrams.** Draw each solid as 3 `path` faces (top light, left mid, right dark) with one shared `1–1.5px` ink stroke; 30° iso uses `dx = w·0.866, dy = w·0.5`. Draw the 3 faces once around `(0, 0)` in a `group` def, give the group `transform.translate: ["{{item.x}}", "{{item.y}}"]`, and `repeat` it over `items` ordered back to front (later items paint on top). Animate `trim_end` on hairline section lines, `scale: [1, 0] -> [1, 1]` (anchor bottom) to extrude volumes, and a `path` with dashed construction lines on a second, lighter ink.
- **Material textures (concrete, paper, stone, fabric).** Layer a `type: "gpu"` `noise` node over the ground with `blend: "multiply"` at `0.3–0.6` opacity: fine grain `scale: [4, 4]` + `octaves: 6` for paper; two layers (`[6, 6]` speckle + `[120, 120]` cloudy blotches) for concrete. Finish with `grain` (`0.04–0.08`).
- **Ink and print overlap.** `blend: "multiply"` on accent shapes and type so overlaps darken like real ink; `screen` for light leaks on dark grounds.
- **Glass and depth.** `glass` on a `group` (`frost`, `bend`, `bevel`, `lift`) over texture, type or a moving shader: glass only shows by refracting what is behind it. Add a soft `drop_shadow` for lift.
- **Living organic backgrounds.** A compact Slang shader beats a static gradient:

```json
{ "id": "bg", "type": "gpu", "op": "shader", "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
  "params": { "resolution": 0.5, "code": "float4 shade(float2 pos, float px) { float2 uv = pos / size(); float t = time() * 0.3; float n = sin(uv.x * 5.0 + t + sin(uv.y * 4.0 - t)) * 0.5 + 0.5; return float4(lerp(float3(0.92, 0.89, 0.83), float3(0.85, 0.36, 0.22), smoothstep(0.35, 0.9, n) * 0.35), 1.0); }" } }
```

Keep shaders under ~12 lines, `resolution: 0.5`, and palette-locked to the scene `vars` colors. Any `gpu` node sets `requires_gpu: true` (fine on ultrafast).

## 6. Mandatory 3-Phase Production Loop

### Phase A — Brief Treatment (5 hard decisions before writing JSON)
1. **Lens & Aspect Ratio** (e.g., `swiss-editorial`, `9:16`)
2. **Color Polarity** (max 3 colors: ground, ink, 1 signal accent → straight into `vars`)
3. **Typography Pair** from the font table (e.g., `display` serif + `mono`), scale contrast ≥ 3:1
4. **Rhythm & Pauses** (where the violent hit happens, where the 1.2s+ still hold happens)
5. **Finish & Material** (grain, multiply texture, glass, shader, or deliberately none)

### Phase B — 3 Style Frames (`kino compare`)
Build **3 divergent style-frame drafts** at the hero moment and render them side by side:
```sh
kino compare a.kino.json b.kino.json c.kino.json --at @hero -o compare.png
```
Pick the strongest, discard the other two.

### Phase C — Full Timeline + Closed-Loop Critique
1. Validate and check rhythm **before** rendering video:
   ```sh
   kino check scene.kino.json
   kino inspect scene.kino.json --rhythm
   kino inspect scene.kino.json --at @hero
   kino sheet scene.kino.json --frames 9 -o sheet.png
   kino sheet scene.kino.json --at @title,@hero,@hold --cols 3 -o beats.png
   ```
2. **Sheet labels cover the top-left corner.** `kino sheet` paints each cell's timestamp in its top-left corner, over your content. If the design has a header, logo, or index in the top-left, also check one clean `kino frame scene.kino.json --at @hero -o hero.png`.
3. Critique honestly:
   - Are >75% of segments using the same ease or duration? Fix pacing contrast.
   - Is `rest_ratio < 0.15`? Add deliberate stillness so text reads with authority.
   - Is `slide_syndrome_risk` medium/high? Break center symmetry.
   - Does any surface look like flat clip-art? Apply §5.
4. Check changes with `kino diff old.kino.json new.kino.json`, then export once:
   ```sh
   kino render scene.kino.json -o out.mp4
   ```

Times everywhere accept `1.5`, `1.5s`, `800ms`, `@marker`, `@marker + 0.2s`. A wrong marker name fails with the list of real markers; a time outside `0..duration` fails instead of rendering an empty frame.

## 7. Core Motion Craft Rules
- **Staging:** Lead the eye to ONE primary action per beat; never enter 6 unrelated elements at the same timestamp.
- **Anticipation & Weight:** Pair fast arrivals (`whip` 180–250ms or `snappy` 350ms) with slow settles (`heavy_settle` 800ms) or complete holds.
- **Contrast of Scale:** Pair giant bleeding type (`120–240px`) with crisp micro-annotations (`20–24px`), not medium-on-medium.
- **Audio Lock:** When audio exists, run `kino beats track.wav` and anchor `markers` directly to real downbeats.
