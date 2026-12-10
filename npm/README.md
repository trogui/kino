# @trogui/kino

Open-source live 60 fps product demos, launch videos, and 2D/2.5D motion graphics for AI agents (CLI + MCP server, MIT / Apache-2.0).

Give Claude Code, Codex, Cursor, or any MCP-compatible agent the tools to record real browser demos with Playwright, lay out typography and cards with Flexbox/Grid, mix 56 procedural stereo sound effects with auto-ducking, and export 1080p60 MP4s locally on your GPU — no cloud render queue, no hosted-service restrictions.

## Requirements

`kino` renders frames and video on a local GPU (no CPU renderer yet):

- **macOS Apple Silicon (`arm64`, M1+):** Full support (Metal + VideoToolbox). `ffmpeg` and Node/Playwright are only needed for browser capture (`kino capture`).
- **Linux (`x86_64` + Vulkan GPU):** Full support (Vulkan + NVENC). Requires Vulkan drivers and `ffmpeg`.
- **Windows (`x86_64` + Vulkan GPU):** Experimental native support (`kino.exe` + `ultrafast.exe`, Vulkan 1.3). NVIDIA GPUs encode with NVENC; Intel and AMD GPUs encode on the CPU (`libx264`), which is slower. Use native Windows rather than WSL2.
- **Intel Macs, Linux/Windows `arm64`, GPU-less servers/CI:** Validation works, but GPU rendering is not supported yet.

## MCP Quickstart

Add `kino` to Claude Code or Codex:

```sh
claude mcp add kino -- npx -y @trogui/kino mcp
codex mcp add kino -- npx -y @trogui/kino mcp
```

Or add it to Cursor, Claude Desktop, or VS Code:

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

On first run, `@trogui/kino` downloads the SHA-256-verified native binary from [GitHub Releases](https://github.com/trogui/kino/releases). It bundles the `kino-craft` skill as MCP resources (`skill://kino-craft/SKILL.md`) and automatically downloads `ultrafast` on first render.

## CLI

```sh
npx -y @trogui/kino doctor --install
npx -y @trogui/kino check scene.kino.json
npx -y @trogui/kino sheet scene.kino.json --frames 9 -o sheet.png
npx -y @trogui/kino render scene.kino.json -o out.mp4
```

See the full documentation at [github.com/trogui/kino](https://github.com/trogui/kino).
