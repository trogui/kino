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

## 4. Subject-Native Sound Design & Procedural SFX

Treat sound with the same craft as typography and color: derive the sonic palette from the **subject's physical world** (`meta.treatment.sound`), never from a generic `riser + boom + chime` starter kit (`S3`).

### Choose From the Subject's Acoustic World

Run `kino sfx --list` (MCP: `kino_utils {"action":"sfx"}`) to inspect all 56 stereo presets with their exact **`duration_s`** and **`peak_s`**, grouped into 6 families:

- **Mechanical:** `click_soft`, `click_hard`, `key_tap`, `key_mech`, `tick`, `shutter`, `latch`, `ratchet`, `typewriter`
- **Material / Physical Foley:** `wood_tap`, `wood_thud`, `glass_ping`, `glass_chime`, `ceramic_tap`, `metal_clink`, `metal_gong`, `paper_flick`, `paper_rustle`, `stone_thud`, `cloth_brush`, `water_drop`, `water_splash`, `crust_crack`, `spark_zap`
- **Motion & Transitions:** `whoosh_soft`, `whoosh_fast`, `whoosh_deep`, `air_puff`, `riser`, `faller`, `reverse_swell`, `glitch_burst`
- **Impacts:** `sub_hit`, `boom`, `kick`, `snare_brush`, `rimshot`, `pop`
- **Tonal & Musical:** `chime`, `marimba`, `pluck`, `bell`, `kalimba`, `brass_stab`, `synth_ping`, `pad_chord`, `bass_note`
- **Atmosphere Beds (auto-size to `out - in`):** `room_tone`, `wind`, `ocean`, `rain`, `fire_crackle`, `vinyl_crackle`, `tape_hum`, `drone`, `pulse_bed`

Prefer real field recordings, foley, or music via `"src"` whenever the project provides audio assets; combine them with procedural SFX for micro-sync and punctuation.

`kino check` adds two notices that do not stop a render: `basic_sounds` when every effect is an unchanged common default (`pop`, `whoosh_soft`, `chime`, `click_soft`...), and `repeated_sound` when the same sound plays 4 or more times without a change. Treat `basic_sounds` as a sign that the sound was not designed.

### Sculpt Every Cue (No Two Hits Need to Sound Identical)

Every audio track accepts sculpting controls inline (or nested inside `"sfx": { ... }` on transitions and pointer clicks) — **never** use `rate` hoping to change pitch (in `ultrafast`, `rate` is a pitch-preserving time stretch):

- **Pitch & Harmony:** `pitch` (semitones `-36..36`), `note` (`"A4"`, `"D#3"`, `"Bb5"`), `chord` (`["C4","E4","G4","B4"]`) + `strum` (seconds between notes), or raw `freq` (Hz).
- **Timbre & Shape:** `duration` (seconds), `brightness` (`0..1`, `0.1` dark/warm to `0.9` crisp/airy, default `0.5`), `damping` (`0..1`, `0.1` long ring to `0.9` dry/tight, default `0.5`), `material` (`wood|glass|metal|paper|stone|water|air|tape|digital` body resonator), `drive` (`0..1` saturation), `reverse: true`.
- **Stereo Space:** `pan` (`-1..1` L..R), `pan_to` (`-1..1` sweeps sound across stereo field with moving visuals!), `space` (`0..1` stereo room reverb).
- **Organic Variation & Tempo Sync:** Repeated unseeded non-atmosphere hits automatically vary subtly across occurrences (`vary` `0..1`, default `0.15`; set `vary: 0` to lock exact identical hits or `seed` to pin a specific take). Pass `bpm` to tempo-sync `pulse_bed` / risers.

### Peak-Aligned Placement (`peak_at`)

Never guess start times or render temporary WAVs to find when a riser or whoosh peaks. Place swells, risers, fallers, and whooshes with **`peak_at`** instead of `in`:

```json
{ "id": "lead_in", "sfx": "reverse_swell", "peak_at": "@climax", "duration": 1.1, "pan": -0.3, "pan_to": 0.3, "bus": "sfx" }
```

`kino` computes `in = peak_at - peak_s` automatically so the acoustic peak lands on the exact target beat (combine with `peak_at: "@climax + 0.04s"` to let visual contact lead by 1–2 frames).

### Bespoke Synthesis & Multi-Layer Foley (`synth` & `layers`)

When no preset captures the subject's sound, synthesize it directly from DSP primitives (`kino schema audio` / `kino schema sfx`) or stack multiple timed elements into one cohesive cue:

- **`synth`:** `wave` (`sine|triangle|saw|square|fm|noise_white|noise_pink|noise_brown|pluck|modal`), `freq`/`freq_to` or `note`/`note_to` pitch sweeps, FM `mod_ratio`/`mod_index`, physical `modes` (Hz array), resonant `filter` (`lowpass|highpass|bandpass`) + `cutoff`/`cutoff_to`/`q`, ADSR (`attack`/`decay`/`sustain`/`release`), `detune`, `duration`.
- **`layers`:** Array of preset or `synth` components with per-layer `delay`, `gain`, `pan`, `pitch`, `brightness`, `material` — e.g. crisp `wood_tap` attack (`delay: 0`) + dark `sub_hit` body (`delay: 0.012`, `brightness: 0.2`) + quiet room tail (`space: 0.4`).

### Voiceover Hygiene

- **No robotic OS TTS in deliverables:** Never generate synthetic OS TTS (e.g. macOS `say` or `espeak`) for product videos. Default to clean music or subject-native atmospheres + sculpted procedural SFX + crisp on-screen typography, or use a real human recording / external neural TTS file with Whisper/SRT/VTT timing for `cues`/`captions` and `mix` ducking (`loudness: -14`, `true_peak: -1`).
