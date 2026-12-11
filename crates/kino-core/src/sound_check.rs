use crate::check::{Diagnostic, Severity};
use crate::scene::Scene;
use crate::sfx::{canonical_sfx_name, is_atmosphere_preset, SfxParams, BASIC_SFX};
use std::collections::BTreeMap;

const REPEAT_LIMIT: usize = 4;
const TRANSITION_LIMIT: usize = 3;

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
            "Choose sounds from what the video shows: its material, tool or place. Topic `sfx` lists all the presets by family.",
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
