# Reference: AI Motion Slop Catalog (30 Tells)

IDs align with `kino slop` (informational signals) and `kino-critic` review reports. Avoiding first-wave slop only to land on second-wave slop (`V10`) is still regression to the mean.

## Visual (V)
- **V1 — Slate + Violet/Cyan Glow:** Dark navy/slate ground (`L < 0.2`, hue `240–300°`) + radial violet/cyan glow or bloom.
- **V2 — Floating Glass Cards:** Translucent rounded rects (`alpha < 0.9`) with thin translucent white stroke (`#ffffff18–33`) and soft drop shadow.
- **V3 — Default Symmetry:** Everything centered on `x = 0.5` without symmetry being the explicit concept (`K-CENTER`).
- **V4 — Uniform Corner Radius:** Identical `radius` across >3 unrelated rectangles regardless of hierarchy.
- **V5 — Effect Smearing:** Bloom, outer glow, or soft drop shadow on >50% of nodes.
- **V6 — Violet-to-Blue Gradient Text/Accent:** Generic AI-brand linear gradient across headlines or pills.
- **V7 — Metrics Trio:** 3 identical side-by-side cards each containing 1 big number + 1 small gray label.
- **V8 — Filler Bokeh / Particle Webs:** Scattered low-alpha ellipses or fake "node network" backgrounds.
- **V9 — Literal Stock Icon Metaphor:** Lightbulb = idea, rocket = launch, shield = security, gear = settings.
- **V10 — Second-Wave Skill Slop:** Collapsing to the classic "tasteful AI" clusters — *warm cream `#F4F1EA` + Fraunces/Playfair + terracotta `#D97757`*, *cream `#F2EFE9` + black + vermilion `#E63218`*, or *pitch dark `#0A0B0D` + acid green `#C8FF2E` + mono eyebrows + hairlines* — when the subject did not ask for them.

## Typography (T)
- **T1 — Centered Hero Stack:** Large centered sans title + muted gray centered subtitle in the first 1.5 s.
- **T2 — Medium-on-Medium Scale:** Display/body ratio `< 3:1` (studio hierarchy targets `8:1–20:1`, with no intermediate sizes `< 1.5:1` apart).
- **T3 — Decorative Mono Eyebrows:** Tracked all-caps `"01 / FEATURE"` labels where no real numbered sequence exists.
- **T4 — Single Accent Word in Headline:** Coloring one word of a headline in accent color instead of treating accent as a temporal event.
- **T5 — Blanket Glyph Stagger / Scramble:** Per-character stagger or scramble on >50% of text nodes or on `read`-role sentences >12 chars.
- **T6 — Wall of Copy:** Reading load exceeding settled screen time (`> 3.5 words/s` or `T_hold < L + C/15 + 0.5s`) or bullet lists.

## Rhythm & Timing (R)
- **R1 — Single Duration Band:** >75% of animation segments clustered in `0.3–0.6s` (`p90/p10 <= 1.5`).
- **R2 — Single Ease Everywhere:** >75% of segments using `out_cubic` or symmetric Easy Ease (`v_peak < 2`, `t_peak ≈ 0.5`).
- **R3 — Default Fade + Slide-Up:** >50% of entries using `opacity 0->1` + `translate y +20->0` instead of cuts, clip-box mask reveals, or transforms.
- **R4 — Uniform Additive Pile-Up:** Linear stagger where everything enters and nothing exits or transforms.
- **R5 — Zero Stillness / Idle Wobble:** Continuous motion with `rest_ratio < 0.15` and no deliberate hold `>= 0.8–1.0s`.
- **R6 — Metronome Pacing:** Equal onset intervals (`CV < 0.2`) with flat energy curve and no climax.
- **R7 — Gratuitous Bounce:** Underdamped `spring` / `out_back` overshoot (`> 8%`) applied to editorial type or serious subjects.
- **R8 — Fade-to-Black Logo Outro:** Final 15% does nothing except fade a centered logo + tagline to black.

## Camera (M)
- **M0 — Aimless Ken Burns or Dead Slides:** Constant `1.0 -> 1.1` linear drift over the whole clip as filler, OR zero camera intent turning the piece into PowerPoint slides.

## Narrative (N)
- **N1 — Literal Brief Parroting:** On-screen text repeats the prompt verbatim instead of distilling a visual metaphor.
- **N2 — Moving Slide Deck:** Sequential `Title -> 3 Features -> CTA` isomorphic structure.
- **N3 — Zero Metaphor:** Showing a UI box or icon sliding in rather than a physical transformation (`X becomes Y`).
- **N4 — Premature Dump:** Revealing all key nodes before `t = 1.0s` with zero withholding or escalation.
- **N5 — Flat Emotional Arc:** Energy curve does not build toward a 60–85% climax or match `meta.treatment.arc`.
- **N6 — Dead Frame 0:** Empty black/solid frame or fade-in from 0 opacity at `t = 0` (kills thumbnail and muted autoplay).

## Sound (S) & Meta (X)
- **S1 — Wallpaper Audio / Whoosh Spam:** Constant flat music bed or whoosh SFX on every movement with zero silence.
- **S2 — Relentless Mickey-Mousing:** >80% of beats hit with a primary visual accent, erasing phrase phrasing.
- **S3 — Default Sound Kit Cliché:** Unvaried `riser + boom/sub_hit + chime` autopilot across unrelated subjects, or identical un-sculpted presets repeated flatly. Fix by removing the kit (silent is valid) or by keeping a few subject-native sounds; never by adding more exotic synthetic ones.
- **S4 — Naked Procedural Soundboard:** Dense procedural SFX with no real `src` music/VO behind them: 6+ cues, a rapid burst of clicks, tonal toys (`marimba`, `kalimba`, `harp_pluck`), noise brushes (`cloth_brush`, `paper_rustle`), or a synthetic bed (`tape_hum`) over digital silence. The agent cannot hear it; the viewer hears a cheap toy. Fix: silent, real `src` audio, or at most 3 quiet structural accents (`kino check`: `naked_sfx_spam`).
- **S5 — Loudness Pump on Sparse SFX:** `mix.loudness` of `-14`/`-16 LUFS` on a mix with only a few effects and no music/VO. The normalizer adds `+12..17 dB` and slams quiet foley into the limiter. Fix: omit `mix.loudness` or use `-20..-22` (`kino check`: `sparse_loudness_pump`).
- **X1 — Project House Style:** Different briefs in `.kino/history.jsonl` clustering in the same palette/layout/rhythm fingerprint.
- **X2 — Critique Sanding:** Iterative revisions stripping away the declared `RISK` until the piece becomes safe and average.

## Engine-Only Advisory Signals (`kino slop`)
- **V11 / V12 / V13:** Dense canvas coverage (`>92%`), narrow 2-tone palette, weak OKLab lightness separation.
- **T7 / T8 / T9 / T10:** All text center-aligned, `>3` font families, tiny text (`<19px`), single color + narrow scale range.
- **R9 / R10 / R11:** Single static hold `>55%` of clip, `>6` hard cuts/s, continuous camera competing with continuous foreground motion.
