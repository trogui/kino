# Phase 2 — 3 Orthogonal Style Frames (<300 ms)

Real motion studios never animate before validating style frames. Because `kino` renders frames in ~50 ms, divergence is virtually free — use it to escape your first (most average) layout.

## 1. Force True Structural Orthogonality

Every pair among drafts `a`, `b`, and `c` must differ on **at least 3 of 5 structural axes** (color swaps of the same layout do not count):

1. **Mass topology:** tense third / edge-anchored / split diptych / full-bleed / tiny hero (<5% area).
2. **Figure-ground polarity:** light ground / dark ground / image-driven / inverted climax polarity.
3. **Typography role:** type-as-image / small technical annotation / zero text at anchor.
4. **Kinetic verb:** hard cut / shape morph / camera journey / slice-mask / accumulation.
5. **Material finish:** flat orthographic precision / print-ink multiply + boil / optical depth + light sweep / shader matter.

## 2. Assign the 3 Drafts

- **Draft A (`a.kino.json`):** Faithful execution of the Phase 1 Treatment.
- **Draft B (`b.kino.json`):** Invert **mass topology** AND **figure-ground polarity** while keeping the same TENSION and IMAGE.
- **Draft C (`c.kino.json`):** *"The frame you would hesitate to show a conservative client."* Draw one extra `kino spark` constraint from an unused axis and push typography to either **type-as-image** or **zero text**.

Keep each style-frame draft minimal (just enough keyframes around `@pre` and `@anchor` to test both composition and motion verb).

## 3. Render Two Instants Side by Side

A single frame hides the motion verb. Render both `@pre` (mid-action / setup) and `@anchor` (hero settle):

```sh
kino compare a.kino.json b.kino.json c.kino.json --at @pre    --distance -o pre.png
kino compare a.kino.json b.kino.json c.kino.json --at @anchor --distance -o anchor.png
```
(MCP: `kino_preview {"compare": ["a.kino.json", "b.kino.json", "c.kino.json"], "at": "@anchor", "distance": true}`)

Inspect the pairwise frame distances at each instant. If any pair collapses into a near-duplicate color swap, discard the one closer to `.kino/history.jsonl` and rebuild it on a different topology.

## 4. Decision Matrix (Score 0–2 Each)

| Criterion | Question |
|---|---|
| **Mute** | Does the TENSION read with all text ignored? |
| **Thumbnail** | At 1/8 size (squint test), are the hero silhouette and graphic idea immediately unmistakable? |
| **Subject** | Does it unmistakably belong to this subject's world rather than generic software/design? |
| **Distance** | Is it farthest from AI slop prototypes and recent project history? |
| **Producible** | Can the kinetic verb be executed cleanly in `kino` within 120–240 lines? |
| **Risk alive** | Is the Phase 1 `RISK` visibly intact? |

On a tie, always pick the frame **farthest from recent history**.

## 5. Graft, Never Average

If Draft A has the strongest topology/verb and Draft C has the strongest material/polarity, **graft** A's topology+verb onto C's material. **Never** blend two topologies or merge two palettes into muddy compromise. Discard the losing drafts and carry only the winner into Phase 3.
