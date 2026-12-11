<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg" />
    <img alt="kino" src="assets/logo-light.svg" height="64" />
  </picture>
</p>

<p align="center">
  <strong>Open-source product demos, launch videos, and motion graphics for AI agents.</strong>
</p>

<p align="center">
  <a href="https://github.com/trogui/kino/releases"><img src="https://img.shields.io/github/v/release/trogui/kino?style=flat-square&color=FF2E1F&labelColor=0B0D12" alt="GitHub Release" /></a>
  <a href="https://www.npmjs.com/package/@trogui/kino"><img src="https://img.shields.io/npm/v/@trogui/kino?style=flat-square&color=232833&labelColor=0B0D12" alt="npm" /></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-232833?style=flat-square&labelColor=0B0D12" alt="License" /></a>
</p>

Give Claude Code, Codex, Cursor, or any MCP-compatible agent everything it needs to ship real videos locally on your GPU — **live 60 fps browser product demos with synced cursor & click zoom, Flexbox/Grid layout with `<5 ms` overlap checks, multi-shot transitions, and 172 procedural stereo sound effects with automatic ducking**.

No locked-in templates, no cloud render queues, no hosted-service restrictions. Dual-licensed under **MIT / Apache-2.0**.

## Made with `kino`

<table>
  <tr>
    <td width="50%">
      <a href="examples/product_demo/"><img src="assets/showcase/product-demo.png" alt="Live 60 fps product demo captured with Playwright and auto-zoomed in kino" /></a>
      <br />
      <strong>Live 60 fps product demo</strong> (<a href="examples/product_demo/"><code>examples/product_demo/</code></a>) — Playwright capture, <code>window_frame</code>, synced cursor, click zoom, Flexbox HUD, and procedural click/key SFX.
    </td>
    <td width="50%">
      <a href="examples/product_demo/"><img src="assets/showcase/product-demo-sheet.png" alt="9-frame storyboard contact sheet rendered in under a second" /></a>
      <br />
      <strong>Sub-second storyboard sheet</strong> — 9-frame multi-shot arc (dark hook → daylight live app → metric payoff) validated with 0 warnings before exporting 1080p60 MP4 in 3.9 s.
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="examples/showcase/02_analog_print_data.kino.json"><img src="assets/showcase/analog-data.jpg" alt="Editorial risograph data animation built with kino" /></a>
      <br />
      <strong>Editorial data &amp; print</strong> (<a href="examples/showcase/02_analog_print_data.kino.json"><code>02_analog_print_data</code></a>) — Flexbox layout, Fraunces &amp; Geist typography, stepped cadence, and tactile print grain.
    </td>
    <td width="50%">
      <a href="examples/showcase/05_tactile_shader_glass.kino.json"><img src="assets/showcase/tactile-glass.jpg" alt="Tactile GPU shader glass composition built with kino" /></a>
      <br />
      <strong>Custom GPU shaders &amp; glass</strong> (<a href="examples/showcase/05_tactile_shader_glass.kino.json"><code>05_tactile_shader_glass</code></a>) — procedural Slang backdrop refracted live through <code>taffy</code>-positioned optical cards.
    </td>
  </tr>
</table>

## Get started with an AI agent

Paste this into **Claude Code**, **Codex**, **Cursor**, or **T3 Code** (after adding the MCP server below):

```text
Use the kino MCP server (`npx -y @trogui/kino mcp`) and read `skill://kino-craft/SKILL.md`.
Capture a live 60 fps product demo of [your URL or local .html file] with `kino capture`,
then build a 3-shot launch video: opening hook, live captured app inside a window frame
with synced cursor + click zoom, and closing metric cards laid out with Flexbox and
procedural stereo SFX. Run `kino check`, inspect a 9-frame contact sheet, fix any
warnings, and export the final 1080p60 MP4.
```

## What it can make

- **Live 60 fps product demos:** Record real browser flows (remote URLs, localhost, or local `.html` files) with Playwright (`kino capture`), frame footage in a `window_frame`, sync a cursor to real clicks with `click_sfx`/`key_sfx`, and auto-zoom the camera onto the action.
- **Flexbox/Grid motion graphics & 2.5D:** Multi-shot timelines, 11 transitions, `taffy` Flexbox/Grid layout, variable typography, path morphing, Lottie, 2.5D camera parallax, lightweight rasterized 3D (`mesh` + `render3d` + `pin3d` callouts), and custom Slang GPU shaders.
- **Audio, captions & 172 procedural SFX:** Mix music and voiceover with automatic ducking and loudness normalization (`-14 LUFS`), render timed captions, or sculpt stereo procedural sound effects and 10 DSP synths without hunting for audio files.
- **Fast local iteration:** Layout, contrast, camera-crop, and overlap checks run in `<5 ms` on CPU; contact sheets render in `<1 s`; 1080p60 MP4 export runs locally on your GPU (70–200 fps on Apple Silicon via [ultrafast](https://github.com/ultrafastmov/ultrafast)).
- **Built-in creative direction:** Ships with a compact 5-tool MCP server and the embedded [`kino-craft`](skills/kino-craft/SKILL.md) + [`kino-critic`](skills/kino-critic/SKILL.md) skills (concepting, style frames, `kino slop` / `--rhythm` analysis, Brand Kit series mode, and visual critique).

## Where `kino` fits

Different agent-video engines optimize for different jobs ([full honest comparison in `docs/comparisons.md`](docs/comparisons.md)):

| Tool | Best for | 2D layout & checks | Live browser capture | Procedural audio/SFX | 3D / VFX | License |
| --- | --- | --- | --- | --- | --- | --- |
| **`kino`** | **Product demos, launch videos, 2D/2.5D motion graphics** | **Flexbox/Grid + overlap/crop checks** | **Built-in 60 fps Playwright + synced cursor/zoom** | **172 stereo SFX + 10 synths + ducking** | 2.5D + light `render3d`/shaders | **MIT / Apache-2.0** |
| **`vork`** | Ray-traced 3D, VFX, physics sims, low-level 2D canvas | Manual coords/SVG (`vork ask` reads bounds) | None | External files + linear gain | **Full path-tracing & sims** | Source-available preview (no hosted services) |
| **Remotion** | Reusing existing React / Tailwind components; CPU/Lambda | Browser CSS | DIY | External files | Three.js in Chrome | Paid company license (>3 people) |
| **HyperFrames** | Filming web pages/decks, human Studio timeline, CPU/Lambda | Browser CSS | HTML page capture | External files | Three.js in Chrome | Apache-2.0 (+ paid Studio Pro) |

> **Combining tools:** Need photoreal ray-traced 3D or physics VFX? Render a plate in [`vork`](https://vork.world/) or Blender and drop the `.mp4`/`.mov` into a `kino` multi-shot scene alongside Flexbox typography, live product capture, transitions, captions, and mixed stereo audio.

## Install

Register `kino` as an MCP server. `@trogui/kino` automatically downloads the verified native binary on first run, exposes the `kino-craft` skill as MCP resources, and fetches `ultrafast` on first render — no separate install needed.

**Claude Code:**

```sh
claude mcp add kino -- npx -y @trogui/kino mcp
```

**Codex:**

```sh
codex mcp add kino -- npx -y @trogui/kino mcp
```

**Cursor, Claude Desktop, VS Code, or T3 Code:**

```json
{
  "mcpServers": {
    "kino": {
      "command": "npx",
      "args": ["-y", "@trogui/kino", "mcp"]
    }
  }
}
```

**Plugin bundles (MCP + native skill together) or optional CLI:**

| Client / Use | Command |
| --- | --- |
| **Claude Code plugin** | `claude plugin marketplace add trogui/kino && claude plugin install kino@kino` |
| **Antigravity CLI** | `agy plugin install https://github.com/trogui/kino` |
| **Gemini CLI** | `gemini extensions install https://github.com/trogui/kino` |
| **Skill only (Agent Skills)** | `npx skills add trogui/kino` |
| **Standalone CLI (no MCP)** | `npm i -g @trogui/kino` |

<details>
<summary>Try the examples, manual binary download, build from source, and CLI reference</summary>

### Try the live product demo example

```sh
kino doctor --install
kino capture examples/product_demo/capture.json
kino check examples/product_demo/demo.kino.json
kino sheet examples/product_demo/demo.kino.json --frames 9 -o demo_sheet.png
kino render examples/product_demo/demo.kino.json -o product_demo.mp4
```

### Download a binary (no Node/npm required)

Grab the archive for your OS from [GitHub Releases](https://github.com/trogui/kino/releases) (`aarch64-apple-darwin.tar.gz`, `x86_64-unknown-linux-gnu.tar.gz`, or `x86_64-pc-windows-msvc.zip`). Each archive includes the `kino` binary, `skills/`, and `examples/`. Point any MCP client directly at `"command": "/path/to/kino", "args": ["mcp"]`.

### Build from source

Requires a Rust toolchain:

```sh
cargo build --release
```

### Common CLI commands

```sh
kino doctor --install                       # check GPU setup & fetch ultrafast
kino capture examples/product_demo/capture.json  # live 60 fps Playwright capture (http/https/file/local HTML)
kino check examples/hello_motion.kino.json  # validate schema, layout, contrast & overlaps
kino sheet examples/hello_motion.kino.json --frames 9 -o sheet.png
kino frame examples/hello_motion.kino.json --at 1.5s -o frame.png
kino render examples/hello_motion.kino.json -o hello.mp4
kino schema [topic]                         # compact schema docs (nodes, shots, capture, gpu:render3d, ...)
kino sfx --list                             # list all 172 built-in stereo SFX presets grouped by use
kino fonts                                  # list bundled fonts
kino mcp                                    # start stdio MCP server
```

</details>

## Benchmarks (agent A/B tests)

Across paired blind A/B tests running the same AI agent (`Claude Opus 5.5` / `Sonnet 5.5`) and identical creative briefs **with `kino`** vs **without `kino`** (where the agent builds its own Playwright, WebGL2, Python/PyCairo, and FFmpeg pipeline from scratch):

| Metric (1080p60 product demos & teasers) | With `kino` (`v0.9–v0.1.0`) | Without `kino` | Difference |
| --- | ---: | ---: | --- |
| **End-to-end agent time** | **14.9 min** (`11.0 min` in `v0.1.0`) | 25.4 min (`20.7 min`) | **1.7×–1.9× faster** (`-42%` to `-47%`) |
| **1080p60 MP4 render** | **5–19 s** (`7.4 s` incremental) | 31–258 s | **8.8× faster** (median) |
| **Output MP4 size** | **6.4 MB** | 21.5 MB | **3.4× smaller** |
| **Custom render/capture code** | **0 lines** (JSON scene) | 423–1,240 lines | Nothing to debug or maintain |
| **Blind quality verdict** | **3/3 tied or won** | — | Same or cleaner output, less AI-slop copy |

- **Fast iteration:** In a measured 4-edit iteration round (`10 s`, 600 frames), `kino` finished **1.7× faster** (`42.7 s` vs `73.4 s`) with **-32% output tokens** and a **4× shorter** source file (`137` lines of JSON vs `546` lines of Python).
- **3D trade-off:** In an earlier 3D SDF raymarching test, rasterized Three.js was `2.2×` faster (`-23%` end-to-end across all 8 tests; `-33%` across the 7 non-raymarch tests). For lightweight 3D in `kino`, use rasterized `render3d` + `mesh` + `pin3d` (`5.0 s` / `73 fps` for a 6 s 1080p60 beveled hero reveal vs `49.2 s` for SDF `raymarch`); for ray-traced photoreal 3D/VFX, render in Blender or `vork` and composite in `kino`.

## Requirements

Scene validation and layout checks work on any machine; GPU rendering requires one of:

| Platform | GPU rendering | Notes |
| --- | --- | --- |
| **macOS Apple Silicon (`arm64`, M1+)** | Full support | Metal + VideoToolbox. `ultrafast` downloads automatically on first render. |
| **Linux (`x86_64` + Vulkan GPU)** | Full support | Vulkan + NVENC. Requires Vulkan drivers and `ffmpeg`. |
| **Windows (`x86_64` + Vulkan GPU)** | Experimental | Native `kino.exe` (Vulkan 1.3). NVIDIA GPUs encode with NVENC; Intel and AMD GPUs encode on the CPU (`libx264`), which is slower. `ultrafast.exe`, Slang, and `ffmpeg.exe` auto-download. Use native Windows rather than WSL2, which does not expose NVIDIA Vulkan drivers. |
| **Intel Macs, Linux/Windows `arm64`, GPU-less servers/CI** | Not supported | Validation and inspection work, but rendering requires a supported GPU. |

`ffmpeg` (on macOS) and Node/Playwright are only needed for browser recording (`kino capture`). If setup or rendering fails, ask your agent to run `kino_utils` (`action: "info"`) or run `kino doctor --json` and follow [`troubleshooting.md`](skills/kino-craft/reference/troubleshooting.md).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
