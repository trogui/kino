# How `kino` compares to `vork`, Remotion, and HyperFrames

Each tool in the agent-video space optimizes for a different job. Here is an honest breakdown of where `kino` wins, where another tool is the better choice, and when to combine them.

## At a glance

| | `kino` | `vork` | Remotion | HyperFrames |
|---|---|---|---|---|
| **Sweet spot** | Live 60 fps product demos, launch videos, 2D/2.5D motion graphics | Ray-traced 3D, VFX, physics simulation, low-level 2D canvas | Videos that reuse existing React components | HTML-based compositions, footage editing, human timeline GUI |
| **Scene authoring** | Compact JSON with `vars`, `defs`, `shots`, `@markers` | JSON or Python/TS SDK (low-level nodes & tracks) | TypeScript / React / CSS | HTML / CSS / JS with timing attributes |
| **2D layout engine** | **Flexbox & Grid (`taffy`)** + pre-render overlap/overflow checks | None (manual pixel coordinates & SVG paths; `vork ask` reads bounds) | Browser CSS | Browser CSS |
| **Live browser demos** | **Built-in 60 fps Playwright capture** + `window_frame` + synced `pointer` + `camera.follow` auto-zoom | None (*"not an editor"*) | DIY (record externally) | DIY or film an HTML page directly |
| **Audio & SFX** | **172 procedural stereo SFX + 10 synths**, `peak_at`, auto-ducking, loudness/true-peak mix | External audio files + linear `gain` | External audio files | External audio files |
| **3D & VFX** | 2.5D perspective/parallax + lightweight shaders (`render3d`) | **Full ray-traced PBR**, OpenUSD/glTF, smoke/rigid/particle sims | Three.js / WebGL in Chrome | Three.js / WebGL in Chrome |
| **Agent interface** | **5-tool MCP server** + embedded `kino-craft`/`kino-critic` skills + CLI | CLI + Python/TS SDK + skill (no MCP server) | CLI + React project | CLI + skills + desktop Studio |
| **Hardware** | Local GPU (Apple Silicon, Linux Vulkan, Windows Vulkan) | Local GPU with ray queries (macOS 15+, recent NVIDIA/AMD) or paid Vork Cloud | Any CPU, Docker, or AWS Lambda | Any CPU, Docker, or AWS Lambda |
| **License** | **MIT / Apache-2.0** (true open source) | **Source-available** preview (no hosted services; future versions may be paid) | Paid company license (>3 people) | Apache-2.0 (paid Studio Pro) |

---

## `kino` vs `vork`

`vork` is a seriously impressive GPU engine built by Voyager (Nullframe, Inc.) with full ray-traced 3D, VFX simulation, and a fast low-level 2D vector canvas (`moda-engine`). They solve overlapping-sounding but very different jobs:

**Choose `kino` when:**
- **You are making a product demo or launch video.** `kino capture` records real browser interactions at 60 fps, tracks clicks and keystrokes, frames the recording in a `window_frame`, drives a synced `pointer` with click/key SFX, and auto-zooms the camera onto the action. `vork` does not record browsers or edit multi-shot demos.
- **You want high-level 2D layout instead of manual coordinates.** In `kino`, cards, pills, grids, and typography flow with Flexbox/Grid (`taffy`), and `kino check` catches text overlaps, container overflows, HUD collisions, and contrast flashes in `<5 ms` before rendering. In `vork`, 2D positioning is manual coordinates and raw SVG paths.
- **You want multi-shot editing and complete audio out of the box.** `kino` gives agents native `shots` with local clocks, relative `@markers`, 11 transitions, 172 stereo procedural SFX presets, 10 DSP synth engines, and bus mixing with automatic ducking and loudness normalization — so an agent delivers a finished video with sound instead of a silent clip.
- **You want native MCP + anti-slop direction.** `kino` ships a compact 5-tool MCP server, plugins for Claude Code / Gemini CLI / Antigravity, pacing (`--rhythm`) and slop (`kino slop`) analyzers, and Brand Kit mode for consistent multi-video series.
- **You need true open source (MIT / Apache-2.0).** `vork` is source-available ("free during research preview"), reserves paid terms for future versions, and forbids offering it inside a hosted/SaaS render pipeline. `kino` is MIT/Apache-2.0 with no hosted-service restrictions.

**Choose `vork` when:**
- Your shot needs **ray-traced 3D, photoreal materials, glass/caustics, volumetric fog, glTF/OpenUSD models, or GPU physics simulations** (particles, smoke, rigid bodies).
- You have no local GPU and want to pay per second on Vork Cloud.

**Use them together:** Render a ray-traced 3D or VFX hero plate in `vork` (or Blender) to `.mp4` / ProRes `.mov`, and drop it into a `kino` multi-shot scene alongside Flexbox typography, live product capture, transitions, captions, and mixed stereo audio.

---

## `kino` vs Remotion

**Choose `kino` when:**
- You want an AI agent to produce a complete video quickly from a brief without scaffolding a React/Node project, fighting CSS timing bugs, or waiting on headless Chromium frame captures. In paired A/B tests, agents finished **1.7×–1.9× faster** end-to-end with **8.8× faster** 1080p60 exports and **0 lines** of custom render/capture glue code.
- You want built-in Playwright product demo capture, procedural SFX + loudness mixing, and MIT/Apache-2.0 licensing with no company-size threshold.

**Choose Remotion when:**
- The video must directly render and reuse your existing **React / Tailwind UI components**.
- You need **GPU-less rendering** in CI, Docker, or AWS Lambda, or a human browser Studio for manual timeline scrubbing.

---

## `kino` vs HyperFrames

**Choose `kino` when:**
- You want native GPU speed (100–200 fps 1080p60 on Apple Silicon, sub-second contact sheets) rather than headless Chrome screenshot capture.
- You want declarative Flexbox/Grid layout + static visual overlap checks, deterministic 60 fps browser capture with auto-zoom cursor, procedural stereo SFX, and an anti-slop creative workflow (`kino-craft` + `kino-critic`).

**Choose HyperFrames when:**
- You are turning an existing web page, slide deck, or Figma HTML export directly into video.
- You want a **desktop Studio GUI** so a human can scrub and tweak a timeline by hand, or you need **CPU-only / AWS Lambda** rendering without a GPU.
