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
- **Slang Shaders (`type: "gpu"`, `op: "shader"`) & Linear RGB:** `ultrafast` evaluates shader output in linear RGB (`sRGB` colors look washed out if returned raw). `kino` automatically injects exact IEC 61966-2-1 helpers `srgb(r, g, b)` and `srgb3(float3)` into `shader`, `feedback`, and `raymarch` nodes, AND expands hex literals like `srgb("{{fault}}")` at compile time — so changing a single `vars` token re-themes both 2D layers and 3D shaders with zero build scripts.
- **Cinematic Post-Finish (`effects`):** use `film_look` (`halation`, `grain`, `grit`, `softness`, `lift`, `vignette`) on `camera.effects` to remove synthetic 3D sheen, plus `adjust`, `lut` (`.cube`), `halftone`, `engrave`, `crt`, or `glitch` on any node or camera.
- **3D SDF Raymarching (`raymarch`) & Hybrid 3D (`render3d` + `pin3d`):** For physical/industrial/product subjects, avoid flat clip-art circles or static schematic diagrams; use `op: "raymarch"` (built-in SDF primitives, soft shadows, bounce reflections, PBR `presetMaterial` 0..10) or `mesh`/`light`/`camera`/`render3d`/`pin3d` (via `hidden: true` + `inputs`). Keep heavy 3D shaders fast by setting `motion_blur: false` (default) on the GPU shader node — letting 2D vector overlays take full `canvas.motion_blur` without multiplying raymarch cost by 5× — and lower `resolution` (`0.5–0.75`) for soft atmospheric fields. Remember any `gpu` node sets `requires_gpu: true`.
