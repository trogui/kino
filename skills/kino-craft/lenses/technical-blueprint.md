# Lens L5: Technical Blueprint

Functional industrial honesty where every hairline, callout, and counter carries real meaning (Teenage Engineering / Braun / Dieter Rams).

## Grammar
- **Composition & scale:** Orthographic or 30° axonometric projection on a strict `8px` spatial module. `1–2px` construction hairlines, callout leaders strictly at `0°`, `45°`, or `90°`, numbered telemetry paired with one large hero schematic. Minimum readable micro-text `24px` at 1080p.
- **Color & polarity (OKLCH):** Neutral technical drafting ground (high-key matte `L 0.88–0.93` OR low-key instrument `L 0.08–0.12`, derived from subject), high-contrast ink (`ΔL >= 0.72`), and **1 single functional accent** reserved strictly for active state, warning, or measurement (`<= 5%` area×time). Climax: polarity flip or accent flood on the key measured component.
- **Typography:** `ultrafast:mono` (tabular figures, tracked labels `+6%` to `+12%`) paired with crisp `ultrafast:sans`. Labels carry genuine indexes/units (`01 / PRESSURE`, `48.2 mm`), never fake decorative gibberish.
- **Physics & cadence:** 1-frame mechanical snaps (`hold`), sample-and-hold counters (`8–12fps`), constant `linear` scan lines, and at most crisp `100–200ms` `snappy` settles. **0° shutter (no motion blur).**
- **Camera & finish:** Cuts function as orthographic view changes (plan -> elevation -> exploded view) or discrete magnification jumps (`2×`, `4×` inside a loupe frame). Subtle matte drafting surface (`grain 0–1%`); visible construction lines.

## Kinetic Motors
- Pick ONE: **Construction Draw-On / Exploded View (M11)** (`trim_end` stroke then fill) or **Grid Mitosis (M1)**.

## 3 Mutators
1. Build an axonometric 3-face solid (`defs` + `repeat`, back-to-front painter order) that extrudes from a flat plan (`scale: [1, 0] -> [1, 1]`).
2. Run a single continuous real-time drafting line (`R6`, `>= 3s`) while every other element stays locked.
3. Start light (drafting paper) and invert to dark instrument mode at the climax measurement (`K2`).

## Own Cliché (Forbidden)
- **Pitch dark `#0A0B0D` + acid lime `#C8FF2E` + decorative fake "01/02/03" monospace eyebrows + empty cyberpunk hairlines.** Every coordinate, dimension, and label must correspond to real subject data.

## Taboos & Incompatibilities
- **Taboos:** Gradients, neon glow, bloom, elastic bounce/overshoot, soft shadows, organic hand-drawn shapes, >1 accent hue, meaningless decorative callouts, emojis.
- **Incompatible spark IDs:** `M2`, `K4`, `K5`, `K6`.
