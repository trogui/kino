use crate::check::{Diagnostic, Severity};
use crate::scene::{ResolvedAudioTrack, ResolvedScene, Scene};
use crate::sfx::{
    canonical_sfx_name, default_preset_duration, is_atmosphere_preset, lookup_preset,
    sfx_params_duration_and_peak, PresetMeta, SfxParams, BASIC_SFX,
};
use std::collections::BTreeMap;

const REPEAT_LIMIT: usize = 4;
const TRANSITION_LIMIT: usize = 3;
const NAKED_CUE_LIMIT: usize = 6;
const NAKED_TONAL_LIMIT: usize = 2;
const BURST_CUES: usize = 4;
const BURST_WINDOW: f64 = 0.6;
const SPARSE_LOUDNESS_LIMIT: f64 = -19.0;
const BED_COVERAGE: f64 = 0.5;

struct Cue {
    pointer: String,
    params: SfxParams,
}

impl Cue {
    fn preset(&self) -> Option<&'static str> {
        self.params.preset.as_deref().and_then(canonical_sfx_name)
    }

    fn tone(&self) -> SfxParams {
        SfxParams {
            preset: self.preset().map(str::to_string),
            pan: None,
            pan_to: None,
            seed: None,
            vary: None,
            delay: None,
            gain: None,
            ..self.params.clone()
        }
    }

    fn is_basic(&self) -> bool {
        self.params.synth.is_none()
            && self.params.layers.is_empty()
            && self.preset().is_some_and(|p| BASIC_SFX.contains(&p))
    }

    fn is_unchanged(&self) -> bool {
        self.tone() == SfxParams { preset: self.preset().map(str::to_string), ..Default::default() }
    }

    fn is_bed(&self) -> bool {
        self.preset().is_some_and(is_atmosphere_preset)
    }
}

fn collect_cues(scene: &Scene) -> Vec<Cue> {
    let mut cues = Vec::new();
    for (i, track) in scene.audio.iter().enumerate() {
        if let Some(params) = track.sfx_params() {
            cues.push(Cue { pointer: format!("/audio/{i}"), params });
        }
    }
    for (s, shot) in scene.shots.iter().enumerate() {
        if let Some(sfx) = shot.transition.as_ref().and_then(|t| t.sfx.as_ref()) {
            cues.push(Cue { pointer: format!("/shots/{s}/transition/sfx"), params: sfx.to_params() });
        }
        for (i, track) in shot.audio.iter().enumerate() {
            if let Some(params) = track.sfx_params() {
                cues.push(Cue { pointer: format!("/shots/{s}/audio/{i}"), params });
            }
        }
    }
    cues.retain(|c| !c.is_bed());
    cues
}

fn info(code: &str, message: String, pointer: &str, hint: &str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Info,
        code: code.to_string(),
        message,
        json_pointer: pointer.to_string(),
        node_id: None,
        time: None,
        fix_hint: Some(hint.to_string()),
    }
}

pub(crate) fn lint_sound_variety(scene: &Scene, out: &mut Vec<Diagnostic>) {
    let cues = collect_cues(scene);

    let has_recorded_effects = scene
        .audio
        .iter()
        .chain(scene.shots.iter().flat_map(|s| &s.audio))
        .any(|t| t.src.is_some() && t.bus.as_deref() == Some("sfx"));
    let unchanged = cues.iter().filter(|c| c.is_unchanged()).count();
    if unchanged >= 2 && !has_recorded_effects && cues.iter().all(Cue::is_basic) {
        let mut names: Vec<&str> = cues.iter().filter_map(Cue::preset).collect();
        names.sort_unstable();
        names.dedup();
        out.push(info(
            "basic_sounds",
            format!("Every sound effect is a common default ({}), so this video sounds like many others.", names.join(", ")),
            &cues[0].pointer,
            "Ask first if the video needs these sounds: to remove them, or to stay silent, is a valid fix. If it does, choose a few from what the video shows: its material, tool or place (topic `sfx`). Do not add unusual sounds only to clear this notice.",
        ));
    }

    let mut groups: BTreeMap<String, Vec<&Cue>> = BTreeMap::new();
    for cue in &cues {
        groups.entry(serde_json::to_string(&cue.tone()).unwrap_or_default()).or_default().push(cue);
    }
    for group in groups.values().filter(|g| g.len() >= REPEAT_LIMIT) {
        let name = group[0].preset().unwrap_or("custom sound");
        out.push(info(
            "repeated_sound",
            format!("The same `{name}` plays {} times.", group.len()),
            &group[0].pointer,
            "Remove some, change `pitch`, `brightness` or `material` on each one, or use a related preset. Keep the repetition if it is a deliberate rhythm.",
        ));
    }

    let mut transitions: BTreeMap<&str, Vec<&Cue>> = BTreeMap::new();
    for cue in cues.iter().filter(|c| c.pointer.ends_with("/transition/sfx")) {
        if let Some(name) = cue.preset() {
            transitions.entry(name).or_default().push(cue);
        }
    }
    for (name, group) in transitions.iter().filter(|(_, g)| g.len() >= TRANSITION_LIMIT) {
        out.push(info(
            "repeated_transition",
            format!("{} shot changes use `{name}`.", group.len()),
            &group[0].pointer,
            "Give the shot changes different sounds that fit what appears, or leave some silent. Keep the repetition if it is a deliberate motif.",
        ));
    }
}

fn is_procedural(track: &ResolvedAudioTrack) -> bool {
    track.sfx_params.is_some() || track.src.starts_with("sfx:")
}

fn preset_meta(track: &ResolvedAudioTrack) -> Option<&'static PresetMeta> {
    let name = match &track.sfx_params {
        Some(p) => p.preset.as_deref(),
        None => track.src.strip_prefix("sfx:"),
    };
    name.and_then(canonical_sfx_name).and_then(lookup_preset)
}

fn is_bespoke_synth_params(params: &SfxParams) -> bool {
    let sources = usize::from(params.preset.is_some()) + params.layers.len();
    params.synth.is_some()
        || sources >= 2
        || params.layers.iter().any(is_bespoke_synth_params)
}

fn is_bespoke_synth(track: &ResolvedAudioTrack) -> bool {
    track.sfx_params.as_ref().is_some_and(is_bespoke_synth_params)
}

fn is_sustained_wave(wave: &str) -> bool {
    matches!(
        wave.trim().to_ascii_lowercase().as_str(),
        "sine"
            | "triangle"
            | "saw"
            | "square"
            | "fm"
            | "noise_white"
            | "noise_pink"
            | "noise_brown"
    )
}

fn has_sustained_params(params: &SfxParams) -> bool {
    if params.preset.as_deref().is_some_and(is_atmosphere_preset) {
        return true;
    }
    if let Some(syn) = &params.synth {
        if is_sustained_wave(&syn.wave) && syn.sustain.unwrap_or(0.65) > 0.05 {
            return true;
        }
    }
    params.layers.iter().any(has_sustained_params)
}

fn core_params_duration(params: &SfxParams) -> f64 {
    params
        .duration
        .or_else(|| params.synth.as_ref().and_then(|s| s.duration))
        .or_else(|| {
            params
                .preset
                .as_deref()
                .and_then(canonical_sfx_name)
                .map(default_preset_duration)
        })
        .or_else(|| params.synth.as_ref().map(|_| 0.6))
        .unwrap_or_else(|| {
            params
                .layers
                .iter()
                .map(|l| l.delay.unwrap_or(0.0) + core_params_duration(l))
                .fold(0.0_f64, f64::max)
        })
}

fn sustained_seconds(track: &ResolvedAudioTrack) -> f64 {
    if let Some(d) = track.duration {
        return d;
    }
    let Some(p) = &track.sfx_params else {
        return 0.0;
    };
    if preset_meta(track).is_some_and(|m| m.atmosphere) {
        return sfx_params_duration_and_peak(p).0;
    }
    core_params_duration(p)
}

fn is_sustained_for_loudness(track: &ResolvedAudioTrack) -> bool {
    if preset_meta(track).is_some_and(|m| m.atmosphere) {
        return true;
    }
    if track.sfx_params.as_ref().is_some_and(has_sustained_params) {
        return true;
    }
    is_bespoke_synth(track) && track.bus.as_deref().is_some_and(|b| b != "sfx")
}

fn coverage_ratio<'a>(total: f64, tracks: impl Iterator<Item = &'a ResolvedAudioTrack>) -> f64 {
    let mut spans: Vec<(f64, f64)> = tracks
        .map(|t| {
            (
                t.time_in.clamp(0.0, total),
                (t.time_in + sustained_seconds(t)).clamp(0.0, total),
            )
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut covered = 0.0;
    let mut end = 0.0;
    for (from, to) in spans {
        if to > end {
            covered += to - from.max(end);
            end = to;
        }
    }
    covered / total
}

fn preset_names(tracks: &[&ResolvedAudioTrack]) -> String {
    let mut names: Vec<&str> = tracks.iter().filter_map(|t| preset_meta(t)).map(|m| m.name).collect();
    names.sort_unstable();
    names.dedup();
    names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
}

fn naked_sfx_message(scene: &ResolvedScene) -> Option<String> {
    let total = scene.canvas.duration.max(0.1);
    let bespoke_bed_cov = coverage_ratio(
        total,
        scene.audio.iter().filter(|t| {
            is_bespoke_synth(t)
                && t.bus.as_deref() != Some("sfx")
                && is_sustained_for_loudness(t)
        }),
    );
    let backed = scene
        .audio
        .iter()
        .any(|t| !is_procedural(t) && !t.src.is_empty() && t.bus.as_deref() != Some("sfx"))
        || bespoke_bed_cov >= BED_COVERAGE;
    if backed {
        return None;
    }
    let authored: Vec<&ResolvedAudioTrack> = scene
        .audio
        .iter()
        .filter(|t| is_procedural(t) && !t.pointer_event && !is_bespoke_synth(t))
        .collect();
    let (beds, hits): (Vec<&ResolvedAudioTrack>, Vec<&ResolvedAudioTrack>) =
        authored.iter().copied().partition(|t| preset_meta(t).is_some_and(|m| m.atmosphere));
    let tonal: Vec<&ResolvedAudioTrack> =
        hits.iter().copied().filter(|t| preset_meta(t).is_some_and(|m| m.family == "tonal")).collect();
    let mut starts: Vec<f64> = hits.iter().map(|t| t.time_in).collect();
    starts.sort_by(f64::total_cmp);
    let burst = starts.windows(BURST_CUES).any(|w| w[BURST_CUES - 1] - w[0] <= BURST_WINDOW);

    let mut reasons = Vec::new();
    if hits.len() >= NAKED_CUE_LIMIT {
        reasons.push(format!("{} procedural effects", hits.len()));
    } else if burst {
        reasons.push(format!("{BURST_CUES} or more procedural effects inside {BURST_WINDOW} s"));
    }
    if tonal.len() >= NAKED_TONAL_LIMIT {
        reasons.push(format!("{} synthetic notes ({})", tonal.len(), preset_names(&tonal)));
    }
    if !beds.is_empty() {
        reasons.push(format!("a synthetic bed ({})", preset_names(&beds)));
    }
    if reasons.is_empty() {
        return None;
    }
    Some(format!(
        "No music or voice track is behind the sound, and the mix has {}. Synthetic sounds over silence often sound cheap.",
        reasons.join(" and ")
    ))
}

fn sparse_loudness_message(scene: &ResolvedScene) -> Option<String> {
    let loudness = scene.mix.as_ref()?.loudness?;
    if loudness <= SPARSE_LOUDNESS_LIMIT || scene.audio.is_empty() || !scene.audio.iter().all(is_procedural) {
        return None;
    }
    let total = scene.canvas.duration.max(0.1);
    if coverage_ratio(total, scene.audio.iter().filter(|t| is_sustained_for_loudness(t))) >= BED_COVERAGE {
        return None;
    }
    Some(format!(
        "`mix.loudness` is {loudness} LUFS, but the mix has no music or voice, only {} short effect(s) with silence between them. To reach that level the mix makes these quiet effects much louder and pushes them into the limiter.",
        scene.audio.len()
    ))
}

pub(crate) fn sound_restraint(scene: &ResolvedScene, naked_code: &str, loudness_code: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if let Some(message) = naked_sfx_message(scene) {
        out.push(info(
            naked_code,
            message,
            "/audio",
            "If you cannot listen to the render, do not trust this mix. Stay silent (remove `audio`), add real music or voice with `src`, or keep at most 3 quiet effects on the main moments.",
        ));
    }
    if let Some(message) = sparse_loudness_message(scene) {
        out.push(info(
            loudness_code,
            message,
            "/mix/loudness",
            "Remove `mix.loudness`, or use -20 to -22 for a mix with only a few effects. Keep -14 or -16 for music or voice.",
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::{check_scene, parse_scene};

    fn codes_for(raw: &str) -> Vec<String> {
        let scene = parse_scene(raw).unwrap();
        check_scene(&scene)
            .diagnostics
            .into_iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn bespoke_synth_and_layers_do_not_trigger_naked_sfx_spam() {
        let harmonic_tracks: Vec<String> = [110.0, 220.0, 330.0, 550.0, 660.0, 440.0, 330.0, 220.0]
            .iter()
            .enumerate()
            .map(|(i, hz)| {
                let t = i as f64 * 1.4;
                format!(
                    r#"{{ "id": "h{i}", "in": {t}, "bus": "music", "synth": {{ "wave": "modal", "freq": {hz}, "duration": 1.6 }} }}"#
                )
            })
            .collect();
        let harmonic_scene = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 12 }},
            "mix": {{ "loudness": -16, "true_peak": -1.5 }},
            "nodes": [], "audio": [{}] }}"##,
            harmonic_tracks.join(", ")
        );
        let codes = codes_for(&harmonic_scene);
        assert!(
            !codes.iter().any(|c| matches!(
                c.as_str(),
                "naked_sfx_spam" | "sparse_loudness_pump" | "basic_sounds" | "repeated_sound"
            )),
            "{codes:?}"
        );

        let arp = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 6 }, "nodes": [], "audio": [
            { "in": 1.00, "synth": { "wave": "pluck", "note": "A2", "duration": 0.9 } },
            { "in": 1.12, "synth": { "wave": "pluck", "note": "E3", "duration": 0.9 } },
            { "in": 1.24, "synth": { "wave": "pluck", "note": "A3", "duration": 0.9 } },
            { "in": 1.36, "synth": { "wave": "pluck", "note": "C#4", "duration": 0.9 } }
        ] }"##;
        assert!(!codes_for(arp).iter().any(|c| c == "naked_sfx_spam"));

        let layered_cues: Vec<String> = (0..6)
            .map(|i| {
                let t = 0.5 + i as f64 * 1.5;
                format!(
                    r#"{{ "in": {t}, "layers": [{{ "preset": "wood_tap", "pitch": {i} }}, {{ "preset": "sub_hit", "delay": 0.01, "gain": 0.5 }}] }}"#
                )
            })
            .collect();
        let layered_scene = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 10 }}, "nodes": [], "audio": [{}] }}"##,
            layered_cues.join(", ")
        );
        assert!(!codes_for(&layered_scene).iter().any(|c| c == "naked_sfx_spam"));

        let synth_backed = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 10 },
            "mix": { "loudness": -16, "true_peak": -1.5 },
            "nodes": [], "audio": [
                { "id": "drone", "in": 0, "bus": "music", "synth": { "wave": "sine", "freq": 110, "duration": 10 } },
                { "sfx": "water_drop", "in": 1.0, "pitch": 1 },
                { "sfx": "water_drop", "in": 2.5, "pitch": 2 },
                { "sfx": "water_drop", "in": 4.0, "pitch": 3 },
                { "sfx": "water_drop", "in": 5.5, "pitch": 4 },
                { "sfx": "water_drop", "in": 7.0, "pitch": 5 },
                { "sfx": "water_drop", "in": 8.5, "pitch": 6 }
            ] }"##;
        let backed_codes = codes_for(synth_backed);
        assert!(
            !backed_codes
                .iter()
                .any(|c| c == "naked_sfx_spam" || c == "sparse_loudness_pump"),
            "{backed_codes:?}"
        );

        let layered_bed = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 10 },
            "mix": { "loudness": -16 },
            "nodes": [], "audio": [
                { "id": "pond", "in": 0, "layers": [
                    { "preset": "underwater_bed", "duration": 10 },
                    { "preset": "rain", "duration": 10, "gain": 0.3 }
                ] },
                { "sfx": "water_splash", "in": 5.0 }
            ] }"##;
        let bed_codes = codes_for(layered_bed);
        assert!(
            !bed_codes
                .iter()
                .any(|c| c == "naked_sfx_spam" || c == "sparse_loudness_pump"),
            "{bed_codes:?}"
        );
    }

    #[test]
    fn naked_preset_spam_and_sparse_loudness_still_fire() {
        let wrapped_spam: Vec<String> = (0..6)
            .map(|i| {
                format!(
                    r#"{{ "in": {}, "layers": [{{ "preset": "wood_tap", "pitch": {i} }}] }}"#,
                    0.5 + i as f64 * 1.5
                )
            })
            .collect();
        let wrapped_scene = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 10 }}, "nodes": [], "audio": [{}] }}"##,
            wrapped_spam.join(", ")
        );
        assert!(codes_for(&wrapped_scene).iter().any(|c| c == "naked_sfx_spam"));

        let short_synth_plus_spam = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 10 }, "nodes": [], "audio": [
            { "in": 0.2, "synth": { "wave": "sine", "freq": 220, "duration": 0.3 } },
            { "sfx": "wood_tap", "in": 1.0, "pitch": 1 },
            { "sfx": "wood_tap", "in": 2.5, "pitch": 2 },
            { "sfx": "wood_tap", "in": 4.0, "pitch": 3 },
            { "sfx": "wood_tap", "in": 5.5, "pitch": 4 },
            { "sfx": "wood_tap", "in": 7.0, "pitch": 5 },
            { "sfx": "wood_tap", "in": 8.5, "pitch": 6 }
        ] }"##;
        assert!(codes_for(short_synth_plus_spam).iter().any(|c| c == "naked_sfx_spam"));

        let sparse_synths = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 10 },
            "mix": { "loudness": -14 },
            "nodes": [], "audio": [
                { "in": 2.0, "space": 0.9, "synth": { "wave": "sine", "freq": 220, "duration": 0.2 } },
                { "in": 7.0, "space": 0.9, "synth": { "wave": "sine", "freq": 330, "duration": 0.2 } }
            ] }"##;
        let sparse_codes = codes_for(sparse_synths);
        assert!(sparse_codes.iter().any(|c| c == "sparse_loudness_pump"), "{sparse_codes:?}");
        assert!(!sparse_codes.iter().any(|c| c == "naked_sfx_spam"), "{sparse_codes:?}");
    }
}
