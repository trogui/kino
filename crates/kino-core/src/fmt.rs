use crate::scene::{parse_scene, Scene};
use schemars::schema_for;
use serde_json::Value;

pub fn format_scene(scene: &Scene) -> anyhow::Result<String> {
    let mut s = serde_json::to_string_pretty(scene)?;
    s.push('\n');
    Ok(s)
}

pub fn format_scene_raw(raw: &str) -> anyhow::Result<String> {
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

pub fn scene_schema() -> anyhow::Result<Value> {
    let schema = schema_for!(Scene);
    let mut val = serde_json::to_value(schema)?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "x-sfx-presets".to_string(),
            serde_json::json!(crate::sfx::SFX_PRESETS),
        );
        obj.insert(
            "x-capture-spec".to_string(),
            serde_json::from_str(CAPTURE_SPEC_SCHEMA)?,
        );
    }
    Ok(val)
}
