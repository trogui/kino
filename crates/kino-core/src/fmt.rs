use crate::scene::{parse_scene, Scene};
use anyhow::{anyhow, Result};
use schemars::schema_for;
use crate::schema_guide;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub fn format_scene(scene: &Scene) -> Result<String> {
    let mut s = serde_json::to_string_pretty(scene)?;
    s.push('\n');
    Ok(s)
}

pub fn format_scene_raw(raw: &str) -> Result<String> {
    let _ = parse_scene(raw)?;
    let val: Value = serde_json::from_str(raw)?;
    let mut s = serde_json::to_string_pretty(&val)?;
    s.push('\n');
    Ok(s)
}

const CAPTURE_SPEC_SCHEMA: &str = r##"{
  "description": "Input for `kino capture <spec.json>`. Unknown fields are errors. Supply a selector or coordinates for click and move. Supply both endpoints for drag.",
  "properties": {
    "url": "string (required; http(s)://, file://, or local HTML path relative to the spec)",
    "out_dir": "string (optional, default: captures)",
    "viewport": "[width, height] (default [1920, 1080])",
    "scale": "number deviceScaleFactor (default 2.0)",
    "clock": "ISO date string to freeze browser clock",
    "block_writes": "bool (default true, blocks POST/PUT/PATCH/DELETE except GraphQL reads)",
    "allow_writes": "string[] URL substrings exempt from write blocking",
    "wait_until": "load|domcontentloaded|networkidle",
    "storage_state": "path to Playwright storageState JSON",
    "color_scheme": "light|dark",
    "hide": "string[] CSS selectors hidden on all shots/clips",
    "shots": [{
      "name": "string",
      "url": "optional string",
      "click": "CSS selector",
      "click_pos": "[x, y]",
      "hover": "CSS selector",
      "type": { "selector": "optional", "text": "string", "delay_ms": 45, "clear": false },
      "press": "key name",
      "scroll": { "selector": "optional", "x": 0, "y": 0, "dx": 0, "dy": 400, "steps": 12, "duration_ms": 400 },
      "drag": { "from": "[x,y]", "to": "[x,y]", "from_selector": "optional", "to_selector": "optional", "steps": 30, "frames_dir": "optional" },
      "eval": "JS expression",
      "wait_for": "CSS selector",
      "wait_ms": 300,
      "hide": ["CSS selector"],
      "selectors": { "box_name": "CSS selector" }
    }],
    "clips": [{
      "name": "string -> outputs <name>.mp4 and clip entry in events.json",
      "url": "optional string",
      "fps": 60,
      "mode": "realtime (CDP screencast) | step (deterministic virtual clock, 60fps smooth scroll & cursor)",
      "share_state": "bool (default false: each clip gets a fresh isolated browser context)",
      "settle_ms": 300,
      "tail_ms": 600,
      "hide": ["CSS selector"],
      "selectors": { "box_name": "CSS selector" },
      "steps": [
        { "action": "wait", "ms": 300 },
        { "action": "wait_for", "selector": "#id", "state": "visible", "timeout_ms": 15000 },
        { "action": "move", "selector": "#id", "to": "[x,y]", "duration_ms": 380 },
        { "action": "hover", "selector": "#id", "duration_ms": 340 },
        { "action": "click", "selector": "#id", "pos": "[x,y]", "move_ms": 340, "hold_ms": 60 },
        { "action": "type", "selector": "#id", "text": "query", "delay_ms": 45, "clear": false },
        { "action": "press", "key": "Enter" },
        { "action": "scroll", "selector": "#id", "x": 0, "y": 0, "dx": 0, "dy": 400, "duration_ms": 600 },
        { "action": "drag", "from_selector": "#a", "to_selector": "#b", "duration_ms": 500 },
        { "action": "eval", "script": "JS" },
        { "action": "measure", "selectors": { "box_name": "CSS selector" } }
      ]
    }]
  }
}"##;

pub const SCHEMA_TOPICS: &[&str] = &[
    "index", "example", "example:demo", "example:captions", "scene", "nodes", "shots", "camera", "audio", "effects",
    "capture", "sfx", "all",
];

pub fn scene_schema() -> Result<Value> {
    let schema = schema_for!(Scene);
    let mut val = serde_json::to_value(schema)?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "x-sfx-presets".to_string(),
            json!(crate::sfx::SFX_PRESETS),
        );
        obj.insert(
            "x-capture-spec".to_string(),
            serde_json::from_str(CAPTURE_SPEC_SCHEMA)?,
        );
    }
    Ok(val)
}

pub fn scene_schema_topic(topic: Option<&str>) -> Result<Value> {
    let raw_topic = topic.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("index");
    let lower = raw_topic.to_ascii_lowercase();

    if lower == "all" {
        return scene_schema();
    }
    if let Some(op_raw) = lower.strip_prefix("gpu:") {
        let op_trimmed = op_raw.trim();
        if op_trimmed.is_empty() {
            return Err(anyhow!(
                "specify an op name after `gpu:`, e.g. `gpu:shader`, `gpu:particles`, or `gpu:bloom`"
            ));
        }
        if let Some((canonical, alias)) = schema_guide::resolve_gpu_op(op_trimmed) {
            return Ok(build_gpu_op_schema(canonical, alias));
        }
        if let Some(detail) = query_ultrafast_op_detail(op_trimmed) {
            return Ok(build_gpu_op_schema_with_spec(op_trimmed, None, detail));
        }
        return Err(anyhow!(
            "unknown GPU op `{op_trimmed}`. Query topic `gpu` for available ops."
        ));
    }
    if lower == "capture" {
        return Ok(serde_json::from_str(CAPTURE_SPEC_SCHEMA)?);
    }
    if lower == "sfx" {
        let info = crate::sfx::sfx_catalog_info();
        let timing: Map<String, Value> = info
            .iter()
            .map(|p| (p.name.to_string(), json!([p.duration_s, p.peak_s])))
            .collect();
        let pitched: Vec<&str> = info.iter().filter(|p| p.pitched).map(|p| p.name).collect();
        let beds: Vec<&str> = info.iter().filter(|p| p.atmosphere).map(|p| p.name).collect();
        return Ok(json!({
            "topic": "sfx",
            "count": info.len(),
            "by_use": crate::sfx::sfx_catalog_by_use(),
            "timing_dur_peak_s": timing,
            "pitched": pitched,
            "atmosphere_beds": beds,
            "aliases": {
                "click": "click_soft",
                "whoosh": "whoosh_soft",
                "key": "key_tap",
                "whip": "whoosh_fast",
                "impact": "sub_hit"
            },
            "materials": crate::sfx::SFX_MATERIALS,
            "sculpt_params": {
                "pitch": "semitones (-36..36), shifts synthesis frequencies directly",
                "note": "musical note e.g. 'D4', 'F#3', 'Bb5' (stays in tune under variation)",
                "chord": "array of notes e.g. ['D3','A3','F#4'] with optional 'strum' (s)",
                "freq": "fundamental frequency in Hz (stays in tune under variation)",
                "duration": "seconds (0.008..60); atmosphere beds auto-size to out - in",
                "brightness": "0..1 spectral tilt (0.1 dark, 0.5 neutral, 0.9 crisp)",
                "damping": "0..1 resonance decay (0.1 long ring, 0.9 dry)",
                "material": "wood|glass|metal|paper|stone|water|air|tape|digital body resonator",
                "pan": "stereo -1..+1; add 'pan_to' for stereo sweep",
                "space": "0..1 stereo reverb",
                "drive": "0..1 warm saturation",
                "reverse": "bool, plays waveform backwards",
                "seed": "locks exact deterministic take",
                "vary": "0..1 hit-to-hit variation; 0 locks exact sound; repeated hits auto-vary",
                "sound_seed": "top-level scene field (int or string) to pin per-video SFX character across a series",
                "bpm": "tempo for rhythmic beds like pulse_bed",
                "peak_at": "on AudioTrack: align sound peak_s onto a marker (e.g. '@climax')"
            },
            "synth": {
                "waves": crate::sfx::SYNTH_WAVES,
                "filters": crate::sfx::SYNTH_FILTERS,
                "fields": ["wave", "freq", "freq_to", "note", "note_to", "mod_ratio", "mod_index", "modes", "filter", "cutoff", "cutoff_to", "q", "attack", "decay", "sustain", "release", "detune", "duration"],
                "layers": "array of nested SFX/synth specs with optional 'delay' (s) and 'gain'"
            },
            "when_to_use": "Sound is optional, and silent is the default. These presets are synthetic, and you cannot hear the render: over silence, toy notes (`marimba`, `kalimba`, `harp_pluck`), noise brushes (`cloth_brush`, `paper_rustle`), hums (`tape_hum`) and chains of clicks often sound cheap. Use at most 3 quiet effects on the main moments, or put them 10 to 18 dB under real music or voice (`src`). With only a few effects, leave out `mix.loudness` or use -20 to -22.",
            "examples": [
                { "sfx": "btn_rubber", "brightness": 0.4, "pan": -0.2, "in": "@tap", "gain_db": -10 },
                { "sfx": "card_slide", "duration": 0.28, "peak_at": "@reveal", "pan": -0.5, "pan_to": 0.5, "gain_db": -12 },
                { "sfx": "wood_thud", "pitch": -2, "damping": 0.7, "in": "@land", "gain_db": -8 }
            ]
        }));
    }
    if let Some(example) = schema_guide::example(&lower) {
        return Ok(example);
    }

    let full = serde_json::to_value(schema_for!(Scene))?;
    let defs = full
        .get("definitions")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("generated schema has no definitions"))?;

    let node_variants = extract_node_variants(defs);
    let node_names: Vec<&str> = node_variants.iter().map(|(k, _)| k.as_str()).collect();

    if lower == "index" {
        return Ok(json!({
            "topic": "index",
            "usage": "Start with topic `example`: it is a complete scene. Then read `scene` and `nodes`, and the name of a node type (such as `text` or `gpu`, plus `gpu:<op>` for a GPU op's params). CLI users can print the creative skill with `kino skill` (`--list`). `all` is the full JSON Schema and is very large.",
            "topics": SCHEMA_TOPICS,
            "node_types": node_names,
            "sfx_note": "Sound is optional and most videos need none. If the video needs it, run `kino schema sfx` for 172 presets grouped by use (with durations/peaks), sculpting params, `sound_seed`, and bespoke `synth`/`layers`.",
            "notation": schema_guide::legend(),
        }));
    }

    let topic_roots: Option<&[&str]> = match lower.as_str() {
        "shots" => Some(&["ShotSpec"]),
        "camera" => Some(&["CameraSpec"]),
        "audio" => Some(&["AudioTrack", "AudioMixSpec", "AudioBusSpec", "CuesSpec"]),
        "effects" => Some(&["EffectSpec"]),
        _ => None,
    };
    if let Some(roots) = topic_roots {
        let skip: &[&str] = match lower.as_str() {
            "shots" => &["CameraSpec", "AudioTrack"],
            "camera" => &["EffectSpec"],
            _ => &[],
        };
        let mut out = json!({
            "topic": lower,
            "types": schema_guide::types(roots.iter().map(|r| r.to_string()).collect(), skip, defs),
        });
        match lower.as_str() {
            "shots" => {
                out["notes"] = json!("Each shot has its own clock from 0 to its duration. Topics `camera` and `audio` describe those fields. Top-level `hud` draws over all shots.");
            }
            "audio" => {
                out["notes"] = json!("Sound is optional, and silent is the default: add `audio` when the user asks for sound, when the project has real audio (`src` music, voice or recordings), or for quiet clicks in a captured demo. Procedural `sfx` is synthetic and you cannot hear the render, so use at most 3 quiet effects, or put them 10 to 18 dB under real music or voice. Put bus settings directly under `mix` by bus name: {\"mix\": {\"loudness\": -14, \"music\": {\"gain_db\": -6, \"duck\": {\"under\": \"sfx\", \"by\": 4}}}}. Keep `loudness` -14 or -16 for mixes with music or voice; with only a few effects, omit it or use -20 to -22, or the effects become too loud. Use `sfx` (preset or sculpted object), `synth`, or `layers`, `peak_at: \"@marker\"` to align swells/risers, and top-level `sound_seed` to pin per-video SFX variation across a series. Topic `sfx` lists all 172 presets grouped by use with durations/peaks.");
                let by_use: Map<String, Value> = crate::sfx::sfx_catalog_by_use()
                    .into_iter()
                    .map(|g| (g.use_group.to_string(), json!(g.presets)))
                    .collect();
                out["sfx_by_use"] = Value::Object(by_use);
            }
            _ => {}
        }
        return Ok(out);
    }

    if lower == "scene" {
        let mut used = BTreeSet::new();
        let fields = schema_guide::fields("scene", &full, defs, &mut used);
        let skip = ["ShotSpec", "CameraSpec", "AudioMixSpec", "AudioTrack", "ClipEvents", "CuesSpec"];
        return Ok(json!({
            "topic": "scene",
            "fields": fields,
            "types": schema_guide::types(used, &skip, defs),
            "notation": schema_guide::legend(),
        }));
    }

    if lower == "nodes" {
        let mut used = BTreeSet::new();
        let common = defs
            .get("Node")
            .map(|n| schema_guide::fields("Node", n, defs, &mut used))
            .unwrap_or(Value::Null);
        used.insert("LayoutSpec".to_string());
        let by_type: Map<String, Value> = node_variants
            .iter()
            .map(|(name, schema)| {
                let names: Vec<&String> = schema
                    .get("properties")
                    .and_then(Value::as_object)
                    .map(|m| m.keys().filter(|k| *k != "type").collect())
                    .unwrap_or_default();
                (name.clone(), json!(names))
            })
            .collect();
        return Ok(json!({
            "topic": "nodes",
            "usage": "Every node has `type`, the common fields, and the fields of its type. Use a type name as the topic to see what its fields mean.",
            "common_fields": common,
            "fields_by_type": by_type,
            "types": schema_guide::types(used, &["EffectSpec"], defs),
            "notation": schema_guide::legend(),
        }));
    }

    let node_key = lower.strip_prefix("node:").unwrap_or(&lower);
    if let Some((_, variant)) = node_variants.iter().find(|(k, _)| k == node_key) {
        let mut used = BTreeSet::new();
        let fields = schema_guide::fields(node_key, variant, defs, &mut used);
        let mut res = json!({
            "topic": format!("node:{node_key}"),
            "usage": "Also accepts the common fields in topic `nodes` (id, in, out, box, opacity, transform, effects, ...).",
            "fields": fields,
            "types": schema_guide::types(used, &[], defs),
        });
        if node_key == "gpu" {
            res["gpu_ops"] = json!({
                "generators": ["shader", "feedback", "noise", "checker", "marble", "starfield", "gradient", "solid"],
                "particles_and_sim": ["particles", "swarm", "fluid", "instances"],
                "three_d": ["render3d", "mesh", "light", "camera", "pin3d", "raymarch"],
                "nature": ["sky", "clouds", "stars", "fire", "smoke", "rain", "snowfall", "water"],
                "illustrated": ["toon", "relight", "light_pool", "cast_shadow", "moon", "milky_way", "aurora", "torch", "embers", "ripples", "splashes", "lightning", "mist", "steam", "rig"],
                "compositing_and_fx": ["glass_pane", "film_look", "displace", "tile", "color_matrix", "composite", "clip_camera", "lottie", "block"],
                "tip": "Query topic `gpu:<op>` or bare `<op>` (e.g. `shader`, `particles`, `bloom`, `text_particles`, `raymarch`, `render3d`) for exact ports, parameters, and defaults of any GPU op. Wire inputs by kino node id or `$backdrop`."
            });
        }
        return Ok(res);
    }

    if let Some((canonical, alias)) = schema_guide::resolve_gpu_op(&lower) {
        return Ok(build_gpu_op_schema(canonical, alias));
    }

    Err(anyhow!(
        "unknown schema topic `{raw_topic}`. Topics: {}. Node types: {}. GPU ops: `gpu:<op>` or bare op name (e.g. `shader`, `particles`, `bloom`, `text_particles`, `raymarch`, `render3d`).",
        SCHEMA_TOPICS.join(", "),
        node_names.join(", ")
    ))
}

fn build_gpu_op_schema(op: &str, alias: Option<&str>) -> Value {
    let spec = query_ultrafast_op_detail(op)
        .unwrap_or_else(|| schema_guide::gpu_op_fallback_spec(op));
    build_gpu_op_schema_with_spec(op, alias, spec)
}

fn build_gpu_op_schema_with_spec(op: &str, alias: Option<&str>, spec: String) -> Value {
    let mut res = json!({
        "topic": format!("gpu:{op}"),
        "op": op,
        "usage": "Use inside a `{\"type\": \"gpu\", \"op\": \"...\", \"params\": {...}, \"inputs\": {...}}` node. Wire another node's id or `\"$backdrop\"` to an input port. Animated params accept kino keyframes, `@markers`, and kino eases.",
        "spec": spec,
    });
    if let Some(a) = alias {
        res["alias_from"] = json!(a);
    }
    if let Some(notes) = schema_guide::gpu_op_note(op) {
        res["kino_notes"] = json!(notes);
    }
    res
}

fn query_ultrafast_op_detail(op: &str) -> Option<String> {
    let mut candidates: Vec<std::ffi::OsString> = Vec::new();
    for env_key in ["KINO_ULTRAFAST_BIN", "ULTRAFAST_BIN"] {
        if let Some(v) = std::env::var_os(env_key) {
            if !v.is_empty() {
                candidates.push(v);
            }
        }
    }
    candidates.push(std::ffi::OsString::from("ultrafast"));
    candidates.push(std::ffi::OsString::from("uf"));
    for bin in candidates {
        if let Ok(output) = std::process::Command::new(bin).args(["ops", op]).output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn extract_node_variants(defs: &Map<String, Value>) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let Some(node_def) = defs.get("Node") else {
        return out;
    };
    let variants = node_def
        .get("oneOf")
        .or_else(|| node_def.get("anyOf"))
        .or_else(|| defs.get("NodeContent").and_then(|c| c.get("oneOf").or_else(|| c.get("anyOf"))));
    let Some(arr) = variants.and_then(Value::as_array) else {
        return out;
    };
    for item in arr {
        if let Some(t) = item
            .get("properties")
            .and_then(|p| p.get("type"))
            .and_then(|tv| tv.get("enum"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
        {
            out.push((t.to_string(), item.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_gpu_op_schema_aliases_resolve_without_colliding_with_topics() {
        for (query, expected_op) in [
            ("shader", "shader"),
            ("particles", "particles"),
            ("bloom", "bloom"),
            ("text_particles", "swarm"),
            ("raymarch", "raymarch"),
            ("render3d", "render3d"),
            ("gpu:shader", "shader"),
            ("gpu:particles", "particles"),
            ("gpu:text_particles", "swarm"),
        ] {
            let val = scene_schema_topic(Some(query)).unwrap_or_else(|e| panic!("topic `{query}` failed: {e}"));
            assert_eq!(val["topic"].as_str(), Some(format!("gpu:{expected_op}").as_str()));
            assert_eq!(val["op"].as_str(), Some(expected_op));
            assert!(val["spec"].as_str().is_some_and(|s| !s.is_empty()));
        }

        let shader = scene_schema_topic(Some("shader")).unwrap();
        let notes = shader["kino_notes"].as_str().unwrap();
        assert!(notes.contains("bloom"));
        assert!(notes.contains("grade"));
        assert!(notes.contains("in0"));
        assert!(notes.contains("gpu:particles"));
        assert!(notes.contains("text_particles"));

        let tp = scene_schema_topic(Some("text_particles")).unwrap();
        assert_eq!(tp["alias_from"].as_str(), Some("text_particles"));

        assert_eq!(scene_schema_topic(Some("camera")).unwrap()["topic"].as_str(), Some("camera"));
        assert_eq!(scene_schema_topic(Some("audio")).unwrap()["topic"].as_str(), Some("audio"));
        assert_eq!(scene_schema_topic(Some("video")).unwrap()["topic"].as_str(), Some("node:video"));
        assert_eq!(scene_schema_topic(Some("image")).unwrap()["topic"].as_str(), Some("node:image"));
        assert_eq!(scene_schema_topic(Some("text")).unwrap()["topic"].as_str(), Some("node:text"));

        let img_fields = scene_schema_topic(Some("image")).unwrap();
        let img_filter = img_fields["fields"]["filter"].as_str().unwrap();
        assert!(img_filter.contains("linear|nearest"));
        assert!(img_filter.contains("pixel art"));

        let vid_fields = scene_schema_topic(Some("video")).unwrap();
        let vid_filter = vid_fields["fields"]["filter"].as_str().unwrap();
        assert!(vid_filter.contains("linear|nearest"));
        assert!(vid_filter.contains("pixel art"));

        assert!(scene_schema_topic(Some("does_not_exist")).is_err());
        assert!(scene_schema_topic(Some("gpu:")).is_err());
    }
}
