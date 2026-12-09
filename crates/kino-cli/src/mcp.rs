use crate::compare::render_compare;
use crate::{eval_cli_time as eval_time, load_scene, parent_dir};
use anyhow::{anyhow, Result};
use base64::Engine;
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{
    analyze_rhythm, check_scene, diff_scenes, generate_spark, inspect_scene, resolve_scene,
    scene_schema, Backend, FrameOptions, RenderOptions, SheetOptions,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
pub struct FontInfo {
    pub id: &'static str,
    pub family: &'static str,
    pub class: &'static str,
    pub weights: &'static str,
    pub use_for: &'static str,
}

pub fn font_catalog() -> Vec<FontInfo> {
    vec![
        FontInfo {
            id: "ultrafast:display",
            family: "Fraunces",
            class: "serif",
            weights: "100-900",
            use_for: "soft old-style display serif: hero headlines, big numbers, warm editorial",
        },
        FontInfo {
            id: "ultrafast:serif",
            family: "Instrument Serif",
            class: "serif",
            weights: "400 only",
            use_for: "condensed editorial serif: headlines, pull quotes, *italic* accents",
        },
        FontInfo {
            id: "ultrafast:sans",
            family: "Geist",
            class: "sans",
            weights: "100-900",
            use_for: "neutral grotesk (default): body, UI, captions, labels",
        },
        FontInfo {
            id: "ultrafast:wide",
            family: "Unbounded",
            class: "sans",
            weights: "200-900",
            use_for: "wide geometric display sans: loud short words, stats, posters",
        },
        FontInfo {
            id: "ultrafast:mono",
            family: "Geist Mono",
            class: "mono",
            weights: "100-900",
            use_for: "monospace: telemetry, code, counters, tracked uppercase labels",
        },
    ]
}

pub fn run_mcp_stdio() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        if id.is_none() {
            continue;
        }
        let id = id.unwrap();

        let response = match handle_request(method, &params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(err) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32000, "message": err.to_string() }
            }),
        };

        writeln!(out, "{}", serde_json::to_string(&response)?)?;
        out.flush()?;
    }
    Ok(())
}

fn handle_request(method: &str, params: &Value) -> Result<Value> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "kino", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("missing tool name"))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            call_tool(name, &args)
        }
        _ => Err(anyhow!("unknown method `{method}`")),
    }
}

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "kino_check",
            "description": "Validate a scene file; errors and warnings with fix hints.",
            "inputSchema": {
                "type": "object",
                "required": ["scene"],
                "properties": {
                    "scene": { "type": "string" }
                }
            }
        },
        {
            "name": "kino_inspect",
            "description": "Node boxes and text overlaps at a time, rhythm report, or diff_with another scene.",
            "inputSchema": {
                "type": "object",
                "required": ["scene"],
                "properties": {
                    "scene": { "type": "string" },
                    "at": { "type": "string" },
                    "node": { "type": "string" },
                    "rhythm": { "type": "boolean" },
                    "diff_with": { "type": "string" }
                }
            }
        },
        {
            "name": "kino_preview",
            "description": "PNG: one frame (at), contact sheet (frames), or side-by-side (compare paths).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scene": { "type": "string" },
                    "at": { "type": "string" },
                    "frames": { "type": "integer" },
                    "compare": { "type": "array", "items": { "type": "string" } },
                    "size": { "type": "string" }
                }
            }
        },
        {
            "name": "kino_render",
            "description": "Export to MP4, MOV, WebM or GIF.",
            "inputSchema": {
                "type": "object",
                "required": ["scene", "out"],
                "properties": {
                    "scene": { "type": "string" },
                    "out": { "type": "string" },
                    "quality": { "type": "string" },
                    "codec": { "type": "string" },
                    "size": { "type": "string" },
                    "fps": { "type": "number" }
                }
            }
        },
        {
            "name": "kino_utils",
            "description": "schema | spark (creative constraints) | fonts (bundled faces) | beats (audio grid) | info",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["schema", "spark", "fonts", "beats", "info"] },
                    "seed": { "type": "integer" },
                    "audio": { "type": "string" }
                }
            }
        }
    ])
}

fn call_tool(name: &str, args: &Value) -> Result<Value> {
    match name {
        "kino_check" => {
            let path = req_str(args, "scene")?;
            let scene = load_scene(Path::new(path))?;
            let report = check_scene(&scene);
            text_result(&serde_json::to_string_pretty(&report)?)
        }
        "kino_inspect" => {
            let path = Path::new(req_str(args, "scene")?);
            let scene = load_scene(path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;

            if let Some(other_path) = args.get("diff_with").and_then(Value::as_str) {
                let other = load_scene(Path::new(other_path))?;
                let other_res = resolve_scene(&other).map_err(|e| anyhow!("{e}"))?;
                let report = diff_scenes(&other_res, &resolved);
                return text_result(&serde_json::to_string_pretty(&report)?);
            }

            if args.get("rhythm").and_then(Value::as_bool).unwrap_or(false) {
                let report = analyze_rhythm(&resolved);
                return text_result(&serde_json::to_string_pretty(&report)?);
            }

            let at_str = args.get("at").and_then(Value::as_str).unwrap_or("0");
            let t = eval_time(at_str, &scene)?;
            let node = args.get("node").and_then(Value::as_str);
            let report = inspect_scene(&resolved, t, node);
            text_result(&serde_json::to_string_pretty(&report)?)
        }
        "kino_preview" => {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let tmp = std::env::temp_dir().join(format!(
                "kino_mcp_preview_{}_{}.png",
                std::process::id(),
                stamp
            ));

            let meta_text = if let Some(arr) = args.get("compare").and_then(Value::as_array) {
                let paths: Vec<PathBuf> = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect();
                let at_str = args.get("at").and_then(Value::as_str).unwrap_or("1.5s");
                let size = args
                    .get("size")
                    .and_then(Value::as_str)
                    .unwrap_or("640x360");
                let res = render_compare(&paths, at_str, size, &tmp)?;
                serde_json::to_string(&res)?
            } else {
                let path = Path::new(req_str(args, "scene")?);
                let scene = load_scene(path)?;
                let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
                let base_dir = parent_dir(path);
                let backend = UltrafastBackend::discover();

                if let Some(frames) = args.get("frames").and_then(Value::as_u64) {
                    let res = backend.render_sheet(
                        &resolved,
                        &tmp,
                        &SheetOptions {
                            count: frames.clamp(1, 64) as usize,
                            times: None,
                            columns: None,
                            base_dir,
                        },
                    )?;
                    serde_json::to_string(&res)?
                } else {
                    let at_str = args.get("at").and_then(Value::as_str).unwrap_or("0");
                    let t = eval_time(at_str, &scene)?;
                    let size = args
                        .get("size")
                        .and_then(Value::as_str)
                        .unwrap_or("960x540")
                        .to_string();
                    let res = backend.render_frame(
                        &resolved,
                        &tmp,
                        &FrameOptions {
                            at: t,
                            size: Some(size),
                            alpha: false,
                            base_dir,
                        },
                    )?;
                    serde_json::to_string(&res)?
                }
            };

            let bytes = std::fs::read(&tmp)?;
            let _ = std::fs::remove_file(&tmp);
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            Ok(json!({
                "content": [
                    { "type": "image", "data": encoded, "mimeType": "image/png" },
                    { "type": "text", "text": meta_text }
                ]
            }))
        }
        "kino_render" => {
            let path = Path::new(req_str(args, "scene")?);
            let out = Path::new(req_str(args, "out")?);
            let scene = load_scene(path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let base_dir = parent_dir(path);
            let backend = UltrafastBackend::discover();
            let res = backend.render_video(
                &resolved,
                out,
                &RenderOptions {
                    quality: args
                        .get("quality")
                        .and_then(Value::as_str)
                        .unwrap_or("standard")
                        .to_string(),
                    size: args.get("size").and_then(Value::as_str).map(str::to_string),
                    fps: args.get("fps").and_then(Value::as_f64),
                    codec: args.get("codec").and_then(Value::as_str).map(str::to_string),
                    alpha: false,
                    base_dir,
                },
            )?;
            text_result(&serde_json::to_string_pretty(&res)?)
        }
        "kino_utils" => {
            let action = req_str(args, "action")?;
            match action {
                "schema" => {
                    let s = scene_schema()?;
                    text_result(&serde_json::to_string(&s)?)
                }
                "spark" => {
                    let seed = args.get("seed").and_then(Value::as_u64).unwrap_or_else(|| {
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs()
                    });
                    text_result(&serde_json::to_string_pretty(&generate_spark(seed))?)
                }
                "beats" => {
                    let audio = req_str(args, "audio")?;
                    let backend = UltrafastBackend::discover();
                    let beats = backend.extract_beats(Path::new(audio))?;
                    text_result(&serde_json::to_string_pretty(&beats)?)
                }
                "fonts" => text_result(&serde_json::to_string(&font_catalog())?),
                "info" => {
                    let backend = UltrafastBackend::discover();
                    text_result(&serde_json::to_string_pretty(&backend.info())?)
                }
                other => Err(anyhow!("unknown kino_utils action `{other}`")),
            }
        }
        other => Err(anyhow!("unknown tool `{other}`")),
    }
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("missing required string parameter `{key}`"))
}

fn text_result(text: &str) -> Result<Value> {
    Ok(json!({
        "content": [{ "type": "text", "text": text }]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_schema_stays_compact() {
        let tools = tool_definitions();
        let list = tools.as_array().unwrap();
        assert!(list.len() <= 5);
        let bytes = serde_json::to_string(&tools).unwrap().len();
        assert!(bytes <= 1500, "tools/list schema grew to {bytes} bytes");
    }

    #[test]
    fn fonts_action_lists_all_bundled_faces() {
        let res = call_tool("kino_utils", &json!({ "action": "fonts" })).unwrap();
        let text = res["content"][0]["text"].as_str().unwrap();
        let fonts: Value = serde_json::from_str(text).unwrap();
        let ids: Vec<&str> = fonts
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["id"].as_str().unwrap())
            .collect();
        for id in ["ultrafast:display", "ultrafast:serif", "ultrafast:sans", "ultrafast:wide", "ultrafast:mono"] {
            assert!(ids.contains(&id), "missing {id}");
        }
        let display = font_catalog().into_iter().find(|f| f.id == "ultrafast:display").unwrap();
        assert_eq!(display.class, "serif");
    }
}
