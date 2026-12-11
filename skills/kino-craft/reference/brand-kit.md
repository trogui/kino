# Reference: Series & Brand Kit Mode

`kino-craft`'s default Phases 0–4 use `kino spark` and 3 orthogonal style frames to prevent repetition on standalone pieces. When producing a **multi-video series for one brand**, that exploration would break visual identity. Freeze the visual grammar once, then vary only the story.

## 1. Establish Once (Video #1)

Do not build a brand kit in the abstract. Produce Video #1 through normal Phases 0–4 using the real brand assets (official `logo.svg`, `.ttf`/`.otf` fonts, approved palette) until the hero frame and motion feel right.

## 2. Freeze a 3-Piece `brand-kit/` in the User's Workspace

Keep brand tokens in the user's project folder — never inside `kino`:

```text
brand-kit/
  brand-kit.md      # ~20 lines: locked grammar & rules
  base.kino.json    # ~40 lines: frozen vars, mix, hud, reusable defs
  anchor.png        # approved @anchor frame from Video #1
  assets/           # logo.svg, custom .ttf/.otf fonts, music beds
```

- **`brand-kit.md` (locked grammar):**
  - **Kinetic law (Rule 1-3-1):** 1 signature easing/motion feel and at most 2 allowed shot transition verbs (e.g. `cut` + `push`).
  - **Typography:** exact font IDs or `.ttf`/`.otf` paths for display, body, and mono, weight pairing, and minimum readable sizes.
  - **Color roles (70/25/5):** locked `ground`, `surface`, `ink`, `muted`, `accent` hexes and figure-ground polarity.
  - **Copy & audio rules:** tone, max words per beat, loudness (`-14 LUFS`, `-1 dBTP` for mixes with music or voice; silent or no `mix.loudness` for pieces with no real audio), and music BPM or approved bed tracks.
- **`base.kino.json` (starter skeleton, NOT a full scene):**
  - Freeze only `canvas` defaults, `vars` (palette, fonts, safe margins), `mix` (bus gains, loudness, ducking), optional `hud` (corner watermark or persistent lower-third), and 2–4 reusable `defs` (e.g. `pill`, `browser_card`, `stat_callout`, `end_card`).
  - Never clone a 300-line previous episode and patch it ad-hoc — dead markers, stale keyframes, and spacing drift accumulate immediately.
- **`anchor.png`:** the clean `kino frame --at @anchor` render from Video #1.

## 3. Produce Videos #2..N (Series Mode)

| Phase | Standalone Mode | Series / Brand Kit Mode |
|---|---|---|
| **0. Concept** | Fresh metaphor-verb & tension | **Same** — every episode still needs a real hook |
| **1. Treatment** | Run `kino spark`, derive `MATERIAL` | **Skip `kino spark`**; load locked `MATERIAL` + kinetic law from `brand-kit.md`. Keep `RISK` focused on staging, framing, or pacing — never palette swaps |
| **2. Style Frames** | 3 orthogonal drafts (`a`/`b`/`c`) | **Skip 3-way exploration**; render 1 fast `@anchor` check early to confirm layout fits the kit |
| **3. Produce** | New scene from scratch | Start from `base.kino.json`; keep `vars`, `defs`, `mix`, and `hud` intact; author only the new `shots`, `markers`, copy, and captures |
| **4. Critique** | Clean-context `kino-critic` | Same + **family check**: inspect the new `@anchor` next to `brand-kit/anchor.png` (`kino compare` or visually). If typography weight, spacing rhythm, or color balance look like a different brand, fix before rendering |

## 4. Multi-Format Cutdowns (16:9, 9:16, 1:1)

Keep `vars`, `defs`, `mix`, and shot order identical. Adjust only `canvas.{width,height}`, safe margins, camera framing, and text scale — never re-roll colors, fonts, or transition verbs across aspect ratios.
