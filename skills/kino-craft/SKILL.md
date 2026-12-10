---
name: kino-craft
description: Use for any kino motion graphics or video authoring. Enforces Subject-First concepting, 8-field Director's Treatment, 3 orthogonal style frames, pose-to-pose production, relational zero-hex lenses, kino spark entropy, and separate-context critique to defeat AI motion slop and skill mode collapse.
---

# kino-craft (Layer 2 — Anti-Mean Direction System)

`kino` is a domain-agnostic headless motion engine (`kino-core` + GPU/CPU backends). This skill lives **above** the engine to stop agents from regressing to generic AI motion slop **and** to stop the skill itself from collapsing into a second repetitive house style.

## Core Invariants (Never Violate)

1. **Process in the skill, values outside it.** Zero hardcoded hex palettes or default house looks. Colors, typography, and motion derive from (a) the subject's physical world in Phase 0, (b) external entropy via `kino spark`, or (c) explicit user brand tokens.
2. **Subject lens first.** Synthesize grammar from the subject (`lenses/subject.md`) before touching a catalog lens. Catalog lenses are orthogonal fallbacks, never color templates.
3. **One kinetic law per piece (Rule 1-3-1).** Commit to **1** signature motion law, at most **3** parametric variations (scale, direction, density/speed), and **1** climax rupture. More than 3 unrelated transition verbs means the piece has no direction.
4. **Separate planning, blocking, splines, and critique.** Never jump from brief to final JSON, and never let self-critique sand down the declared `RISK`.
5. **Progressive loading.** Keep context light: load only the active phase in `phases/`, at most one lens in `lenses/`, and reference files in `reference/` on demand.

## Phase Router & Gates

Execute in strict order. Do not advance past a gate until it passes.

| Phase | Load | Mandatory Output / Gate |
|---|---|---|
| **0. Concept** | `phases/0-concept.md` | Metaphor-verb (`"X becomes Y"`). **Gate:** mute test — with all text removed, the described motion still expresses the TENSION. |
| **1. Treatment** | `phases/1-treatment.md` | Run `kino spark` (pass `--duration`, `--has-asset`, `--has-audio` if supported). Lock the 8-field Treatment into `meta.treatment`. **Gate:** all 8 fields filled, zero hexes in `MATERIAL`, `RISK` named. |
| **2. Style Frames** | `phases/2-frames.md` | Build 3 scenes differing on `≥3/5` structural axes. Render `@pre` + `@anchor` with `kino compare` (`--distance` if supported). **Gate:** orthogonal distance passes; pick winner or graft (never average). |
| **3. Produce** | `phases/3-produce.md` | Pose-to-pose blocking (`hold`) → verify `kino inspect --rhythm` against `ARC` → intent-based splines → `kino check` + `kino slop` + `kino sheet` + clean `kino frame --at @anchor`. |
| **4. Critique** | `phases/4-critique.md` | Run `kino-critic` in a **clean context** (no scene JSON, no author reasoning). Apply ≤3 concrete edits without deleting `RISK`. Max 3 rounds, then `kino render`. |

> **Series / Brand Kit Mode:** When producing multiple videos for a locked brand identity, load `reference/brand-kit.md` — freeze `vars`, `defs`, `mix`, `hud`, and 1 kinetic law in a workspace `brand-kit/`, skip `kino spark` and Phase 2 style-frame exploration on videos #2..N, and compare the new `@anchor` against Video #1's `anchor.png`.

## Bundled Fonts Truth Table (Never Guess)

Verify with `kino fonts` (MCP: `kino_utils {"action":"fonts"}`). Bundled OFL faces in ultrafast:

| id | family | class | weights | notes |
|---|---|---|---|---|
| `ultrafast:display` | Fraunces | **serif** (soft old-style) | 100–900 | hero headlines, warm editorial (`display` is serif, not sans) |
| `ultrafast:serif` | Instrument Serif | **serif** (condensed) | 400 only | ignores `weight`; contrast via size and `*italics*` |
| `ultrafast:sans` | Geist | sans (grotesk) | 100–900 | bold sans headlines (700–900), UI, captions |
| `ultrafast:wide` | Unbounded | sans (wide geometric) | 200–900 | short loud words (1–3 words); set explicit `box.width` |
| `ultrafast:mono` | Geist Mono | mono | 100–900 | telemetry, tabular counters, tracked micro-labels |

- Italic via `*stars*` works only when `em_*` is unset; setting `em_font` renders the accent face upright.
- For CJK (Japanese/Chinese/Korean) or custom typography, pass a system font path (e.g. `"/System/Library/Fonts/Hiragino Sans GB.ttc"` on macOS) or a project `.ttf`/`.otf` path directly in `font` / `vars`. Never bundle proprietary fonts in the engine.

## Concise, Iterable Scene Craft (Target 120–240 Lines)

A scene is a compact program, not a 600-line node dump:
- **`vars` for every token:** palette (`ground`, `ink`, `accent`), type sizes, margins, repeated strings. Changing the accent must be a 1-line edit.
- **`markers` for every structural beat:** `"anchor": "@setup + 1.4s"`; never scatter raw timestamps across 20 nodes.
- **`defs` + `repeat` + `@in`/`@out`:** if you are about to paste a 4th similar node, factor a `def` with keyframes relative to `@in`/`@out` so `stagger` shifts them cleanly.
- **`scale: [sx, sy]`** with `anchor` for bar growth, wipes, and area-preserving squash (`sx * sy = 1`), instead of animating layout `box` dimensions.
- **Auto-sizing pills & cards (never guess box width):** whenever placing text inside a pill, badge, callout, or button, wrap the text inside a `type: "group"` with `layout: { "display": "flex", "align": "center", "justify": "center", "padding": [14, 28] }`, `fill`, and `radius` — never guess a separate sibling `rect` width by eye. Run `kino check` to catch any container overflow, text overlap, or HUD collision before rendering.
- **2.5D perspective & real parallax:** use `transform.rotate_x`, `rotate_y`, `z`, and `perspective` (default `1200`) on any node or `group` (`corner_pin`), or assign `depth` (`0` fixed, `<1` far, `1` subject, `>1` near) + `camera.{drift,shake,haze,focus,aperture}` for automatic `scene2d`/`camera2d` parallax and optical rack focus.
- **Native vector QR, SVG & Code:** use `{"type": "qr", "value": "{{url}}", "fg": "#0B1219", "bg": "#FFFFFF"}`, `{"type": "svg", "src": "logo.svg"}` (never paste 500-line brand SVG paths by hand), and `{"type": "code", "code": "...", "language": "rust"}` for syntax-highlighted typing panels.
- **Multi-Shot Editing & Audio (`v0.1`):** structure multi-scene pieces with top-level `"shots"` (each shot has its own local `0..duration` clock, `camera`, `background`, `nodes`, `audio`, and `transition`: `cut|crossfade|dip|wipe|push|slide|iris|zoom|dissolve|glitch|blur` with optional `sfx`) plus `"hud"` for global screen-space overlays (lower thirds, watermarks, captions). Mix audio with top-level `"mix"` (`loudness`, `true_peak`, per-bus `gain_db`/`loudness`/`duck`), render timed subtitles via `type: "captions"` (`karaoke|pop|reveal|plain`, driven by Whisper/word JSON, SRT, VTT, or inline `words`), and trigger zero-asset procedural foley with `"sfx": "click|click_soft|click_hard|key_tap|whoosh|whoosh_fast|sub_hit|pop|chime|riser|tick"` (`kino sfx --list`). **Audio rule:** never use robotic OS TTS (`say` / `espeak`) in deliverables — default to clean music + procedural SFX + crisp typography, or use a real human / neural voiceover file when explicitly provided.
- **Live 60 fps Product Demo Capture (`v0.1`):** query `kino schema capture` (and `kino schema pointer`, `kino schema camera`, `kino schema shots`, `kino schema <node_type>`) instead of guessing field names. Default to live 60 fps `clips` (`mode: "step"` deterministic virtual clock with 60 fps eased scroll & cursor, or `mode: "realtime"` CDP screencast; isolated browser context per clip unless `share_state: true`), load via `"events_file"`, wrap footage in `type: "window_frame"` (`macos|minimal|none`), drive `type: "pointer"` directly from `"events": "<clip>"` with automatic `"click_sfx"` / `"key_sfx"`, and track the cursor with `camera.follow` (`pointer`/`events`, `zoom`, `click_zoom`, `dead_zone`, `smoothing`, `inset`, `clamp_to_canvas`). Reserve static `shots` + `targets_file` + `ui_states` + `camera.frame` for still-state showcases.
- **Composable GPU graphs:** wire any node into a `type: "gpu"` op via `inputs: { "in0": "<node_id>" }` (or `"$backdrop"`), and mark offscreen texture/3D helper nodes (`mesh`, `light`, `camera`, `render3d`) with `"hidden": true` for `pin3d` callouts or extruded `raymarch` logos.
- **`kino sheet` top-left overlay & MCP previews:** sheet timestamps paint over the top-left corner of each cell — always verify hero legibility with one clean `kino frame --at @anchor`. Via MCP `kino_preview`, pass comma-separated `at: "0s,0.5s,1.0s"` + `cols: 3` for beat sheets, `loop: true` for PSNR loop seam checks, `out` to save to disk, and `image: false` to omit base64 payloads.

## Reference Index (Load Only When Needed)

- `lenses/_contract.md` + `lenses/subject.md` (default) + 10 relational lenses (`monolith`, `swiss-kinetic`, `ink-paper`, `rubber`, `technical-blueprint`, `matrix`, `product-editorial`, `matter`, `xerox`, `oner`).
- `reference/slop-catalog.md` — 30 AI motion slop tells (including second-wave tells) mapped to `kino slop` codes.
- `reference/motion-grammar.md` — 15 physics/editing axioms, speed-graph curves, reading-time math (`T_hold`), 8 title mechanisms, 8 compositional grammars, 12 kinetic motors.
- `reference/material-finish.md` — Concrete `kino` recipes for axonometric geometry, paper/concrete GPU noise, Slang shaders, OKLCH 70/25/5, and tangibility.
- `reference/sound.md` — `kino beats`, beat-leading (1–2 frames ahead), anti-mickey-mousing, J/L cuts, pre-drop silence.
- `reference/brand-kit.md` — Freezing a reusable `brand-kit/` (`brand-kit.md` + `base.kino.json` + `anchor.png`) for consistent multi-video series and aspect-ratio cutdowns.
- `reference/troubleshooting.md` — Self-debugging & triage playbook (`kino doctor --json` / `kino_utils {"action":"info"}`, layer isolation, OS/GPU/capture fixes, minimal repro & issue filing).
