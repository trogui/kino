# kino

Headless, high-performance motion and video engine built for AI agents.

## Core principles

1. **Domain-agnostic:** not locked to fixed templates, SaaS promos, or corporate slides. Brand kits, lenses, and craft packs live above the engine (`skills/`), never as hard constraints inside it.
2. **Turbo performant:** sub-5ms IR validation and layout inspection, sub-second contact sheets, and 100–200 fps zero-readback GPU rendering on Apple Silicon.
3. **Full creative freedom:** composable primitives for multi-shot editing (`shots` + transitions + `hud`), vector paths, variable typography, `taffy` Flexbox/Grid layout, live 60 fps browser capture (`kino capture`), `camera.follow` / `camera.frame`, `window_frame`, `captions`, `mix` audio buses/ducking/loudness, built-in procedural SFX (`kino sfx`), GPU shaders, and physics curves (`whip`, `snappy`, `heavy_settle`, `spring`, `on_twos`/`steps`).
4. **Agent-first ergonomics:** deterministic JSON scene graph with pointer/line diagnostics, topic-filtered schema (`kino schema <topic>`), visual geometry checks (`kino check`), compact 5-tool MCP server (`tools/list` < 2 KB, under 500 tokens), semantic diffing, rhythm monotony analysis (`inspect --rhythm`, `inspect --visual`), and multi-frame style comparison (`compare`).

## Architecture (2 layers)

- **Layer 1 — Engine, CLI & MCP (`crates/kino-core`, `crates/kino-backend-ultrafast`, `crates/kino-cli`):** pure Rust IR, `taffy` layout, `@marker` timing, `defs`/`use`/`repeat` expansion, static + temporal checks, rhythm metrics, and pluggable render backends (GPU via `ultrafast` today; CPU fallback planned on the same `Backend` trait).
- **Layer 2 — Agent Craft Pack (`skills/kino-craft/`):** composable direction lenses (`swiss-editorial`, `analog-print`, `technical-brutalist`, `essay-atmospheric`, `tactile-elastic`) and anti-slop 3-phase production workflow.

## Supported Platforms & Requirements

`kino` renders frames and video on a local GPU via `ultrafast` (no CPU render backend yet). Static checks (`kino check`, `kino inspect`, `kino schema`) work without a GPU, while `frame`, `sheet`, `compare`, `loop`, and `render` require a supported GPU:

| Platform | GPU rendering | Requirements |
|---|---|---|
| **macOS Apple Silicon (`arm64`, M1+)** | Full support (Metal + VideoToolbox) | `ultrafast` (auto-downloaded on first render). `ffmpeg` and Node/Playwright only if using `kino capture`. |
| **Linux `x86_64` with Vulkan GPU** | Full support (Vulkan + NVENC) | Vulkan GPU driver + `ffmpeg` (**required** for video export); Node/Playwright only for `kino capture`. |
| **Windows `x86_64` with Vulkan GPU** | Experimental (native `kino.exe`, Vulkan + NVENC) | Vulkan GPU driver (`ultrafast.exe`, Slang, and `ffmpeg.exe` auto-download on first render). *Note: WSL2 does not expose NVIDIA Vulkan drivers and falls back to CPU — run native Windows `kino.exe` for GPU.* |
| **macOS Intel (`x86_64`), Linux `arm64`, Windows `arm64`, GPU-less VPS/CI** | Not supported | GPU required (no CPU backend yet). Only static validation/inspection works without rendering. |

Run `kino doctor` (or `kino doctor --install`) to inspect your OS/architecture, GPU backend, `ffmpeg`, `node`, and Playwright status.

## Install (MCP + Skill + CLI)

### Direct download from GitHub Releases (no npm required — works on Windows, macOS, Linux)

Download the archive for your platform from [Releases](https://github.com/trogui/kino/releases):

- **Windows (`x86_64`):** `kino-0.1.0-x86_64-pc-windows-msvc.zip`
  ```powershell
  .\kino.exe doctor --install
  .\kino.exe check examples\hello_motion.kino.json
  .\kino.exe render examples\hello_motion.kino.json -o out.mp4
  ```
  Or connect `kino.exe mcp` directly in Claude Code / Cursor / Codex:
  ```json
  { "mcpServers": { "kino": { "command": "C:\\path\\to\\kino.exe", "args": ["mcp"] } } }
  ```
- **macOS Apple Silicon (`arm64`):** `kino-0.1.0-aarch64-apple-darwin.tar.gz`
- **Linux (`x86_64`):** `kino-0.1.0-x86_64-unknown-linux-gnu.tar.gz`

### MCP server via `npx` (includes embedded `kino-craft` skill via MCP resources)

```sh
claude mcp add kino -- npx -y @trogui/kino mcp
codex mcp add kino -- npx -y @trogui/kino mcp
```

Or add to Cursor, Claude Desktop, or VS Code MCP config:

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

### Plugin bundles (installs `skills/kino-craft` + `kino mcp` together)

```sh
claude plugin marketplace add trogui/kino && claude plugin install kino@kino   # Claude Code
agy plugin install https://github.com/trogui/kino                              # Antigravity CLI
gemini extensions install https://github.com/trogui/kino                       # Gemini CLI
npx skills add trogui/kino                                                     # Skill only (Agent Skills)
```

`kino` automatically downloads and SHA-256 verifies `ultrafast` (`0.3.0`) on first render if not already on your `PATH`. Run `kino doctor` (or `kino doctor --install`) to inspect or pre-fetch local dependencies.

## Quickstart (from source)

```sh
cargo build --release
./target/release/kino doctor
./target/release/kino info
./target/release/kino fonts
./target/release/kino schema
./target/release/kino schema capture
./target/release/kino schema pointer
./target/release/kino check examples/hello_motion.kino.json
./target/release/kino inspect examples/hello_motion.kino.json --rhythm
./target/release/kino sheet examples/hello_motion.kino.json --frames 9 -o out/sheet.png
./target/release/kino render examples/hello_motion.kino.json -o out/hello.mp4
./target/release/kino sfx --list
./target/release/kino capture spec.json -o captures/
```

Times accept `1.5`, `1.5s`, `800ms`, `@marker` and `@marker + 0.2s`. Pick exact beats for a sheet with `kino sheet scene.kino.json --at @intro,@hero --cols 3 -o beats.png`.

## Bundled fonts

`kino fonts` (or MCP `kino_utils {"action":"fonts"}`) lists the faces that ship with ultrafast:

| id | family | class |
|---|---|---|
| `ultrafast:display` | Fraunces | serif (display) |
| `ultrafast:serif` | Instrument Serif | serif (condensed, 400 only) |
| `ultrafast:sans` | Geist | sans (default) |
| `ultrafast:wide` | Unbounded | wide sans |
| `ultrafast:mono` | Geist Mono | mono |

## Concise scenes

Keep scenes at roughly 150–260 lines:

- `"vars": { "accent": "#E63218" }` at the scene root, used as `"{{accent}}"` anywhere: one line changes the palette.
- `"@in"` / `"@out"` in keyframes refer to the node's own window, so a `def` animates correctly under `repeat` + `stagger` or `use` + `time_offset`.
- `"scale": [sx, sy]` for 2D squash, stretch and bar growth.

See `skills/kino-craft/SKILL.md` for the full craft workflow.
