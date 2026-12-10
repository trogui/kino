# @trogui/kino

Headless motion and video engine and MCP server for AI agents.

## MCP Quickstart

Add `kino` to any MCP client (Claude Code, Codex, Cursor, Claude Desktop, VS Code):

```sh
claude mcp add kino -- npx -y @trogui/kino mcp
codex mcp add kino -- npx -y @trogui/kino mcp
```

Or in JSON config:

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

The first run downloads the native `kino` binary from [github.com/trogui/kino/releases](https://github.com/trogui/kino/releases) with SHA-256 verification. `kino` also bundles the `kino-craft` skill as MCP resources (`skill://kino-craft/SKILL.md`) and auto-downloads `ultrafast` on first render if not already on your `PATH`.

## CLI

```sh
npx -y @trogui/kino doctor
npx -y @trogui/kino schema
npx -y @trogui/kino check scene.kino.json
npx -y @trogui/kino render scene.kino.json -o out.mp4
```
