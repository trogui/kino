# Reference: Self-Debugging & Triage Playbook

Use this playbook whenever `kino` setup, MCP tools, browser capture, frame preview, or video export fails. Diagnose from evidence before changing files or guessing.

## 1. Read Machine Facts First

Collect the structured environment report before doing anything else:

- **Via MCP (works even without shell access):** call `kino_utils` with `{"action": "info"}`.
- **Via CLI:** run `kino doctor --json` (or `kino doctor --install` if `ultrafast` is missing).

Check these fields immediately:
- `kino.version`, `kino.cache_dir`
- `platform.os`, `platform.arch`, `platform.supported`, `platform.note`
- `ultrafast.available`, `ultrafast.gpu`, `ultrafast.path`, `ultrafast.detail`
- `ffmpeg.available`, `ffmpeg.required`
- `node.available`, `playwright.available` (only needed for `kino capture`)

## 2. Check for a Newer Playbook (When Online)

If network access is available, check:

`https://raw.githubusercontent.com/trogui/kino/main/skills/kino-craft/reference/troubleshooting.md`

If it is newer than this embedded copy, follow the newer version (the user may be on an older release).

## 3. Isolate the Failing Layer (30-Second Binary Search)

Do not debug a 300-line scene when the GPU driver or cache is broken. Narrow the failure in order:

1. **Layer 1 — Environment & Backend:** Verify `ok: true` from `kino_utils {"action": "info"}` / `kino doctor --json`. If `platform.supported` is `false`, static tools (`kino_check`, `kino_inspect`, `schema`) work, but GPU rendering cannot run on this host.
2. **Layer 2 — Scene Validation & Layout:** Run `kino_check` on the scene. Fix every `error` before calling `kino_preview` or `kino_render`. For invisible or misplaced nodes, call `kino_inspect` at the failing timestamp (`at: "1.5s"`) to inspect resolved `box`, `opacity`, and active `shot`.
3. **Layer 3 — Preview vs. Export vs. Minimal Repro:**
   - If `kino_preview` (`frame`) succeeds but `kino_render` fails: suspect video encoding (`ffmpeg`, codec/NVENC, disk space, output path permissions, or audio mixing).
   - If `kino_preview` fails on a complex scene: test a minimal 10-line solid-rect scene (or `examples/hello_motion.kino.json`). If the minimal scene renders, bisect the failing node/effect/asset. If the minimal scene fails too, it is an environment/driver/backend issue.
   - On CLI, `kino compile scene.kino.json -o /tmp/uf.json` emits the lowered `ultrafast` graph so you can test `uf frame /tmp/uf.json` directly and see raw backend stderr.

## 4. Common Symptoms & Exact Fixes

| Symptom | Likely Cause | Fix |
|---|---|---|
| **`platform.supported: false`** | Intel Mac, Linux/Windows `arm64`, or GPU-less VM/CI | GPU render requires Apple Silicon macOS, Linux `x86_64` + Vulkan GPU, or native Windows `x86_64` + Vulkan GPU. |
| **Windows WSL2 has no GPU / software fallback** | WSL2 does not expose NVIDIA Vulkan drivers to Linux | Run native Windows `kino.exe` from PowerShell or Claude Desktop on Windows instead of WSL2. |
| **Windows `ultrafast.exe` fails or hangs on Vulkan** | Outdated GPU driver, missing Vulkan runtime, or wrong iGPU selected | Update NVIDIA/AMD/Intel GPU driver; verify `ultrafast.exe info` reports the discrete GPU. |
| **Slow export on a laptop without NVIDIA** | No NVENC: an integrated GPU draws the frames and `libx264` encodes them on the CPU | Expected. Iterate with `kino_preview`, use `--quality draft` or a smaller `--size`/`--fps` for test exports, and render the final once. |
| **`VK_KHR_push_descriptor is required` or a Vulkan 1.3 error** | GPU or driver is too old | Update the Intel/AMD/NVIDIA driver from the vendor. If the GPU has no Vulkan 1.3 driver, it cannot render. |
| **Windows Defender / SmartScreen blocks `kino.exe` or `ultrafast.exe`** | Release binaries are currently unsigned | Allow the cached binary under `%LOCALAPPDATA%\kino` (or unblock downloaded zip via `Unblock-File`). |
| **`ffmpeg` missing on Linux or Windows** | Linux/Windows video export pipes frames through `ffmpeg` (and Windows `clips` capture needs it) | Linux: install via system package manager (`apt`/`dnf`/`pacman`). Windows: re-run `kino doctor --install` (auto-fetches `ffmpeg.exe` beside `ultrafast.exe`) or run `winget install Gyan.FFmpeg`. |
| **SHA-256 mismatch or corrupt download** | Interrupted download, proxy tampering, or stale cache | Delete the cached backend directory (`ultrafast.cache_dir` from `doctor`) and retry `kino doctor --install`. Overrides: `KINO_UF_BIN`, `KINO_CACHE_DIR`, `KINO_NO_AUTO_FETCH=1`, `KINO_NO_AUTO_FFMPEG=1`. |
| **macOS Gatekeeper blocks downloaded binary** | Quarantine attribute on GitHub Release archive | Run `xattr -d com.apple.quarantine /path/to/kino` (npm `@trogui/kino` downloads directly without quarantine). |
| **Black or blank frame** | Node outside `in`/`out` window (remember shot-local `0..duration` clock), `opacity: 0`, missing `box` size, or missing relative asset (`svg`/`image`/`video`) | Run `kino_check` and `kino_inspect` at that timestamp; verify asset paths are relative to the scene file. |
| **Wrong font or missing glyphs (e.g. CJK)** | Unknown font ID or bundled Latin font used for CJK | Check `kino_utils {"action": "fonts"}` for bundled IDs (`ultrafast:sans/display/serif/wide/mono`); pass an explicit `.ttf`/`.otf`/`.ttc` path for custom or CJK fonts. |
| **`kino capture` fails** | Missing Node >= 18, Playwright, Chromium, or `ffmpeg` | Install Playwright & Chromium (`npm i -D playwright && npx playwright install chromium`); verify `mode: "step"` vs `"realtime"`, selector timeouts, and auth state. |
| **Audio silent or distorted** | Missing audio file, wrong `mix` bus gain, or clipping | Verify paths in `kino_check`; add top-level `mix` with `true_peak: -1`, plus `loudness: -14` only when the mix has continuous music or voice (a few effects alone become harsh at `-14`; omit it or use `-20..-22`). |
| **Multi-worker export crashes or produces corrupt/stale output** | Parallel worker teardown abort or stale incremental `*.parts` cache left next to the output path | Re-run with `--workers 1` (MCP: `"workers": "1"`), remove any stale `*.parts` directory beside the output file (or omit `--keep-parts` / `keep_parts`), and run a fresh export. |
| **Pixel art or close-up UI zoom looks soft/blurry** | Default bilinear texture filtering softens hard pixel edges on `image` or `video` upscale | Set `"filter": "nearest"` on the `image` or `video` node. |

## 5. Check Upstream & Draft a Clean Bug Report

If a minimal scene still reproduces a crash or wrong output on a supported machine:

1. **Check releases & existing issues** on `https://github.com/trogui/kino/releases` and `https://github.com/trogui/kino/issues` (prefer commenting on an existing matching issue rather than opening a duplicate).
2. **Never silently patch `kino` source** as an end-user workaround; prefer config/driver fixes or a clean bug report.
3. **Redact before sharing:** strip personal usernames/home paths, API keys, cookies, auth headers, and private client assets.
4. **Show the user the full draft and ask before posting.** Include:
   - What happened vs. expected behavior
   - Redacted `kino doctor --json` (or `kino_utils {"action": "info"}`) output
   - Exact command or MCP tool call and stderr
   - Minimal reproducing `.kino.json` (<= 30 lines) and whether `examples/hello_motion.kino.json` reproduces it
   - Model and client (e.g. Claude Desktop, Claude Code, Codex, Cursor)
