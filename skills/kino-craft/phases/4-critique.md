# Phase 4 — Separate-Context Art Direction Critique

Self-critique in the author's own context suffers from two failure modes: **self-approval bias** (defending your own JSON) and **risk erosion** (iteratively sanding every bold decision back toward the safe average).

## Step 1 — Assemble Clean Critique Packet

Render the diagnostic visuals before calling the critic:

```sh
kino sheet scene.kino.json --frames 9 -o sheet.png
kino frame scene.kino.json --at @anchor -o anchor.png
kino frame scene.kino.json --at @anchor --thumb -o anchor_thumb.png   # 160x90 grayscale (if supported)
kino frame scene.kino.json --at @anchor --mute  -o anchor_mute.png    # text hidden (if supported)
kino sheet scene.kino.json --at 0s,0.5s,1.0s --cols 3 -o opening.png
kino inspect scene.kino.json --rhythm --json > rhythm.json
kino slop scene.kino.json --json > slop.json                          # if supported
kino fingerprint scene.kino.json --json > fingerprint.json            # if supported
```

## Step 2 — Invoke `kino-critic` in a Clean Context

Delegate to a fresh subagent using `skills/kino-critic/SKILL.md` (MCP: `skill://kino-critic/SKILL.md`) (if subagents are unavailable, explicitly adopt the `kino-critic` rubric strictly against the rendered artifacts, ignoring your drafting rationale).

**Give the critic ONLY:**
- The 8-field `Treatment` (including `RISK`).
- The rendered images (`sheet.png`, `anchor.png`, `anchor_thumb.png`, `anchor_mute.png`, `opening.png`).
- The metrics JSON (`rhythm.json`, `slop.json`, `fingerprint.json` + recent `.kino/history.jsonl` summary).

**Do NOT give the critic:** the raw scene JSON or your authoring explanations.

## Step 3 — Apply Surgical Edits (Max 3 Rounds)

The critic returns either **`SHIP`** or **at most 3 ranked changes** (`node/region + property + concrete fix` or `delete`).

1. **Protect `RISK`:** If any suggested edit weakens or deletes the Phase 1 `RISK`, reject that edit.
2. **Apply only the accepted edits**, verify with `kino diff old.kino.json new.kino.json` and `kino check`.
3. Re-render the packet and re-run `kino-critic` if major structural changes were made.
4. **Hard cap: 3 critique rounds.** After round 3 (or upon `SHIP`), stop tinkering and export:

```sh
kino render scene.kino.json -o out.mp4
```

Verify final MP4 duration/streams (`ffprobe`) and one clean frame if needed.
