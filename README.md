# kino

Headless, high-performance motion and video engine built for AI agents.

## Core principles

1. **Domain-agnostic:** not locked to fixed templates, SaaS promos, or corporate slides. Brand kits, lenses, and craft packs live above the engine (`skills/`), never as hard constraints inside it.
2. **Turbo performant:** sub-5ms IR validation and layout inspection, sub-second contact sheets, and 100–200 fps zero-readback GPU rendering on Apple Silicon.
3. **Full creative freedom:** composable primitives for vector paths, variable typography, `taffy` Flexbox/Grid layout, images, embedded video footage, declarative masks, blend modes, effects, GPU shaders, cameras, curves (`whip`, `snappy`, `heavy_settle`, `spring`, `on_twos`/`steps`), and audio tracks.
4. **Agent-first ergonomics:** deterministic JSON scene graph, compact 5-tool MCP server (<400 schema tokens), semantic diffing, rhythm monotony analysis (`inspect --rhythm`), and multi-frame style comparison (`compare`).

## Architecture (2 layers)

- **Layer 1 — Engine, CLI & MCP (`crates/kino-core`, `crates/kino-backend-ultrafast`, `crates/kino-cli`):** pure Rust IR, `taffy` layout, `@marker` timing, `defs`/`use`/`repeat` expansion, static + temporal checks, rhythm metrics, and pluggable render backends (GPU via `ultrafast` today; CPU fallback planned on the same `Backend` trait).
- **Layer 2 — Agent Craft Pack (`skills/kino-craft/`):** composable direction lenses (`swiss-editorial`, `analog-print`, `technical-brutalist`, `essay-atmospheric`, `tactile-elastic`) and anti-slop 3-phase production workflow.

## Quickstart

```sh
cargo build --release
./target/release/kino info
./target/release/kino check examples/hello_motion.kino.json
./target/release/kino inspect examples/hello_motion.kino.json --rhythm
./target/release/kino sheet examples/hello_motion.kino.json --frames 9 -o out/sheet.png
./target/release/kino render examples/hello_motion.kino.json -o out/hello.mp4
```
