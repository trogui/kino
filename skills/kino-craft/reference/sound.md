# Reference: Sound, Beats & Temporal Sync in `kino`

Audio is half the perceived speed and precision of motion graphics — and silence is its sharpest punctuation.

## 1. Lock Timeline to Real Beats

When an audio track exists, analyze it before placing `markers`:

```sh
kino beats track.wav
```

Anchor structural `markers` directly to measured downbeats and phrase boundaries (measure 1 of 4-bar or 8-bar phrases), never arbitrary round seconds.

## 2. Lead the Beat (Contact Frame Ahead)

- Synchronize the **contact frame** (`t90` settle, hard cut, or polarity inversion) to the audio transient — NOT the animation's start keyframe.
- Place visual contact **1–2 frames@24 (`40–80ms`, i.e., `2–5f` at 60fps) AHEAD** of the audio transient. Human perception tolerates visuals leading audio far better than audio leading visuals (ITU-R BT.1359 asymmetry); visuals arriving *after* the beat always feel sluggish.
- For voice-synced typography, display each word `0–2f` ahead of speech onset (`>= 0.3s` per unpredictable word).

## 3. Anti-Mickey-Mousing & Silence

- **Hit phrases, not every tick:** Lock at most **1 primary visual hit per bar** (downbeats and structural turns). Let secondary motion float or syncopate off-beat. Hitting `> 80%` of beats turns the film mechanical (`S2`).
- **Pre-drop silence:** Drop music or strip visual energy (`<= 30%` of peak) for `150–500ms` immediately before the climax hit so the drop actually hits.
- **J-cuts & L-cuts:** Lead incoming sound `4–12f@24` before the visual cut (J-cut) to pull the viewer forward, or let outgoing ambience trail `4–12f` past the cut (L-cut) to stitch hard cuts seamlessly.
- **Muted-First Resilience:** Assume social/web playback starts muted. Audio amplifies rhythm and emotional weight, but the piece must still pass `kino-critic`'s mute test without sound.

## 4. Voiceover & Procedural SFX Hygiene

- **No robotic OS TTS in final deliverables:** Built-in macOS `say` / `kino voiceover` is strictly for scratch pacing or offline timing mockups. Never ship synthetic OS TTS in a public product video — prefer clean music + subtle procedural SFX (`sfx: "click_soft"`, `"key_tap"`, `"whoosh_fast"`, `"sub_hit"`) + bold on-screen typography, or use a real human recording / neural TTS asset paired with `mix` ducking (`loudness: -14`, `true_peak: -1`).
