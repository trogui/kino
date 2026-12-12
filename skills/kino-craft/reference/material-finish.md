# Reference: Color, Materiality & Visual Richness in `kino`

Flat vector shapes on a flat background read as clip-art unless flatness is an intentional Swiss/blueprint discipline. Use these concrete `kino` techniques to beat hand-coded Python/Pillow scripts on finish while preserving the 2-second preview loop.

## 1. OKLCH 70 / 25 / 5 Budget (Area AND Time)

Construct palettes in perceptual **OKLCH** before converting to `vars`:
- **Dominant (~70% area):** High-key (`L 0.92–0.97`) or low-key (`L 0.06–0.14`) with subtle hue temperature from the subject. Avoid dead `#000`/`#FFF` unless portraying emitted light (`L6 Matrix`).
- **Support (~25% area):** `ΔL >= 0.25` from dominant; readable text requires `>= 4.5:1` contrast (APCA `Lc >= 75` short copy, `Lc >= 60` large display).
- **Accent (`<= 5%` area × time):** Chroma `>= 1.5×` support, tied to **one semantic concept**, spent only on 1–3 climax moments.
- **Grayscale Squint Test:** Desaturate the contact sheet — if visual hierarchy collapses, luminance separation failed.
- **Climax Polarity Inversion:** Happens **once** (or once per chapter) on a hard 1-frame beat cut or light sweep — never via a muddy crossfade.

## 2. Linear-Light Tangibility Pipeline

Order matters (grain and dither belong at the end so tone mapping does not distort them):
1. Depth-of-field parallax layers (`FG 1.3–1.6×` blur `4–12% H` · `Focus 1.0×` blur `0` · `MG 0.6–0.8×` blur `1–3px` · `BG 0.2–0.4×` blur `4–10px`). Animating which plane has `blur = 0` yields cheap optical *rack focus*.
2. Calibrated motion blur (`shutter 180°` = 0.5 frames by default; `0°` for stepped/blueprint/matrix lenses).
3. Light without neon slop:
   - **Key light:** Huge off-center radial gradient over ground (`ΔL 3–8%`) — barely visible, holds the frame together.
   - **Rim light:** `1–2px` brighter inner stroke on the light-facing edge.
   - **Specular sweep (M10):** Moving narrow linear gradient in `screen` masked by the hero shape.
   - **Halation (replaces glow):** High-threshold (`L > 0.85`), `8–20px` radius, `10–20%` opacity. **Never** use saturated neon outer glow or purple/cyan halos behind UI.
4. Vignette (`5–10%`, soft elliptical) -> Luma grain (`1.5–3.5%` subtle, `4–8%` print/analog) -> Dither (prevents 8-bit gradient banding).
5. **Codec reality check:** Ultra-fine 1px animated grain gets crushed by low-bitrate H.264/social recompression; for social delivery lean on static surface texture + slightly coarser grain (`1.5–2px`).

## 3. Concrete `kino` Material Recipes

- **Paper / Concrete / Stone Surfaces (`gpu` `noise` + `multiply`):**
  Layer a `type: "gpu"`, `op: "noise"` node over the ground with `blend: "multiply"` at `0.3–0.6` opacity:
  - Fine paper stock: `scale: [4, 4]`, `octaves: 6` (static to the surface).
  - Raw concrete / plaster: two stacked layers (`[6, 6]` fine speckle + `[120, 120]` cloudy blotches).
  - Finish with subtle `grain` (`0.03–0.08`).
- **Print / Ink Overprint:** Put `blend: "multiply"` on accent shapes and display type over light substrates so overlapping passes naturally darken like real ink; use `screen` for light leaks on dark grounds.
- **Architectural / Isometric / Axonometric Solids (`defs` + `repeat`):**
  Draw each 3D volume as 3 `path` faces (top light, left mid, right dark) around `(0, 0)` with one shared `1–1.5px` ink stroke (`30°` iso: `dx = w * 0.866`, `dy = w * 0.5`). Wrap in a `group` def, position via `transform.translate: ["{{item.x}}", "{{item.y}}"]`, and `repeat` over `items` sorted back-to-front. Extrude volumes cleanly with `scale: [1, 0] -> [1, 1]` (`anchor: [0.5, 1]`) and draw dashed construction lines with `trim_end`.
- **Refractive Glass (`glass`):** Apply `glass` (`frost`, `bend`, `bevel`, `lift`) on a `group` ONLY when there is moving texture, large type, or a living shader behind it to refract — never as flat empty translucent cards. Keep `lift` subtle (`0.02–0.06`) on dark scenes because `lift` operates in linear light and values above `0.1` wash dark substrates to milky gray.
- **2.5D Perspective Cards & Print Surfaces (`rotate_x`, `rotate_y`, `z`, `perspective`):** Give physical cards, prints, or UI planes real spatial tilt and camera-relative flips via `transform.rotate_x` / `rotate_y` / `perspective` (compiled to GPU `corner_pin`) instead of flat 2D slides or fake `scaleX` squashes.
- **Slang Shaders (`gpu:shader`) & Multi-Pass `bloom`/`grade` Chaining:** `ultrafast` evaluates shader output in linear RGB (`sRGB` colors look washed out if returned raw). `kino` automatically injects exact IEC 61966-2-1 helpers `srgb(r, g, b)` and `srgb3(float3)` into `shader`, `feedback`, and `raymarch` nodes, AND expands hex literals like `srgb("{{accent}}")` at compile time — so changing a single `vars` token re-themes both 2D layers and GPU shaders with zero build scripts. Query exact ports/params via `kino schema gpu:shader`, `kino schema gpu:bloom`, and `kino schema gpu:grade`.
  - **Port convention:** `gpu:shader` and `gpu:feedback` read upstream nodes on `inputs: { "in0": "<node_id>" }` (up to `in3`, sampled via `input(0, px)` in Slang), while post-processing ops (`gpu:bloom`, `gpu:grade`, `gpu:film_look`, `gpu:lut`) take `inputs: { "source": "<node_id>" }`. Mark upstream helper nodes `"hidden": true` so only the final pass draws (or attach `bloom`/`grade` directly in a shader node's `effects` array when no branching is needed):
  ```json
  {
    "id": "field_pass",
    "type": "gpu",
    "op": "shader",
    "hidden": true,
    "params": {
      "resolution": 0.5,
      "u0": [{ "t": 0.0, "v": 0.2, "ease": "heavy_settle" }, { "t": "@anchor", "v": 1.0 }],
      "code": "float4 shade(float2 pos, float px) { float2 uv = pos / size(); float r = exp(-12.0 * length(uv - float2(0.5))); return float4(srgb(\"{{accent}}\") * r * (0.4 + param(0)), 1.0); }"
    }
  },
  {
    "id": "bloom_pass",
    "type": "gpu",
    "op": "bloom",
    "hidden": true,
    "inputs": { "source": "field_pass" },
    "params": { "threshold": 0.85, "radius": 20.0, "intensity": 0.25, "wide": 0.3 }
  },
  {
    "id": "grade_pass",
    "type": "gpu",
    "op": "grade",
    "inputs": { "source": "bloom_pass" },
    "params": { "look": 1, "amount": 0.35 }
  }
  ```
- **Native GPU Particles & Text/Path Swarms (`gpu:particles`, `gpu:swarm`):** Never write external C++/Python CPU particle scripts dumping hundreds of MB of PNG plates. `kino` runs deterministic, scrubbable GPU particle systems natively:
  - `gpu:particles` (`kino schema gpu:particles`): closed-form sprite/spark/circle emitter along points, boxes, or SVG `emitter` paths with `rate` keyframes, `gravity`, `drag`, velocity `stretch`, `color_start`/`color_end`, and `ground` `bounce`/`splash`.
  - `gpu:swarm` (`kino schema gpu:swarm`): GPU particles that assemble into `text` or an SVG path `d` and scatter smoothly via `progress: 0..1` with `stagger`, `turbulence`, `shimmer`, and `stretch`. (Also see `gpu:instances` and `kino schema gpu` for all native simulation ops.)
- **Pixel Art & Razor-Sharp Close-Up UI Zooms (`filter: "nearest"`):** Set `"filter": "nearest"` on `type: "image"` or `type: "video"` nodes whenever scaling up pixel art, retro game captures, or close-up UI details so hard pixel edges stay crisp instead of softening under default bilinear filtering.
- **Cinematic Post-Finish (`effects`):** use `film_look` (`halation`, `grain`, `grit`, `softness`, `lift`, `vignette`) on `camera.effects` to remove synthetic 3D sheen, plus `adjust`, `lut` (`.cube`), `halftone`, `engrave`, `crt`, or `glitch` on any node or camera.
- **Rasterized 3D (`render3d` + `mesh` + `pin3d`) — Default 3D Path:** For physical/industrial/product subjects, extruded logos/type, or 3D-tracked callouts, default to `ultrafast`'s rasterized 3D ops (`mesh`, `light`, `camera`, `render3d`, `pin3d`) wired via `type: "gpu"` (`hidden: true` helpers + `inputs`). It renders >60 fps in 1080p, extrudes SVG `primitive: "path"` and `primitive: "text"` with 45° `bevel` natively, supports `.gltf`/`.glb`, PBR/glass/toon shading, and locks 2D `kino` UI layers onto 3D world points via `pin3d`.
  - **Multi-part SVG paths:** `mesh(primitive: "path")` auto-centers each path individually at `(0, 0, 0)`. Offset each piece by its SVG bounding-box center relative to the viewBox center divided by `units` (SVG Y-down maps to 3D Y-up).
  - **Studio metallic reflections:** wire a small procedural equirectangular `shader` (or HDRI image) into `render3d.inputs.environment` so metallic chamfers catch real softbox glints instead of looking flat.
  - **Unified animation:** `gpu.params` resolves `kino` `@markers`, `@in`/`@out`, stagger offsets, and named eases (`heavy_settle`, `snappy`, `whip`, etc.) in both `[{"t": ..., "v": ..., "ease": ...}]` and `{"keys": [...]}` syntax.
- **3D SDF Raymarching (`raymarch`) — Sculptural Hero Option:** Reserve `op: "raymarch"` for short studio hero shots that specifically need glossy floor bounce reflections, soft contact AO, or smooth boolean SDF blends (`smin`). Note: `ultrafast` `raymarch` has **no** `motion_blur` parameter and inherits `canvas.motion_blur` (~8× slower per frame), so omit `canvas.motion_blur` (or set `shutter: 0`) when using `raymarch`; `pin3d` does not attach to `raymarch`. Common Slang helper signatures: `sdBox(float3 p, float3 b, float r)` and `fbm3(float3 p, int oct)`. Remember any `gpu` node sets `requires_gpu: true`.
