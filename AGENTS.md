# kino — Agent Maintainer Guide

`kino` is a local, GPU-accelerated motion graphics and video engine (`kino-core` + `kino-backend-ultrafast` + `kino-cli`) built for AI agents.

## Where Code Lives

- `crates/kino-core/` — Scene JSON schema, `resolve_scene` / `expand` (shots, markers, vars, defs, transitions), Flexbox/Grid layout (`layout.rs`), validation (`check.rs`, `geometry_check.rs`, `sound_check.rs`), rhythm/slop analysis, procedural SFX, and topic-filtered schema docs (`fmt.rs`). Pure Rust, no GPU required.
- `crates/kino-backend-ultrafast/` — Compiles resolved scenes to `ultrafast` graphs (`compile.rs`), discovers/auto-fetches `ultrafast` + Windows `ffmpeg` with SHA-256 verification (`runner.rs`), and executes `frame`, `sheet`, `render`, and `beats`.
- `crates/kino-cli/` — CLI entrypoint + `kino doctor` (`main.rs`), stdio MCP server + embedded `kino-craft` resources (`mcp.rs`), Playwright capture runner (`capture.rs`), and visual comparison/rhythm helpers (`compare.rs`, `visual.rs`).
- `skills/kino-craft/` & `skills/kino-critic/` — Creative direction, brand-kit series mode, and self-debugging playbook (`skills/kino-craft/reference/troubleshooting.md`).
- `npm/` — Zero-dependency `@trogui/kino` wrapper that downloads and verifies release binaries.
- `.github/workflows/` — Cross-platform CI (`ci.yml`) and release matrix including Windows `ultrafast.exe` cross-build (`release.yml`).

## Key Invariants (Don't Break These)

1. **Compact but self-explanatory MCP tool surface:** `mcp.rs` has a unit test enforcing `<= 5` tools and `tools/list` JSON `<= 5000` bytes. Every tool says what it is for, and every parameter whose name is not enough has a description. Add capabilities as actions/topics or embedded skill resources rather than adding new top-level tools.
2. **Embedded skill sync:** `crates/kino-cli/src/mcp.rs` embeds `skills/kino-craft/` via `SKILL_RESOURCES` (`include_str!`). Whenever you add or rename a file under `skills/kino-craft/`, update `SKILL_RESOURCES` so MCP-only clients (like Claude Desktop) receive it.
   `skills/kino-critic/SKILL.md` is embedded too, because Phase 4 needs it.
3. **Domain-agnostic engine:** Keep brand tokens, palettes, and creative defaults outside the Rust crates and outside `kino-craft` ("process in the skill, values outside it").
4. **Honest platform contract:** Keep `check_platform_support()` in `runner.rs`, `npm/bin/kino.js`, `README.md`, and `skills/kino-craft/reference/troubleshooting.md` in sync whenever supported OS/arch targets change.
5. **Version alignment:** Bump `Cargo.toml` workspace version, `npm/package.json`, `server.json`, `.claude-plugin/*.json`, `plugin.json`, and `gemini-extension.json` together before tagging `vX.Y.Z`.

6. **Schema topics explain meaning:** `kino schema <topic>` prints a short notation from the Rust types plus the notes in `crates/kino-core/src/schema_guide.rs`. When you add a field whose unit, origin or default is not obvious, add a note. The scenes in `crates/kino-core/src/guide/` are what agents copy, and a test keeps them free of warnings.
7. **`ok: true` means it renders:** if a scene passes `kino check` and the render fails or silently falls back, that is a bug in the check.

## Fast Verification & Self-Debugging

- **Fast local suite (no GPU needed):**
  ```sh
  cargo test
  ```
- **Inspect lowered backend graph:**
  ```sh
  cargo run -- compile examples/hello_motion.kino.json -o /tmp/uf.json
  ```
- **Check environment & GPU backend:**
  ```sh
  cargo run -- doctor --json
  ```
- **Smoke-test MCP stdio locally:**
  ```sh
  printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\n{"jsonrpc":"2.0","id":2,"method":"resources/list","params":{}}\n' | cargo run -q -- mcp
  ```
- **End-user / runtime troubleshooting:** See `skills/kino-craft/reference/troubleshooting.md`.
