use crate::check::{Diagnostic, Severity};
use crate::scene::{ResolvedAudioTrack, ResolvedScene, Scene};
use crate::sfx::{
    canonical_sfx_name, is_atmosphere_preset, lookup_preset, sfx_params_duration_and_peak, PresetMeta,
    SfxParams, BASIC_SFX,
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

fn bed_seconds(track: &ResolvedAudioTrack) -> f64 {
    track.duration.unwrap_or_else(|| match &track.sfx_params {
        Some(p) => sfx_params_duration_and_peak(p).0,
        None => 0.0,
    })
}

fn preset_names(tracks: &[&ResolvedAudioTrack]) -> String {
    let mut names: Vec<&str> = tracks.iter().filter_map(|t| preset_meta(t)).map(|m| m.name).collect();
    names.sort_unstable();
    names.dedup();
    names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
}

fn naked_sfx_message(scene: &ResolvedScene) -> Option<String> {
    let backed = scene
        .audio
        .iter()
        .any(|t| !is_procedural(t) && !t.src.is_empty() && t.bus.as_deref() != Some("sfx"));
    if backed {
        return None;
    }
    let authored: Vec<&ResolvedAudioTrack> =
        scene.audio.iter().filter(|t| is_procedural(t) && !t.pointer_event).collect();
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
    let mut spans: Vec<(f64, f64)> = scene
        .audio
        .iter()
        .filter(|t| preset_meta(t).is_some_and(|m| m.atmosphere))
        .map(|t| (t.time_in.clamp(0.0, total), (t.time_in + bed_seconds(t)).clamp(0.0, total)))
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
    if covered / total >= BED_COVERAGE {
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
