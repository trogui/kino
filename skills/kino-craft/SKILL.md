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
6. **Silent by default, sound on purpose.** You cannot hear what you render. Editorial, typographic, social/X, and pure motion pieces ship **silent** (`SOUND: silent`, no `audio` array) unless (a) the user explicitly asks for sound or SFX, (b) the project supplies real audio via `src` (music, VO, recorded foley), or (c) it is a live `kino capture` browser demo, where sparse, quiet UI clicks match the real cursor clicks. Never add procedural SFX only because the engine has them (`reference/sound.md` §0).

## Pick the Route First

| Route | Use it for | Do |
|---|---|---|
| **Quick** | A clear brief, one idea, or an edit: a chart, a product demo, a caption video, a title card | Read `kino_utils {"action":"schema","topic":"example"}` (or `example:demo`, `example:captions`), name the one image that the viewer must remember, write the scene (silent unless invariant 6 allows sound), `kino_check`, look at a sheet, fix, render. Skip Phases 1, 2 and 4. |
| **Full** | A launch film, a brand piece, an open brief, or a request for something distinctive | Phases 0 to 4 below, in order. |

If you are not sure, use Quick, and go to Full only if the first sheet looks generic.

**Keyframe rule:** an `ease` shapes the move that **starts** at its key. Put an arrival curve such as `snappy` on the key *before* the arrival. On the last key it does nothing, and `kino_check` reports `ease_on_last_key`.

## Tool Map (CLI ↔ MCP)

The phase files show short CLI commands; every step has a direct MCP call (and CLI users can read any skill file with `kino skill [name]` or `kino skill --list`):

| Action | CLI | MCP |
|---|---|---|
| Editable starter | `kino init product-demo demo` | `kino_utils {"action":"init","topic":"product-demo","out":"demo"}` (new directory, also accepts `motion-graphics` or `captions`) |
| Schema / examples | `kino schema <topic>` (`example`, `gpu`, `gpu:noise`) | `kino_utils {"action":"schema","topic":"..."}` |
| Check (+ taste) | `kino check scene.kino.json [--taste]` | `kino_check {"scene":"...","taste":true}` |
| Single frame / sheet | `kino frame --at @anchor` / `kino sheet --at 0,1,2` | `kino_preview {"scene":"...","at":"@anchor"}` (comma-separated for sheet) |
| Automatic review | `kino sheet scene.kino.json --review auto -o review.png` | `kino_preview {"scene":"...","review":"auto"}` (timed diagnostics, clicks, transitions, zoom and text, up to 24 frames by default) |
| Transition | `kino sheet scene.kino.json --transition intro:demo -o cut.png` | `kino_preview {"scene":"...","transition":"intro:demo"}` (consecutive shot IDs) |
| Single shot | `kino render scene.kino.json --shot demo -o demo.mp4` | `kino_render {"scene":"...","shot":"demo","out":"demo.mp4"}` (includes the incoming transition and audio) |
| Compare frames | `kino compare a b c --at @anchor --distance` | `kino_preview {"compare":[a,b,c],"at":"@anchor","distance":true}` |
| Inspect / rhythm / visual | `kino inspect [--at T \| --rhythm \| --visual]` | `kino_inspect {"scene":"...","at\|rhythm\|visual\|diff_with":...}` |
| Render video | `kino render scene.kino.json -o out.mp4` | `kino_render {"scene":"...","out":"..."}` |
| Spark / fonts / sfx / capture | `kino spark` / `fonts` / `sfx` / `capture` / `doctor` | `kino_utils {"action":"spark\|fonts\|sfx\|capture\|beats\|slop\|fingerprint\|info"}` |
| Skill docs | `kino skill [phases/3-produce \| critic]` | MCP resources `skill://kino-craft/...`, `skill://kino-critic/SKILL.md` |

## Phase Router & Gates (Full Route)

Execute in order. Do not advance past a gate until it passes.

| Phase | Load | Mandatory Output / Gate |
|---|---|---|
| **0. Concept** | `phases/0-concept.md` | Metaphor-verb (`"X becomes Y"`). **Gate:** mute test — with all text removed, the described motion still expresses the TENSION. |
| **1. Treatment** | `phases/1-treatment.md` | Run `kino spark` (pass `--duration` and `--has-asset`; pass `--has-audio` only when invariant 6 allows sound, otherwise spark gives no sound rules). Lock the 8-field Treatment into `meta.treatment`. **Gate:** all 8 fields filled, zero hexes in `MATERIAL`, `RISK` named. |
| **2. Style Frames** | `phases/2-frames.md` | Build 3 scenes differing on `≥3/5` structural axes. Render `@pre` + `@anchor` with `kino compare` (`--distance` if supported). **Gate:** orthogonal distance passes; pick winner or graft (never average). |
| **3. Produce** | `phases/3-produce.md` | Pose-to-pose blocking (`hold`) → verify `kino inspect --rhythm` against `ARC` → intent-based splines → `kino check` + `kino slop` + `kino sheet` + clean `kino frame --at @anchor`. |
| **4. Critique** | `phases/4-critique.md` | Run `kino-critic` (MCP: `skill://kino-critic/SKILL.md`) in a **clean context** (no scene JSON, no author reasoning). Apply ≤3 concrete edits without deleting `RISK`. Max 3 rounds, then `kino render`. |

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

- Italic via `*stars*` works only when `em_*` is unset; setting `em_font` renders the accent face upright (or set `"style": "italic"` directly on any text node).
- Discover installed local/CJK fonts with `kino fonts --system` (MCP: `kino_utils {"action":"fonts","topic":"system"}`) or pass any `.ttf`/`.otf`/`.ttc` path directly in `font` / `vars`. Never bundle proprietary fonts in the engine.

## Concise, Iterable Scene Craft (Target 120–240 Lines)

A scene is a compact program, not a 600-line node dump:
- **`vars` for every token:** palette (`ground`, `ink`, `accent`), type sizes, margins, repeated strings. Changing the accent must be a 1-line edit.
- **`markers` for every structural beat:** `"anchor": "@setup + 1.4s"`; never scatter raw timestamps across 20 nodes.
- **`defs` + `repeat` + `@in`/`@out`:** if you are about to paste a 4th similar node, factor a `def` with keyframes relative to `@in`/`@out` so `stagger` shifts them cleanly.
- **`scale: [sx, sy]`** with `anchor` for bar growth, wipes, and area-preserving squash (`sx * sy = 1`), instead of animating layout `box` dimensions.
- **Auto-sizing pills & cards (never guess box width):** whenever placing text inside a pill, badge, callout, or button, wrap the text inside a `type: "group"` with `layout: { "display": "flex", "align": "center", "justify": "center", "padding": [14, 28] }`, `fill`, and `radius` — never guess a separate sibling `rect` width by eye. Run `kino check` to catch any container overflow, text overlap, or HUD collision before rendering.
- **2.5D perspective & real parallax:** use `transform.rotate_x`, `rotate_y`, `z`, and `perspective` (default `1200`) on any node or `group` (`corner_pin`), or assign `depth` (`0` fixed, `<1` far, `1` subject, `>1` near) + `camera.{drift,shake,haze,focus,aperture}` for automatic `scene2d`/`camera2d` parallax and optical rack focus.
- **Expressive vector, type, blends, effects & Lottie:** `path` supports shape morphing (`to` + `morph`), procedural presets (`kind: "star|polygon|circle|line|polyline|polygon_points"`), gradient `fill`, animated `dash`/`dash_offset`, hand-drawn `rough`/`boil`, and surface `texture` (`paper|grain|brush|hatch|stipple|mottle|weave|fur|halftone`). `text` supports `style`, `stroke`, OpenType `features`, variable `axes`, `glyphs.scale`, and rich `*emphasis*` (`em_highlight`, `em_underline`, `em_rise`, `em_draw`). All 19 W3C `blend` modes, 27 native `effects` (`stroke_outline`, `repeater`, `tint`, `levels`, `wave`, `twirl`, `dot_matrix`, `light_leak`, `lens_flare`, `grade`, `chroma_key`, `invert`, `threshold`, etc.), `type: "lottie"`, `type: "qr"`, `type: "svg"`, and `type: "code"` are first-class (`kino schema <node_type>`).
- **Multi-Shot Editing & Subject-Native Stereo Audio:** structure multi-scene pieces with top-level `"shots"` (each shot has its own local `0..duration` clock, `camera`, `background`, `nodes`, `audio`, and `transition`: `cut|crossfade|dip|wipe|push|slide|iris|zoom|dissolve|glitch|blur` with optional sculpted `sfx`) plus `"hud"` for global screen-space overlays. Render timed subtitles via `type: "captions"`. **Sound is optional (invariant 6):** when the piece has sound, prefer real recordings via `src`, mix with `"mix"` (`loudness`, `true_peak`, per-bus `gain_db`/`loudness`/`duck`), and add at most **1–3 restrained procedural accents** on structural moments, or tuck effects `-10` to `-18 dB` under real music/VO. The engine has 172 procedural SFX presets across 7 families (`ui`, `mechanical`, `motion`, `material`, `impact`, `tonal`, `atmosphere`; `kino sfx --list`), per-video character variation (pin across a series with `"sound_seed"`), continuous sculpting (`pitch`, `note`, `chord`/`strum`, `duration`, `brightness`, `damping`, `material`, `pan`/`pan_to`, `space`, `drive`, `reverse`, `vary`), automatic **`peak_at`** alignment, inline **`synth`** (10 DSP engines), and multi-layer **`layers`** — these are tools for when sound is needed, not a quota to fill. Reserve `mix.loudness` `-14`/`-16` for music/VO mixes; on a sparse SFX-only mix omit it or use `-20..-22`. Avoid naked soundboard spam (`S4`), `riser + boom + chime` autopilot (`S3`), and robotic OS TTS (`say` / `espeak`).
- **Live 60 fps Product Demo Capture:** query `kino schema capture` (and `kino schema pointer`, `kino schema camera`, `kino schema shots`, `kino schema <node_type>`) instead of guessing field names. Default to live 60 fps `clips` (`mode: "step"` deterministic virtual clock with 60 fps eased scroll & cursor, or `mode: "realtime"` CDP screencast; isolated browser context per clip unless `share_state: true`), load via `"events_file"`, wrap footage in `type: "window_frame"` (`macos|macos_mono|minimal|windows|none`, custom `dot_colors`/`title_font`/`separator_color`), drive `type: "pointer"` (`arrow|dot|hand|ring|crosshair|none`, custom `click_ring_color`/`shadow`) directly from `"events": "<clip>"` with organic auto-varied `"click_sfx"` / `"key_sfx"`, and track the cursor with `camera.follow` (`pointer`, `zoom` as a number or keys, `click_zoom`, `dead_zone`, `smoothing`, `inset`, `clamp_to_canvas`). Reserve static `shots` + `targets_file` + `ui_states` + `camera.frame` for still-state showcases.
- **Composable GPU graphs & 2.5D/3D boundary:** wire any node into a `type: "gpu"` op via `inputs: { "in0": "<node_id>" }` (or `"$backdrop"`), query `kino schema gpu` (and `gpu:<op>`) for exact ports/params, and animate `gpu.params` with standard `kino` keyframes (`[{"t": "@marker", "v": ..., "ease": "heavy_settle"}]`) or `{"keys": [...]}`. For product UI and motion graphics, default to 2.5D (`rotate_x`/`rotate_y`/`depth` parallax) and reserve rasterized `mesh` + `light` + `camera` + `render3d` (`hidden: true` helpers) + `pin3d` callouts or `raymarch` for light sculptural accents without `canvas.motion_blur`. For heavy ray-traced 3D, photoreal materials, or physics VFX, render a plate in Blender or `vork` and composite it into `kino` as a `type: "video"` layer.
- **`kino sheet` top-left overlay & MCP previews:** sheet timestamps paint over the top-left corner of each cell — always verify hero legibility with one clean `kino frame --at @anchor`. Via MCP `kino_preview`, pass comma-separated `at: "0s,0.5s,1.0s"` + `cols: 3` for beat sheets, `loop: true` for PSNR loop seam checks, `out` to save to disk, and `image: false` to omit base64 payloads.

## Reference Index (Load Only When Needed)

- `lenses/_contract.md` + `lenses/subject.md` (default) + 10 relational lenses (`monolith`, `swiss-kinetic`, `ink-paper`, `rubber`, `technical-blueprint`, `matrix`, `product-editorial`, `matter`, `xerox`, `oner`).
- `reference/slop-catalog.md` — 30 AI motion slop tells (including second-wave tells) mapped to `kino slop` codes.
- `reference/motion-grammar.md` — 15 physics/editing axioms, speed-graph curves, reading-time math (`T_hold`), 8 title mechanisms, 8 compositional grammars, 12 kinetic motors.
- `reference/material-finish.md` — Concrete `kino` recipes for axonometric geometry, paper/concrete GPU noise, Slang shaders, OKLCH 70/25/5, and tangibility.
- `reference/sound.md` — silence-first rule, the Deaf-Agent Rule / Naked-DSP Trap, `mix.loudness` on sparse mixes, `kino beats`, beat-leading, anti-mickey-mousing, J/L cuts, pre-drop silence, 172 stereo SFX presets grouped by use, per-video `sound_seed`, sculpting, `peak_at`, bespoke `synth`, and `layers`.
- `reference/brand-kit.md` — Freezing a reusable `brand-kit/` (`brand-kit.md` + `base.kino.json` + `anchor.png`) for consistent multi-video series and aspect-ratio cutdowns.
- `reference/troubleshooting.md` — Self-debugging & triage playbook (`kino doctor --json` / `kino_utils {"action":"info"}`, layer isolation, OS/GPU/capture fixes, minimal repro & issue filing).
