<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg" />
    <img alt="kino" src="assets/logo-light.svg" height="64" />
  </picture>
</p>

<p align="center">
  <strong>A local, GPU-accelerated motion graphics and video engine built for AI agents.</strong>
</p>

<p align="center">
  <a href="https://github.com/trogui/kino/releases"><img src="https://img.shields.io/github/v/release/trogui/kino?style=flat-square&color=FF2E1F&labelColor=0B0D12" alt="GitHub Release" /></a>
  <a href="https://www.npmjs.com/package/@trogui/kino"><img src="https://img.shields.io/npm/v/@trogui/kino?style=flat-square&color=232833&labelColor=0B0D12" alt="npm" /></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-232833?style=flat-square&labelColor=0B0D12" alt="License" /></a>
</p>

Give Claude Code, Codex, Cursor, or any MCP-compatible agent the tools to create real videos — product demos, launch teasers, title sequences, data explainers, and motion graphics — instead of choppy screen recordings or generic slides.

You describe the video you want. The agent writes a JSON scene, checks layout and timing in milliseconds, inspects preview frames rendered on your GPU, and exports a finished MP4. No locked-in templates, no cloud render queues.

## What it can make

- **Motion graphics & multi-shot video:** Scenes, transitions, persistent overlays, Flexbox/Grid layout, variable typography, vector paths, 2.5D camera moves, and custom GPU shaders.
- **Live 60 fps product demos:** Record real browser interactions with Playwright (`kino capture`), frame the footage in a clean window, animate a cursor synced to real clicks, and auto-zoom the camera onto the action.
- **Audio, captions & built-in sound effects:** Mix music and voiceover with automatic ducking and loudness normalization, render timed captions, or trigger procedural sound effects (clicks, whooshes, pops, risers) without hunting for audio files.
- **Fast local iteration:** Layout and visual overlap checks run in under 5 ms with no GPU; contact sheets render in under a second; 1080p60 MP4 export runs locally on your GPU (100–200 fps on Apple Silicon via [ultrafast](https://github.com/ultrafastmov/ultrafast)).
- **Creative direction above the engine:** Ships with a compact 5-tool MCP server and an optional craft skill (`skills/kino-craft/`) that guides agents through concepting, style frames, pacing checks, and clean-context visual critique so videos don't all look the same.

## Benchmarks (agent A/B tests)

Across paired blind A/B tests running the same AI agent (`Claude Opus 5.5` / `Sonnet 5.5`) and identical creative briefs **with `kino`** vs **without `kino`** (where the agent builds its own Playwright, WebGL2, Python/PyCairo, and FFmpeg pipeline from scratch):

| Metric (1080p60 product demos & teasers) | With `kino` (`v0.9–v0.1.0`) | Without `kino` | Difference |
| --- | ---: | ---: | --- |
| **End-to-end agent time** | **14.9 min** (`11.0 min` in `v0.1.0`) | 25.4 min (`20.7 min`) | **1.7×–1.9× faster** (`-42%` to `-47%`) |
| **1080p60 MP4 render** | **5–19 s** (`7.4 s` incremental) | 31–258 s | **8.8× faster** (median) |
| **Output MP4 size** | **6.4 MB** | 21.5 MB | **3.4× smaller** |
| **Custom render/capture code** | **0 lines** (JSON scene) | 423–1,240 lines | Nothing to debug or maintain |
| **Blind quality verdict** | **3/3 tied or won** | — | Same or cleaner output, less AI-slop copy |

- **Fast iteration:** In a measured 4-edit iteration round (`10 s`, 600 frames), `kino` finished **1.7× faster** (`42.7 s` vs `73.4 s`) with **-32% output tokens** and a **4× shorter** source file (`137` lines of JSON vs `546` lines of Python). Contact sheets render in `<1 s`.
- **Full 8-test history & honest limit:** Including earlier pre-capture builds and a pure 3D raymarching test (where rasterized Three.js was `2.2×` faster than 3D Slang raymarching), `kino` still averaged `-23%` end-to-end time (`-33%` across the 7 non-3D-raymarch tests). Use `kino` for 2D/2.5D motion graphics, product demos, and multi-video batches — not heavy 3D scene rendering.

## Requirements

`kino` renders frames and video on your local GPU (there is no CPU renderer yet). Scene validation and layout checks work on any machine; rendering requires one of the platforms below:

| Platform | GPU rendering | Notes |
| --- | --- | --- |
| **macOS Apple Silicon (`arm64`, M1+)** | Full support | Metal + VideoToolbox. `ultrafast` downloads automatically on first render. |
| **Linux (`x86_64` + Vulkan GPU)** | Full support | Vulkan + NVENC. Requires Vulkan drivers and `ffmpeg`. |
| **Windows (`x86_64` + Vulkan GPU)** | Experimental | Native `kino.exe` (Vulkan + NVENC). `ultrafast.exe`, Slang, and `ffmpeg.exe` auto-download. Use native Windows rather than WSL2, which does not expose NVIDIA Vulkan drivers. |
| **Intel Macs, Linux/Windows `arm64`, GPU-less servers/CI** | Not supported | Validation and inspection work, but rendering requires a supported GPU. |

`ffmpeg` (on macOS) and Node/Playwright are only needed if you record browser demos with `kino capture`. Run `kino doctor` anytime to check your setup.

## Install

### Use with an AI agent (recommended)

Add `kino` as an MCP server — `@trogui/kino` downloads the verified native binary on first run, includes the `kino-craft` skill as MCP resources, and fetches `ultrafast` automatically on first render.

**Claude Code:**

```sh
claude mcp add kino -- npx -y @trogui/kino mcp
```

**Codex:**

```sh
codex mcp add kino -- npx -y @trogui/kino mcp
```

**Cursor, Claude Desktop, or VS Code:**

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

### Plugin bundles (MCP + Craft Skill together)

| Client | Command |
| --- | --- |
| **Claude Code** | `claude plugin marketplace add trogui/kino && claude plugin install kino@kino` |
| **Antigravity CLI** | `agy plugin install https://github.com/trogui/kino` |
| **Gemini CLI** | `gemini extensions install https://github.com/trogui/kino` |
| **Skill only (Agent Skills)** | `npx skills add trogui/kino` |

### Download a binary (no Node/npm required)

Grab the archive for your OS from [GitHub Releases](https://github.com/trogui/kino/releases):

- **macOS Apple Silicon:** `kino-<version>-aarch64-apple-darwin.tar.gz`
- **Linux `x86_64`:** `kino-<version>-x86_64-unknown-linux-gnu.tar.gz`
- **Windows `x86_64`:** `kino-<version>-x86_64-pc-windows-msvc.zip`

Each archive includes the `kino` binary, `skills/`, and `examples/`. On Windows PowerShell:

```powershell
.\kino.exe doctor --install
.\kino.exe check examples\hello_motion.kino.json
.\kino.exe render examples\hello_motion.kino.json -o hello.mp4
```

You can also point any MCP client directly at the binary (`"command": "/path/to/kino", "args": ["mcp"]`) if you prefer not to use `npx`.

### Build from source

Requires a Rust toolchain:

```sh
cargo build --release
```

The binary is written to `./target/release/kino` (`kino.exe` on Windows).

## Try it in 30 seconds

Using the bundled sample scene (`examples/hello_motion.kino.json`):

```sh
kino doctor --install
kino check examples/hello_motion.kino.json
kino sheet examples/hello_motion.kino.json --frames 9 -o sheet.png
kino render examples/hello_motion.kino.json -o hello.mp4
```

1. `doctor --install` checks your GPU environment and downloads `ultrafast` (with SHA-256 verification).
2. `check` validates schema, timing, contrast flashes, and visual overlaps without touching the GPU.
3. `sheet` renders a 9-frame storyboard PNG so you (or your agent) can inspect pacing at a glance.
4. `render` exports the final 1080p60 MP4.

Five more full scenes live in [`examples/showcase/`](examples/showcase/).

## Useful CLI commands

| Command | What it does |
| --- | --- |
| `kino doctor` | Check OS/GPU support, `ultrafast`, `ffmpeg`, Node, and Playwright (`--install` pre-fetches render deps). |
| `kino check <scene>` | Validate JSON schema, assets, timing, layout, and visual overlaps. |
| `kino inspect <scene>` | Inspect resolved layout boxes (`--at 1.5s`), motion pacing (`--rhythm`), or pixel activity (`--visual`). |
| `kino frame <scene> --at 1.5s -o out.png` | Render a single preview frame (accepts `1.5s`, `800ms`, or `@marker + 0.2s`). |
| `kino sheet <scene> -o sheet.png` | Render a contact sheet across evenly spaced frames (`--frames 9`) or specific beats (`--at @intro,@hero`). |
| `kino compare a.json b.json -o cmp.png` | Render style frames side by side to pick a direction. |
| `kino capture <spec> -o captures/` | Record live 60 fps browser demos and interaction events with Playwright. |
| `kino render <scene> -o out.mp4` | Export final MP4, MOV, or WebM video with mixed audio. |
| `kino schema [topic]` | Print compact scene schema docs for a specific topic (`shots`, `camera`, `audio`, `capture`, etc.). |
| `kino fonts` | List the 5 bundled open-source fonts (Geist, Geist Mono, Fraunces, Instrument Serif, Unbounded). Custom `.ttf`/`.otf` paths also work. |
| `kino sfx --list` | List built-in procedural sound effect presets. |
| `kino mcp` | Start the stdio MCP server (`kino_check`, `kino_inspect`, `kino_preview`, `kino_render`, `kino_utils`). |

## Troubleshooting & self-debugging

If installation, GPU rendering, or browser capture fails, let your AI agent diagnose it directly:

- **In MCP clients (Claude Desktop, Cursor, Claude Code, Codex):** ask the agent to run `kino_utils` (`action: "info"`) and follow the embedded [`troubleshooting.md`](skills/kino-craft/reference/troubleshooting.md) playbook (`skill://kino-craft/reference/troubleshooting.md`).
- **In a terminal:** run `kino doctor --json` and follow [`skills/kino-craft/reference/troubleshooting.md`](skills/kino-craft/reference/troubleshooting.md) to isolate OS/GPU, scene, or backend issues and collect a clean bug report.

## Repository overview

- **`crates/`** — The Rust workspace: scene graph, Flexbox/Grid layout, validation, and pacing analysis (`kino-core`), GPU render backend (`kino-backend-ultrafast`), and CLI + MCP server (`kino-cli`).
- **`skills/`** — Optional agent direction skills that sit above the engine: [`kino-craft`](skills/kino-craft/SKILL.md) (5-phase workflow, relational lenses, [`brand-kit.md`](skills/kino-craft/reference/brand-kit.md) for consistent multi-video series, and [`troubleshooting.md`](skills/kino-craft/reference/troubleshooting.md)) and [`kino-critic`](skills/kino-critic/SKILL.md) (clean-context visual critique).
- **`examples/`** — `hello_motion.kino.json` and 5 showcase scenes in `examples/showcase/`.
- **`npm/`** — The `@trogui/kino` wrapper that fetches and runs the verified native binary.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
