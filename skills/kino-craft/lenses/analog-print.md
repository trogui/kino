# Lens: Analog Print (12fps On-Twos)

**Grammar:** Tactile risograph, newsprint, screenprint — physical ink texture and deliberate hand-animated frame cadence.

- **Palette:** Newsprint cream (`#EAE2D0`) or warm oatmeal (`#E5DCC8`) + 2 overprint inks (`#16386B` Prussian blue + `#C85A28` burnt ochre, or `#1F4E3D` forest + `#D94E34` terracotta). Use `blend: "multiply"` where ink layers cross.
- **Composition:** Editorial magazine columns, visible hairline registration marks, generous margins, data charts and diagrams drawn cleanly with SVG `path` (`trim_end`).
- **Typography:** High-contrast serif (`ultrafast:serif`) paired with technical mono (`ultrafast:mono`) for figures, captions, and animated `number` counters.
- **Motion Physics:** Use `on_twos` or `{"steps": 6}` / `{"steps": 8}` for stepped 12fps animation cadence! Contrast stepped foreground motion with completely still background plates.
- **Finish:** Prominent `grain` (`0.08–0.10`), subtle `vignette`, zero neon bloom, zero glossy gradients.
