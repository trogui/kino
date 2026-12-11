# Phase 1 — Director's Treatment (Pre-JSON Contract)

Lock creative decisions in plain language before touching JSON. Once you write JSON, inertia protects mediocrity.

## Step 1 — Inject External Entropy

Unless the user explicitly locked every visual parameter (control brief / strict brand guide), run:

```sh
kino spark --json
```

Pass brief flags when supported (`--duration <sec>`, `--has-asset`, `--seed <n>`). Pass `--has-audio` **only** when the piece will have sound: the user asked for it, the project supplies real audio (`src` music, VO, or recordings), or it is a live capture demo. Without `--has-audio`, `kino spark` never draws a sound rule (`S1`–`S6`), and the piece stays silent. Treat the drawn constraint IDs as **binding creative rules** together with their guardrails — do not re-roll until you get a comfortable default.

## Step 2 — Choose Lens (Subject-First)

1. Default: load `lenses/subject.md` and derive the visual grammar directly from Phase 0's mined materials and metaphor-verb.
2. Fallback or deliberate contrast: pick **one** relational lens from `lenses/` whose grammar fits the TENSION and does not conflict with the drawn `kino spark` IDs. Never blend two lenses.

## Step 3 — Write the 8-Field Treatment

Every field is mandatory and irreversible unless Phase 2 proves a structural failure:

```text
TENSION   <before -> after in 1 line>
IMAGE     <X becomes Y / X does Y to Z (metaphor-verb + single kinetic motor)>
ANCHOR    <the single unforgettable frame and its marker @anchor (= thumbnail)>
ARC       <energy 0-9 per beat with holds marked "|", e.g. "1 1 0 | 0 | 9 | 2 1">
CUT       <at least 2 things from the brief deliberately NOT shown or said>
MATERIAL  <color/texture/type derivation rule from the subject (NO literal hexes yet),
           typographic voice, max total word count, OKLCH 70/25/5 polarity rule>
SOUND     <"silent" by default. Otherwise: why this piece has sound (user request / real `src`
           audio / live capture clicks), the real track(s), and at most 1-3 quiet accents:
           which moment each one marks and its material. No beds or melodies made from DSP alone>
SPARK     <drawn IDs from `kino spark` + 1-line interpretation of each>
RISK      <the ONE bold choice that gives the piece authorship; kino-critic CANNOT remove it>
```

## Treatment Rules

- **`ARC` is a contract:** Peak energy belongs between **60% and 85%** of duration; include at least one stillness hold (`|`, ≥0.8–1.0s) and a pre-peak valley (`0–2`) before the climax hit (`8–9`). End with ≥0.5s settling air.
- **`CUT` forces restraint:** Good motion design is defined by what it refuses to explain on screen.
- **`MATERIAL` derives color, never copies defaults:** Name the physical referent and luminance polarity (*"wet slate + bleached limestone + 1 sodium-vapor signal"*), then translate into OKLCH tokens inside `vars` during Phase 2.
- **`SOUND` is `"silent"` unless sound is earned:** Editorial, typographic, social/X, and pure motion pieces write `SOUND: silent` and ship with no `audio` array. Write a sound plan only when (a) the user explicitly asked for sound/SFX, (b) the project supplies real audio via `src`, or (c) it is a live `kino capture` demo with sparse, quiet clicks on the real cursor clicks. Then ground the 1–3 accents in the subject's physical materials (store in `meta.treatment.sound`), keep them `-10` to `-18 dB` under any music/VO, and never fall back to `riser + boom + chime` autopilot (`S3`) or a naked procedural soundboard (`S4`). You cannot hear the result, so "silent" is never the lazy answer; it is the safe professional one (`reference/sound.md` §0).
- **`RISK` must be specific and falsifiable:** *"Bold typography"* is not a risk. *"Headline bleeds 18% off bottom-right at 16:1 scale ratio over 50% empty field"* is a risk.
- **Persist in scene:** Store this treatment under `meta.treatment` and drawn IDs under `meta.spark` in the scene JSON so `kino inspect --rhythm` and `kino-critic` can verify against it.

## Gate (Must Pass Before Phase 2)

All 8 fields written, `CUT` removes ≥2 brief items, `ANCHOR` is drawable in 1 frame, and `RISK` is falsifiable.
