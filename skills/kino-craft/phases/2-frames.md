# Phase 2 — Anchor Validation (or 3-Way Style Tournament)

Validate the hero frame before animating the whole timeline. Because `kino` renders a frame in ~50 ms, catching a weak layout at `@anchor` is nearly free — without burning minutes on throwaway style-frame files when one strong commitment already lands.

## 1. Default Path — Single Committed `@anchor` (Clips `<= 20s`)

For a single short clip (`<= 20s`), commit directly to **1 scene** built from the Phase 1 Treatment:

1. Set up `vars`, `markers` (including `@anchor`), background/material treatment, and the hero `@anchor` composition in your production scene file.
2. Run `kino check scene.kino.json --taste` and render one clean `@anchor` frame:
   ```sh
   kino frame scene.kino.json --at @anchor -o anchor.png
   ```
   (MCP: `kino_preview {"scene": "scene.kino.json", "at": "@anchor"}`)
3. Score the frame against the **Decision Matrix** (§4). If it passes Mute, Thumbnail, Subject, and Risk Alive — and looks genuinely distinctive — **advance straight to Phase 3 in this same scene file**. Do not write throwaway `a/b/c.kino.json` studies.

## 2. Escalation Path — 3 Orthogonal Style Frames (`kino compare`)

Run the 3-way `a/b/c` tournament **only** when:
- the piece is a **flagship launch or brand film**,
- the user **explicitly asked for visual options**, or
- your first `@anchor` **looks generic or fails the taste/mute check** above.

### Force True Structural Orthogonality

Every pair among drafts `a`, `b`, and `c` must differ on **at least 3 of 5 structural axes** (color swaps of the same layout do not count):

1. **Mass topology:** tense third / edge-anchored / split diptych / full-bleed / tiny hero (<5% area).
2. **Figure-ground polarity:** light ground / dark ground / image-driven / inverted climax polarity.
3. **Typography role:** type-as-image / small technical annotation / zero text at anchor.
4. **Kinetic verb:** hard cut / shape morph / camera journey / slice-mask / accumulation.
5. **Material finish:** flat orthographic precision / print-ink multiply + boil / optical depth + light sweep / shader matter.

### Assign the 3 Drafts

- **Draft A (`a.kino.json`):** Faithful execution of the Phase 1 Treatment.
- **Draft B (`b.kino.json`):** Invert **mass topology** AND **figure-ground polarity** while keeping the same TENSION and IMAGE.
- **Draft C (`c.kino.json`):** *"The frame you would hesitate to show a conservative client."* Draw one extra `kino spark` constraint from an unused axis and push typography to either **type-as-image** or **zero text**.

Keep each style-frame draft minimal (just enough keyframes around `@pre` and `@anchor` to test both composition and motion verb).

## 3. Render Two Instants Side by Side (Tournament Mode)

A single frame hides the motion verb. Render both `@pre` (mid-action / setup) and `@anchor` (hero settle):

```sh
kino compare a.kino.json b.kino.json c.kino.json --at @pre    --distance -o pre.png
kino compare a.kino.json b.kino.json c.kino.json --at @anchor --distance -o anchor.png
```
(MCP: `kino_preview {"compare": ["a.kino.json", "b.kino.json", "c.kino.json"], "at": "@anchor", "distance": true}`)

Inspect the pairwise frame distances at each instant. If any pair collapses into a near-duplicate color swap, discard the one closer to `.kino/history.jsonl` and rebuild it on a different topology.

## 4. Decision Matrix (Score 0–2 Each)

Use this rubric both to gate the single `@anchor` render (§1) and to pick a winner in a 3-way tournament (§2):

| Criterion | Question |
|---|---|
| **Mute** | Does the TENSION read with all text ignored? |
| **Thumbnail** | At 1/8 size (squint test), are the hero silhouette and graphic idea immediately unmistakable? |
| **Subject** | Does it unmistakably belong to this subject's world rather than generic software/design? |
| **Distance** | Is it farthest from AI slop prototypes and recent project history? |
| **Producible** | Can the kinetic verb be executed cleanly in `kino` within 120–240 lines? |
| **Risk alive** | Is the Phase 1 `RISK` visibly intact? |

On a tie in a 3-way compare, always pick the frame **farthest from recent history**.

## 5. Graft, Never Average

In a 3-way compare, if Draft A has the strongest topology/verb and Draft C has the strongest material/polarity, **graft** A's topology+verb onto C's material. **Never** blend two topologies or merge two palettes into muddy compromise. Discard the losing drafts and carry only the winner into Phase 3.
