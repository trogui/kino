use crate::scene::{parse_scene, Scene};
use anyhow::{anyhow, Result};
use schemars::schema_for;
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
  "description": "Input JSON schema for `kino capture <spec.json>`",
  "properties": {
    "url": "string (required)",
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
    "index", "scene", "shots", "camera", "audio", "effects", "nodes", "capture", "sfx", "all",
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
    if lower == "capture" {
        return Ok(serde_json::from_str(CAPTURE_SPEC_SCHEMA)?);
    }
    if lower == "sfx" {
        return Ok(json!({
            "categories": crate::sfx::sfx_catalog_by_category(),
            "presets": crate::sfx::sfx_catalog_info(),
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
                "note": "musical note e.g. 'D4', 'F#3', 'Bb5'",
                "chord": "array of notes e.g. ['D3','A3','F#4'] with optional 'strum' (seconds)",
                "freq": "fundamental frequency in Hz",
                "duration": "length in seconds (0.008..60); atmosphere beds auto-size to out - in",
                "brightness": "0..1 spectral tilt (0.1 dark/warm, 0.5 neutral, 0.9 crisp/airy)",
                "damping": "0..1 resonance decay (0.1 long ring, 0.9 dry/dead)",
                "material": "wood|glass|metal|paper|stone|water|air|tape|digital body resonator",
                "pan": "stereo position -1 (left) to +1 (right); add 'pan_to' for stereo sweep",
                "space": "0..1 stereo room/hall reverb",
                "drive": "0..1 warm saturation/grit",
                "reverse": "bool, plays synthesized waveform backwards",
                "seed": "deterministic variation seed",
                "vary": "0..1 micro-variation; repeated unseeded foley hits auto-vary subtly",
                "bpm": "tempo for rhythmic beds like pulse_bed",
                "peak_at": "on AudioTrack: align sound peak_s directly onto a marker (e.g. '@climax')"
            },
            "synth": {
                "waves": crate::sfx::SYNTH_WAVES,
                "filters": crate::sfx::SYNTH_FILTERS,
                "fields": ["wave", "freq", "freq_to", "note", "note_to", "mod_ratio", "mod_index", "modes", "filter", "cutoff", "cutoff_to", "q", "attack", "decay", "sustain", "release", "detune", "duration"],
                "layers": "array of nested SFX/synth specs with optional 'delay' (s) and 'gain'"
            },
            "examples": [
                { "sfx": "wood_tap", "pitch": -3, "brightness": 0.4, "pan": -0.35, "space": 0.2, "in": "@hit" },
                { "sfx": "reverse_swell", "duration": 0.9, "peak_at": "@climax", "pan": -0.6, "pan_to": 0.6 },
                { "sfx": "pluck", "chord": ["D3", "A3", "F#4"], "strum": 0.045, "space": 0.35, "in": "@reveal" },
                { "sfx": "ocean", "in": 0.0, "out": 8.0, "volume": 0.35 },
                { "synth": { "wave": "fm", "note": "A4", "mod_ratio": 2.756, "mod_index": 3.5, "duration": 0.7 }, "space": 0.3, "in": "@ping" }
            ]
        }));
    }

    let full = serde_json::to_value(schema_for!(Scene))?;
    let defs = full
        .get("definitions")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("generated schema has no definitions"))?;

    let node_variants = extract_node_variants(defs);
    let effect_names = extract_tagged_names(defs.get("EffectSpec"));

    if lower == "index" {
        let top_fields: Vec<String> = full
            .get("properties")
            .and_then(Value::as_object)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        let node_names: Vec<String> = node_variants.iter().map(|(k, _)| k.clone()).collect();
        return Ok(json!({
            "topic": "index",
            "usage": "Run `kino schema <topic>` (or `kino schema node:<type>`) for compact sub-schemas, or `kino schema all` for the full JSON Schema.",
            "topics": SCHEMA_TOPICS,
            "top_level_fields": top_fields,
            "node_types": node_names,
            "effects": effect_names,
            "sfx_categories": crate::sfx::sfx_catalog_by_category(),
            "sfx_note": "Run `kino schema sfx` for durations, peak times, sculpting params (pitch/note/chord/duration/brightness/material/pan/space/peak_at), and bespoke `synth`/`layers`.",
        }));
    }

    if lower == "scene" {
        let picked = pick_defs(
            defs,
            &[
                "Canvas",
                "MotionBlurSpec",
                "SceneMeta",
                "TreatmentMeta",
                "SparkMeta",
                "TargetsFileSpec",
                "FillSpec",
            ],
        );
        return Ok(json!({
            "topic": "scene",
            "properties": full.get("properties").cloned().unwrap_or(Value::Null),
            "required": full.get("required").cloned().unwrap_or(Value::Null),
            "definitions": picked,
        }));
    }

    if lower == "shots" {
        let picked = pick_defs(
            defs,
            &["ShotSpec", "ShotTransition", "TransitionKind", "FillSpec"],
        );
        return Ok(json!({
            "topic": "shots",
            "notes": "Each shot has its own local 0..duration clock, camera, background, nodes, audio, and incoming transition. Top-level `hud` renders screen-space overlays across all shots.",
            "definitions": picked,
        }));
    }

    if lower == "camera" {
        let picked = pick_defs(
            defs,
            &["CameraSpec", "CameraFrameKey", "CameraFollowSpec", "TargetRect"],
        );
        return Ok(json!({
            "topic": "camera",
            "definitions": picked,
        }));
    }

    if lower == "audio" {
        let picked = pick_defs(
            defs,
            &[
                "AudioTrack",
                "SfxSpec",
                "SfxParams",
                "SynthSpec",
                "AudioMixSpec",
                "AudioBusSpec",
                "AudioDuckSpec",
                "CuesSpec",
            ],
        );
        return Ok(json!({
            "topic": "audio",
            "notes": "Bus configs sit directly under `mix` by bus name (not `mix.buses`). Use `sfx` (preset string or sculpted object), `synth`, or `layers` on audio tracks, shot transitions, and pointers. Use `peak_at: \"@marker\"` to align swells/risers/whooshes by peak time; atmosphere beds auto-size to `out - in`. Run `kino schema sfx` for full preset catalog with durations and peak times.",
            "sfx_categories": crate::sfx::sfx_catalog_by_category(),
            "definitions": picked,
        }));
    }

    if lower == "effects" {
        let picked = pick_defs(
            defs,
            &[
                "EffectSpec",
                "FillSpec",
                "GradientSpec",
                "GradientKind",
                "GradientStop",
                "StrokeSpec",
                "GlassSpec",
                "MaskSpec",
                "MaskMode",
            ],
        );
        return Ok(json!({
            "topic": "effects",
            "effects": effect_names,
            "definitions": picked,
        }));
    }

    if lower == "nodes" {
        let common_props = defs
            .get("Node")
            .and_then(|v| v.get("properties"))
            .cloned()
            .unwrap_or(Value::Null);
        let mut variants_summary = Map::new();
        for (name, schema) in &node_variants {
            let fields: Vec<String> = schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|m| m.keys().filter(|k| *k != "type").cloned().collect())
                .unwrap_or_default();
            variants_summary.insert(name.clone(), json!(fields));
        }
        let picked = pick_defs(
            defs,
            &[
                "BoxSpec",
                "TransformSpec",
                "BlendMode",
                "LayoutSpec",
                "DisplayMode",
                "FlexDirection",
                "Align",
                "Justify",
                "PaddingSpec",
                "Ease",
                "NamedEase",
            ],
        );
        return Ok(json!({
            "topic": "nodes",
            "tip": "Run `kino schema <node_type>` (e.g. `kino schema pointer` or `kino schema window_frame`) for full details on one node type.",
            "common_node_fields": common_props,
            "node_variants": variants_summary,
            "definitions": picked,
        }));
    }

    let node_key = lower.strip_prefix("node:").unwrap_or(&lower);
    if let Some((_, variant_schema)) = node_variants.iter().find(|(k, _)| k == node_key) {
        let mut refs = BTreeSet::new();
        collect_refs(variant_schema, &mut refs);
        let mut extra = Map::new();
        let mut queue: Vec<String> = refs.into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(name) = queue.pop() {
            if !seen.insert(name.clone()) || name == "Node" || name == "NodeContent" {
                continue;
            }
            if let Some(def) = defs.get(&name) {
                let mut sub = BTreeSet::new();
                collect_refs(def, &mut sub);
                for s in sub {
                    if !seen.contains(&s) {
                        queue.push(s);
                    }
                }
                extra.insert(name, def.clone());
            }
        }
        let mut res = json!({
            "topic": format!("node:{node_key}"),
            "schema": variant_schema,
            "definitions": extra,
        });
        if node_key == "gpu" {
            res["gpu_ops"] = json!({
                "generators": ["shader", "feedback", "noise", "checker", "marble", "starfield", "gradient", "solid"],
                "particles_and_sim": ["particles", "swarm", "fluid", "instances"],
                "three_d": ["raymarch", "mesh", "light", "camera", "render3d", "pin3d"],
                "nature": ["sky", "clouds", "stars", "fire", "smoke", "rain", "snowfall", "water"],
                "illustrated": ["toon", "relight", "light_pool", "cast_shadow", "moon", "milky_way", "aurora", "torch", "embers", "ripples", "splashes", "lightning", "mist", "steam", "rig"],
                "compositing_and_fx": ["glass_pane", "film_look", "displace", "tile", "color_matrix", "composite", "clip_camera", "lottie", "block"],
                "tip": "Run `ultrafast ops <op>` for exact ports, parameters, and defaults of any GPU op. Wire inputs by kino node id or `$backdrop`."
            });
        }
        return Ok(res);
    }

    Err(anyhow!(
        "unknown schema topic `{raw_topic}`. Valid topics: {} or a node type (e.g. `pointer`, `window_frame`, `text`, `captions`, `video`).",
        SCHEMA_TOPICS.join(", ")
    ))
}

fn pick_defs(defs: &Map<String, Value>, names: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    for &name in names {
        if let Some(v) = defs.get(name) {
            out.insert(name.to_string(), v.clone());
        }
    }
    out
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

fn extract_tagged_names(spec: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(arr) = spec
        .and_then(|s| s.get("oneOf").or_else(|| s.get("anyOf")))
        .and_then(Value::as_array)
    else {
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
            out.push(t.to_string());
        }
    }
    out
}

fn collect_refs(val: &Value, out: &mut BTreeSet<String>) {
    match val {
        Value::Object(map) => {
            if let Some(r) = map.get("$ref").and_then(Value::as_str) {
                if let Some(name) = r.strip_prefix("#/definitions/") {
                    out.insert(name.to_string());
                }
            }
            for v in map.values() {
                collect_refs(v, out);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                collect_refs(v, out);
            }
        }
        _ => {}
    }
}
