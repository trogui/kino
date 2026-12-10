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

pub fn scene_schema() -> anyhow::Result<Value> {
    let schema = schema_for!(Scene);
    Ok(serde_json::to_value(schema)?)
}
