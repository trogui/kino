# Lens: Tactile / Elastic

**Grammar:** Industrial design, physical materials, optical refraction — elements behave like objects with mass, momentum, and surface response.

- **Palette:** Rich physical materials — warm terracotta (`#D95D39`), sunlit amber (`#F2B880`), deep mineral cobalt (`#1B3B6F`), porcelain (`#FAF6F0`). Avoid generic flat dark-mode UI.
- **Composition:** Layered depth planes: living procedural GPU `shader` backdrop beneath frosted refractive `glass` containers laid out cleanly with `taffy`, plus crisp foreground type and vector accents.
- **Typography:** Bold expressive display serif (`ultrafast:display` = Fraunces, 100–900) with variable `weight` shifts paired with clean sans/mono specs.
- **Motion Physics:** `spring` (`{"spring": [0.42, 2.0]}`) and `heavy_settle` for objects landing with physical weight, staggered offsets (`0.08–0.14s`), subtle `camera` push.
- **Finish:** `glass` refraction on foreground containers, controlled `bloom` (`intensity: 0.35–0.5`), soft `drop_shadow`, fine `grain` (`0.04`). Note: marks `requires_gpu: true`.
- **Material:** Concrete or stone grounds from two `gpu` `noise` layers (`[6, 6]` speckle + `[120, 120]` blotches) with `blend: "multiply"`; keep the shader palette-locked to `vars`.
