use crate::scene::Scene;
use schemars::schema_for;
use serde_json::Value;

pub fn format_scene(scene: &Scene) -> anyhow::Result<String> {
    let mut s = serde_json::to_string_pretty(scene)?;
    s.push('\n');
    Ok(s)
}

pub fn scene_schema() -> anyhow::Result<Value> {
    let schema = schema_for!(Scene);
    Ok(serde_json::to_value(schema)?)
}
