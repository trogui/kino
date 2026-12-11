# Phase 0 — Concept: Brief to Metaphor-Verb

Never jump from a user brief to a lens or to JSON. The subject's physical world is the only inexhaustible source of visual originality.

## Procedure

1. **Literal summary (1 line):** State what the brief asks for factually.
2. **Extract the TENSION (`before -> after`):** Identify the single perceptual or emotional shift the viewer must feel (not a list of features).
   - Weak: *"Explain our fast database with 3 metrics."*
   - Strong: *"Bottlenecked waiting -> instantaneous arrival."*
3. **Mine the subject's world (10 concrete anchors):** List 10 nouns, verbs, materials, tools, and textures native to the **subject itself**, never to the generic software/marketing category.
   - For a bakery tool: *ferment, crust, flour dust, oven window, score blade, steam* — not *app, dashboard, sparkles, rocket*.
   - For a space probe: *parabolic dish, telemetry carrier, inverse-square decay, copper foil, gold record groove* — not *neon grid, sci-fi HUD*.
   - **Sound is a separate, optional question.** The piece is silent by default (`SKILL.md` invariant 6). Only when the user asked for sound, the project supplies real audio (`src`), or it is a live capture demo, also note 2–3 physical sounds of the subject (*crust crackle, wooden peel thud* / *relay click, carrier ping*). They are candidates for at most 1–3 quiet accents, not a list to use up.
4. **Verbalized Sampling (5 candidates + estimated typicality):** Propose 5 distinct visual ideas and estimate the probability (`0.0–1.0`) that a typical AI agent would propose each one for this brief.
5. **Kill the mode:**
   - Delete the **top 2 highest-probability** ideas immediately.
   - Delete any idea built around a literal stock icon (lightbulb, rocket, shield, gear), a dashboard mockup, a 3-column metrics trio, bullet points, disconnected flat 2D schematic diagrams, or a logo-fade reveal (unless the user explicitly requested it).
   - For physical, industrial, or product subjects, favor a **tactile object or continuous spatial move** (real 2.5D perspective cards, SDF `raymarch` hardware, or one shape physically morphing into the next) over flat PowerPoint-style diagrams.
6. **Mutate surviving candidates (apply 1 operator if still literal):**
   - *Scale jump:* micro <-> macro (detail becomes the landscape).
   - *Material substitution:* render an abstract process in a physical medium from step 3.
   - *Process as time:* the film's pacing mirrors the subject's real-world cycle.
   - *Literalize the idiom:* turn a verbal phrase into physical motion.
   - *Show the absence:* depict the thing only through what it displaces or leaves behind.
   - *One object through time:* a single hero endures every transformation.
7. **Score survivors (0–2 each):**
   - **Subject-native:** Could this visual only belong to this subject?
   - **Motion-native:** Is the idea itself a *movement*, or just a static poster sliding in?
   - **Thumbnail:** Can it be summarized in ≤6 words and drawn in one still frame?
8. **Write the winning idea as a verb:** `"X becomes Y"` or `"X does Y to Z"`.
   - If your winner is a noun (*"a latency chart"*), it is not an idea yet. Rewrite it as a physical transformation (*"a jammed queue snaps into a single unbroken hairline"*).

## Gate (Must Pass Before Phase 1)

**Mute Test:** Imagine deleting every text node and muting audio. Does the physical action in step 8 still communicate the `before -> after` TENSION? If not, return to step 6.
