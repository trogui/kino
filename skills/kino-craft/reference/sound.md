# Reference: Sound, Beats & Temporal Sync in `kino`

Real audio is half the perceived speed and precision of motion graphics. Bad audio costs more than no audio: one cheap synthetic sound makes high-craft visuals feel like a toy.

## 0. Silence First (Read Before Adding Any Sound)

**Default: silent.** Editorial, typographic, social/X, and pure motion pieces ship with `SOUND: silent` and **no `audio` array**. Social and web playback starts muted, so a silent piece loses nothing. Add sound only when one of these is true:

- **(a) The user explicitly asks** for sound, music, or SFX.
- **(b) The project supplies real audio** via `src`: music, voiceover, or recorded foley.
- **(c) It is a live `kino capture` browser demo**, where sparse, quiet UI clicks (`click_sfx`) match the real cursor clicks.

**The Deaf-Agent Rule.** You cannot hear the audio you generate. You can check a frame, but you cannot check a mix. Every procedural cue you add is an unverified guess, and 20 unverified guesses are a soundboard, not sound design. When you cannot verify, do less.

**The Naked-DSP Trap.** Procedural SFX are synthesized DSP. Under real music or voice they blend in. Exposed alone over digital silence they sound synthetic and goofy. The worst cases:

- **Tonal toys:** `marimba`, `harp_pluck`, `kalimba`, `glockenspiel`, `steel_drum`, chords and strums. A melody made from these presets sounds like a children's app.
- **Filtered-noise brushes:** `cloth_brush`, `paper_rustle`, `paper_flick`, soft whooshes. Alone, they are bursts of white noise.
- **Continuous beds:** `tape_hum`, `server_hum`, `room_tone`, `drone`. Alone, they are an audible hiss or buzz under the whole video.
- **Busy click chains:** 10–30 clicks, ticks, and taps on every small movement.

**If the piece has sound, keep it restrained:**

- **No real `src` track:** at most **1–3 quiet accents** on structural moments (the climax, one key landing), each `gain_db` `-8` or lower, dry, and from one material. No beds, no melodies.
- **With real music or VO:** tuck procedural effects **`-10` to `-18 dB`** under the track, and still use few of them.
- **Never add a sound to satisfy a linter.** To remove a sound is always a valid fix for `basic_sounds`, `repeated_sound`, `naked_sfx_spam`, and `S3`/`S4`.

**`mix.loudness` on sparse mixes.** Loudness normalization measures the whole video. Reserve `-14` / `-16 LUFS` for mixes with music or VO. On a sparse SFX-only mix (silence for 80–90% of the time), a `-14` target raises the gain by `+12` to `+17 dB` and pushes quiet foley into the limiter, so whispers and brushes become loud and harsh. For those mixes **omit `mix.loudness`** (keep `true_peak`), or use **`-20` to `-22 LUFS`**.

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

This section applies **only after §0 allows sound**. Then treat the few sounds with the same craft as typography and color: derive them from the **subject's physical world** (`meta.treatment.sound`), never from a generic `riser + boom + chime` starter kit (`S3`). The catalog below is a menu for 1–3 choices, not a set to use up.

### Choose From the Subject's Acoustic World

Run `kino sfx --list` (MCP: `kino_utils {"action":"sfx"}` or `kino schema sfx`) to browse all 172 stereo presets grouped by use with exact **`duration_s`** and **`peak_s`**, across 7 families:

- **UI (28):** *button press* (`btn_pill`, `btn_glass`, `btn_rubber`, `btn_crisp`, `btn_bubble`, `btn_wood`), *toggle & switch* (`toggle_on`, `toggle_off`, `switch_flip`, `switch_heavy`, `checkbox_pop`), *hover, focus & nav* (`ui_hover`, `ui_focus`, `tab_switch`, `menu_open`, `modal_in`, `modal_out`), *confirm & notify* (`ui_confirm`, `ui_success`, `ui_notify`, `ui_badge`, `ui_copy`, `ui_send`), *error & dismiss* (`ui_error`, `ui_warn`, `ui_cancel`, `ui_delete`, `ui_undo`)
- **Mechanical (20):** *clicks & taps* (`click_soft`, `click_hard`, `mouse_double`, `trackpad_tap`, `pen_click`), *typing & keys* (`key_tap`, `key_mech`, `typewriter`, `key_thock`, `spacebar_thud`), *ticks, dials & gears* (`tick`, `ratchet`, `dial_detent`, `scroll_wheel`, `clock_tock`), *camera, latch & relay* (`shutter`, `latch`, `relay_click`, `lens_focus`, `coin_drop`)
- **Motion & Transitions (44):** *page & card* (`whoosh_soft`, `whoosh_fast`, `swipe_clean`, `swipe_silky`, `card_slide`, `page_turn`, `drawer_slide`, `zoom_whoosh`), *cinematic & air* (`whoosh_deep`, `air_puff`, `flyby_jet`, `blade_slice`, `whip_crack`, `wind_gust_pass`, `vapor_hiss`, `sub_swell_pass`), *risers & buildups* (`riser`, `reverse_swell`, `riser_tonal`, `riser_analog`, `riser_shimmer`, `riser_digital`, `reverse_cymbal`, `tension_pull`), *drops, stops & tails* (`faller`, `tape_stop`, `vinyl_brake`, `power_down`, `power_up`, `impact_tail`, `sub_dive`), *glitch & digital* (`glitch_burst`, `data_zip`, `bit_wipe`, `scan_sweep`, `warp_phase`, `modem_chirp`, `portal_shift`), *tactile & mechanical* (`fabric_snap`, `zip_fast`, `velcro_rip`, `mech_slide`, `gear_whir`, `tonal_swoosh`)
- **Material / Foley (28):** *wood, stone & ceramic* (`wood_tap`, `wood_thud`, `ceramic_tap`, `stone_thud`, `bamboo_clack`, `wood_creak`, `gravel_crunch`, `pebble_clink`, `clay_pot`), *glass & metal* (`glass_ping`, `glass_chime`, `metal_clink`, `metal_gong`, `crystal_sparkle`, `bottle_pop`, `tin_tap`, `anvil_ring`, `chain_rattle`), *paper, fabric & organic* (`paper_flick`, `paper_rustle`, `cloth_brush`, `crust_crack`, `ice_crack`), *water & electric* (`water_drop`, `water_splash`, `bubble_pop`, `spark_zap`, `static_snap`)
- **Impacts (16):** *heavy & cinematic* (`sub_hit`, `boom`, `sub_drop`, `cine_hit`, `chest_thump`, `door_slam`, `metal_slam`, `cardboard_thump`), *percussion & accents* (`kick`, `snare_brush`, `rimshot`, `pop`, `finger_snap`, `hand_clap`, `woodblock`, `tambourine`)
- **Tonal & Musical (20):** *melodic percussion & bells* (`chime`, `marimba`, `kalimba`, `bell`, `vibraphone`, `glockenspiel`, `steel_drum`), *plucked strings* (`pluck`, `harp_pluck`, `pizzicato`, `koto_pluck`, `muted_guitar`), *synths, keys & brass* (`synth_ping`, `brass_stab`, `pad_chord`, `bass_note`, `epiano_tone`, `flute_breath`, `synth_arp`, `glass_harp`)
- **Atmosphere Beds (16, auto-size to `out - in`):** *room, analog & urban* (`room_tone`, `vinyl_crackle`, `tape_hum`, `server_hum`, `fluorescent_buzz`, `cafe_murmur`), *nature & organic* (`wind`, `ocean`, `rain`, `fire_crackle`, `underwater_bed`, `night_crickets`), *musical & tonal* (`drone`, `pulse_bed`, `shimmer_bed`, `sub_rumble_bed`)

Prefer real field recordings, foley, or music via `"src"` whenever the project provides audio assets; add a few procedural SFX under them for micro-sync and punctuation.

`kino check` adds five sound notices that do not stop a render:

- `basic_sounds`: every effect is an unchanged common default (`pop`, `whoosh_soft`, `chime`, `click_soft`...). First ask if the video needs these sounds at all. To remove them is a valid fix; do not swap them for more unusual synthetic sounds only to clear the notice.
- `repeated_sound`: the same sound plays 4 or more times without a change.
- `repeated_transition`: 3 or more shot changes use the same preset. Most shot changes need no sound.
- `naked_sfx_spam` (`S4` in `kino slop`): no music or voice `src` track, and the mix has 6 or more procedural effects, 4 or more inside 0.6 s, 2 or more synthetic notes, or a synthetic bed. Stay silent, add real audio, or keep at most 3 quiet accents. Clicks from a captured pointer (`click_sfx`, `key_sfx`) do not count.
- `sparse_loudness_pump` (`S5` in `kino slop`): `mix.loudness` is above `-19 LUFS`, there is no `src` track, and no atmosphere bed covers at least half of the video, so the mix is only short effects. Captured pointer clicks count here. Remove `mix.loudness` or use `-20..-22`.

Balance small sounds against transitions: keys, ticks and clicks are short, so they already seem quieter than a whoosh at the same peak. Lower the transitions instead of raising the small sounds, and keep every procedural cue quiet (`gain_db` `-8` or lower when no music covers it).

### Sculpt Every Cue (No Two Videos or Hits Need to Sound Identical)

Every audio track accepts sculpting controls inline (or nested inside `"sfx": { ... }` on transitions and pointer clicks) — **never** use `rate` hoping to change pitch (in `ultrafast`, `rate` is a pitch-preserving time stretch):

- **Pitch & Harmony:** `pitch` (semitones `-36..36`), `note` (`"A4"`, `"D#3"`, `"Bb5"`), `chord` (`["C4","E4","G4","B4"]`) + `strum` (seconds between notes), or raw `freq` (Hz). Explicitly pitched cues (`note`, `chord`, `freq`) always stay in tune; variation modulates timbre and decay instead.
- **Timbre & Shape:** `duration` (seconds), `brightness` (`0..1`, `0.1` dark/warm to `0.9` crisp/airy, default `0.5`), `damping` (`0..1`, `0.1` long ring to `0.9` dry/tight, default `0.5`), `material` (`wood|glass|metal|paper|stone|water|air|tape|digital` body resonator), `drive` (`0..1` saturation), `reverse: true`.
- **Stereo Space:** `pan` (`-1..1` L..R), `pan_to` (`-1..1` sweeps sound across stereo field with moving visuals!), `space` (`0..1` stereo room reverb).
- **Per-Video Character & Organic Variation:** Each scene derives a deterministic sonic character from its structure so the same preset sounds naturally distinct across different videos while staying stable across copy, color, timing, or cue edits. Set top-level `"sound_seed"` (integer or string) to pin identical SFX character across a multi-video series. Repeated hits in one video — including pointer clicks and keystrokes — automatically vary audibly (`vary` `0..1`; set `vary: 0` or an explicit `seed` to lock an exact take). Pass `bpm` to tempo-sync `pulse_bed` / risers.

### Peak-Aligned Placement (`peak_at`)

Never guess start times or render temporary WAVs to find when a riser or whoosh peaks. Place swells, risers, fallers, and whooshes with **`peak_at`** instead of `in`:

```json
{ "id": "lead_in", "sfx": "reverse_swell", "peak_at": "@climax", "duration": 1.1, "pan": -0.3, "pan_to": 0.3, "bus": "sfx" }
```

`kino` computes `in = peak_at - peak_s` automatically so the acoustic peak lands on the exact target beat (combine with `peak_at: "@climax + 0.04s"` to let visual contact lead by 1–2 frames).

### Bespoke Synthesis & Multi-Layer Foley (`synth` & `layers`)

A custom synth is the highest-risk sound you can add, because nobody hears it before it ships: raw `saw`/`square` waves and fast filter sweeps are harsh, and FM tones sound like novelty effects. Use one only when the user asked for designed sound, keep it quiet and short, and prefer `sine`, `modal`, or filtered noise. When no preset captures the subject's sound, synthesize it directly from DSP primitives (`kino schema audio` / `kino schema sfx`) or stack multiple timed elements into one cohesive cue:

- **`synth`:** `wave` (`sine|triangle|saw|square|fm|noise_white|noise_pink|noise_brown|pluck|modal`), `freq`/`freq_to` or `note`/`note_to` pitch sweeps, FM `mod_ratio`/`mod_index`, physical `modes` (Hz array), resonant `filter` (`lowpass|highpass|bandpass`) + `cutoff`/`cutoff_to`/`q`, ADSR (`attack`/`decay`/`sustain`/`release`), `detune`, `duration`.
- **`layers`:** Array of preset or `synth` components with per-layer `delay`, `gain`, `pan`, `pitch`, `brightness`, `material` — e.g. crisp `wood_tap` attack (`delay: 0`) + dark `sub_hit` body (`delay: 0.012`, `brightness: 0.2`) + quiet room tail (`space: 0.4`).

### Voiceover Hygiene

- **No robotic OS TTS in deliverables:** Never generate synthetic OS TTS (e.g. macOS `say` or `espeak`) for product videos. Default to silence or real music + crisp on-screen typography, or use a real human recording / external neural TTS file with Whisper/SRT/VTT timing for `cues`/`captions` and `mix` ducking (`loudness: -14`, `true_peak: -1`; this loudness target is correct here because the mix has voice).
