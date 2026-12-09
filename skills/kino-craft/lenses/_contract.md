# Relational Lens Contract

A lens in `kino-craft` is a **generative grammar**, NEVER a color preset or template. Every lens file must follow these rules so the skill cannot collapse into a second repetitive house style:

1. **Zero literal hex colors.** Specify color purely through **OKLCH luminance/chroma relationships** (70/25/5 dominant-support-accent area×time budget, `ΔL`, polarity, inversion rules). Concrete colors always come from Phase 0's subject material or user brand tokens.
2. **Zero locked font brand names as defaults.** Reference generic typographic roles or `ultrafast:*` bundled IDs + optical/weight/tracking relationships.
3. **Required fields (all 6):**
   - `grammar`: 3–5 concrete relational rules (grid/scale ratios, camera/transition law, temporal cadence/shutter, finish/materiality).
   - `kinetic_motors`: compatible motors from `reference/motion-grammar.md` (pick ONE per piece under Rule 1-3-1).
   - `operators`: 3 mutators that deform this lens so two pieces using it never look like twins.
   - `own_cliche`: the exact "second mean" look this lens collapses into — **explicitly forbidden as a default**.
   - `taboos`: hard exclusions that preserve lens purity (never mix two lenses).
   - `incompatible_spark`: `kino spark` IDs that contradict this lens's structural physics.
4. **Budget:** Keep each lens under ~300–350 tokens so loading `SKILL.md` + active phase + 1 lens stays lighter than monolithic prompts.
