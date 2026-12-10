use crate::capture::run_capture;
use crate::compare::{
    convert_to_greyscale_thumb, default_preview_size, render_compare, thumb_render_size,
    verify_loop,
};
use crate::visual::analyze_visual_rhythm;
use crate::{
    default_history_path, eval_cli_time as eval_time, history_path_for_scene, load_scene,
    parent_dir, run_full_check,
};
use anyhow::{anyhow, Result};
use base64::Engine;
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{
    analyze_rhythm, analyze_slop, append_history, diff_scenes, fingerprint_scene,
    generate_spark_with_options, history_spark_stats, inspect_scene, load_history, resolve_scene,
    scene_schema_topic, strip_text_nodes, Backend, FrameOptions, RenderOptions, SheetOptions,
    SparkOptions,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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
            Err(e) => {
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                writeln!(out, "{}", serde_json::to_string(&resp)?)?;
                out.flush()?;
                continue;
            }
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
            match call_tool(name, &args) {
                Ok(v) => Ok(v),
                Err(err) => Ok(json!({
                    "content": [{ "type": "text", "text": err.to_string() }],
                    "isError": true
                })),
            }
        }
        _ => Err(anyhow!("unknown method `{method}`")),
    }
}

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "kino_check",
            "description": "Check",
            "inputSchema": {
                "type": "object",
                "required": ["scene"],
                "properties": {
                    "scene": { "type": "string" },
                    "taste": { "type": "boolean" }
                }
            }
        },
        {
            "name": "kino_inspect",
            "description": "Inspect",
            "inputSchema": {
                "type": "object",
                "required": ["scene"],
                "properties": {
                    "scene": { "type": "string" },
                    "at": { "type": "string" },
                    "node": { "type": "string" },
                    "rhythm": { "type": "boolean" },
                    "visual": { "type": "boolean" },
                    "samples": { "type": "integer" },
                    "diff_with": { "type": "string" }
                }
            }
        },
        {
            "name": "kino_preview",
            "description": "Preview",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scene": { "type": "string" },
                    "at": { "type": "string" },
                    "frames": { "type": "integer" },
                    "cols": { "type": "integer" },
                    "compare": { "type": "array", "items": { "type": "string" } },
                    "size": { "type": "string" },
                    "out": { "type": "string" },
                    "mute": { "type": "boolean" },
                    "thumb": { "type": "boolean" },
                    "distance": { "type": "boolean" },
                    "loop": { "type": "boolean" },
                    "image": { "type": "boolean" }
                }
            }
        },
        {
            "name": "kino_render",
            "description": "Render",
            "inputSchema": {
                "type": "object",
                "required": ["scene", "out"],
                "properties": {
                    "scene": { "type": "string" },
                    "out": { "type": "string" },
                    "quality": { "type": "string" },
                    "codec": { "type": "string" },
                    "size": { "type": "string" },
                    "fps": { "type": "number" },
                    "crf": { "type": "integer" },
                    "bitrate": { "type": "string" },
                    "max_bitrate": { "type": "string" },
                    "workers": { "type": "string" },
                    "keep_parts": { "type": "boolean" },
                    "alpha": { "type": "boolean" }
                }
            }
        },
        {
            "name": "kino_utils",
            "description": "Utils",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["schema", "spark", "fingerprint", "slop", "fonts", "beats", "capture", "sfx", "info"] },
                    "topic": { "type": "string" },
                    "scene": { "type": "string" },
                    "spec": { "type": "string" },
                    "out": { "type": "string" },
                    "seed": { "type": "integer" },
                    "duration": { "type": "number" },
                    "has_asset": { "type": "boolean" },
                    "has_audio": { "type": "boolean" },
                    "audio": { "type": "string" }
                }
            }
        }
    ])
}

fn call_tool(name: &str, args: &Value) -> Result<Value> {
    let started = Instant::now();
    match name {
        "kino_check" => {
            let path = Path::new(req_str(args, "scene")?);
            let taste = args.get("taste").and_then(Value::as_bool).unwrap_or(false);
            let scene = load_scene(path)?;
            let hpath = history_path_for_scene(path);
            let report = run_full_check(path, &scene, taste, Some(&hpath), true);
            json_result(serde_json::to_value(&report)?, started.elapsed().as_millis() as u64)
        }
        "kino_inspect" => {
            let path = Path::new(req_str(args, "scene")?);
            let scene = load_scene(path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;

            if let Some(other_path) = args.get("diff_with").and_then(Value::as_str) {
                let other = load_scene(Path::new(other_path))?;
                let other_res = resolve_scene(&other).map_err(|e| anyhow!("{e}"))?;
                let report = diff_scenes(&other_res, &resolved);
                return json_result(serde_json::to_value(&report)?, started.elapsed().as_millis() as u64);
            }

            if args.get("visual").and_then(Value::as_bool).unwrap_or(false) {
                let samples = args
                    .get("samples")
                    .and_then(Value::as_u64)
                    .unwrap_or(36) as usize;
                let report = analyze_visual_rhythm(&resolved, &parent_dir(path), samples)?;
                return json_result(serde_json::to_value(&report)?, started.elapsed().as_millis() as u64);
            }

            if args.get("rhythm").and_then(Value::as_bool).unwrap_or(false) {
                let report = analyze_rhythm(&resolved);
                return json_result(serde_json::to_value(&report)?, started.elapsed().as_millis() as u64);
            }

            let at_str = args.get("at").and_then(Value::as_str).unwrap_or("0");
            let t = eval_time(at_str, &scene)?;
            let node = args.get("node").and_then(Value::as_str);
            let report = inspect_scene(&resolved, t, node);
            json_result(serde_json::to_value(&report)?, started.elapsed().as_millis() as u64)
        }
        "kino_preview" => {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let explicit_out = args.get("out").and_then(Value::as_str).map(PathBuf::from);
            let include_image = args
                .get("image")
                .or_else(|| args.get("include_image"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let out_path = explicit_out.clone().unwrap_or_else(|| {
                std::env::temp_dir().join(format!(
                    "kino_mcp_preview_{}_{}.png",
                    std::process::id(),
                    stamp
                ))
            });
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }

            let meta_text = if args.get("loop").and_then(Value::as_bool).unwrap_or(false) {
                let path = Path::new(req_str(args, "scene")?);
                let size = args
                    .get("size")
                    .and_then(Value::as_str)
                    .unwrap_or("960x540");
                let res = verify_loop(path, size, Some(&out_path))?;
                serde_json::to_string(&res)?
            } else if let Some(arr) = args.get("compare").and_then(Value::as_array) {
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
                let distance = args
                    .get("distance")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = render_compare(&paths, at_str, size, &out_path, distance)?;
                serde_json::to_string(&res)?
            } else {
                let path = Path::new(req_str(args, "scene")?);
                let scene = load_scene(path)?;
                let mut resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
                let mute = args.get("mute").and_then(Value::as_bool).unwrap_or(false);
                let thumb = args.get("thumb").and_then(Value::as_bool).unwrap_or(false);
                let cols = args
                    .get("cols")
                    .and_then(Value::as_u64)
                    .map(|c| c.clamp(1, 16) as usize);
                if mute {
                    strip_text_nodes(&mut resolved);
                }
                let base_dir = parent_dir(path);
                let backend = UltrafastBackend::discover();
                let at_raw = args.get("at").and_then(Value::as_str);

                if let Some(at_str) = at_raw.filter(|s| s.contains(',')) {
                    let mut times = Vec::new();
                    for part in at_str.split(',') {
                        let p = part.trim();
                        if !p.is_empty() {
                            times.push(eval_time(p, &scene)?);
                        }
                    }
                    let count = times.len().max(1);
                    let res = backend.render_sheet(
                        &resolved,
                        &out_path,
                        &SheetOptions {
                            count,
                            times: Some(times),
                            columns: cols,
                            base_dir,
                        },
                    )?;
                    serde_json::to_string(&res)?
                } else if let Some(frames) = args.get("frames").and_then(Value::as_u64) {
                    let res = backend.render_sheet(
                        &resolved,
                        &out_path,
                        &SheetOptions {
                            count: frames.clamp(1, 64) as usize,
                            times: None,
                            columns: cols,
                            base_dir,
                        },
                    )?;
                    serde_json::to_string(&res)?
                } else {
                    let at_str = at_raw.unwrap_or("0");
                    let t = eval_time(at_str, &scene)?;
                    let size = if thumb {
                        thumb_render_size(scene.canvas.width, scene.canvas.height)
                    } else {
                        args.get("size")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                default_preview_size(scene.canvas.width, scene.canvas.height)
                            })
                    };
                    let res = backend.render_frame(
                        &resolved,
                        &out_path,
                        &FrameOptions {
                            at: t,
                            size: Some(size),
                            alpha: false,
                            base_dir,
                        },
                    )?;
                    if thumb {
                        convert_to_greyscale_thumb(&out_path, 160, 90)?;
                    }
                    serde_json::to_string(&res)?
                }
            };

            let keep_file = explicit_out.is_some() || !include_image;
            if include_image {
                let bytes = std::fs::read(&out_path)?;
                if !keep_file {
                    let _ = std::fs::remove_file(&out_path);
                }
                let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
                Ok(json!({
                    "content": [
                        { "type": "image", "data": encoded, "mimeType": "image/png" },
                        { "type": "text", "text": meta_text }
                    ]
                }))
            } else {
                Ok(json!({
                    "content": [
                        { "type": "text", "text": meta_text }
                    ]
                }))
            }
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
                    crf: args
                        .get("crf")
                        .and_then(Value::as_u64)
                        .and_then(|v| u8::try_from(v).ok()),
                    bitrate: args.get("bitrate").and_then(Value::as_str).map(str::to_string),
                    max_bitrate: args
                        .get("max_bitrate")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    workers: args
                        .get("workers")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    keep_parts: args
                        .get("keep_parts")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    alpha: args.get("alpha").and_then(Value::as_bool).unwrap_or(false),
                    base_dir,
                },
            )?;
            let fp = fingerprint_scene(&resolved);
            let _ = append_history(&history_path_for_scene(path), &path.display().to_string(), &fp);
            text_result(&serde_json::to_string_pretty(&res)?)
        }
        "kino_utils" => {
            let action = req_str(args, "action")?;
            match action {
                "schema" => {
                    let topic = args.get("topic").and_then(Value::as_str);
                    let s = scene_schema_topic(topic)?;
                    text_result(&serde_json::to_string(&s)?)
                }
                "spark" => {
                    let seed = args.get("seed").and_then(Value::as_u64).unwrap_or_else(|| {
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs()
                    });
                    let hpath = args
                        .get("scene")
                        .and_then(Value::as_str)
                        .map(|s| history_path_for_scene(Path::new(s)))
                        .unwrap_or_else(default_history_path);
                    let entries = load_history(&hpath);
                    let (recent_ids, history_counts) = history_spark_stats(&entries);
                    let opts = SparkOptions {
                        seed,
                        duration: args.get("duration").and_then(Value::as_f64),
                        has_asset: args
                            .get("has_asset")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        has_audio: args
                            .get("has_audio")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        max_cost: 5,
                        recent_ids,
                        history_counts,
                    };
                    json_result(
                        serde_json::to_value(&generate_spark_with_options(&opts))?,
                        started.elapsed().as_millis() as u64,
                    )
                }
                "fingerprint" => {
                    let path = Path::new(req_str(args, "scene")?);
                    let scene = load_scene(path)?;
                    let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
                    json_result(
                        serde_json::to_value(&fingerprint_scene(&resolved))?,
                        started.elapsed().as_millis() as u64,
                    )
                }
                "slop" => {
                    let path = Path::new(req_str(args, "scene")?);
                    let scene = load_scene(path)?;
                    let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
                    json_result(
                        serde_json::to_value(&analyze_slop(&resolved))?,
                        started.elapsed().as_millis() as u64,
                    )
                }
                "beats" => {
                    let audio = req_str(args, "audio")?;
                    let backend = UltrafastBackend::discover();
                    let beats = backend.extract_beats(Path::new(audio))?;
                    json_result(beats, started.elapsed().as_millis() as u64)
                }
                "capture" => {
                    let spec = Path::new(req_str(args, "spec")?);
                    let out = args.get("out").and_then(Value::as_str).map(Path::new);
                    let rep = run_capture(spec, out)?;
                    json_result(serde_json::to_value(&rep)?, started.elapsed().as_millis() as u64)
                }
                "sfx" => text_result(&serde_json::to_string(&kino_core::SFX_PRESETS)?),
                "fonts" => text_result(&serde_json::to_string(&font_catalog())?),
                "info" => {
                    let backend = UltrafastBackend::discover();
                    json_result(
                        serde_json::to_value(&backend.info())?,
                        started.elapsed().as_millis() as u64,
                    )
                }
                other => Err(anyhow!("unknown kino_utils action `{other}`")),
            }
        }
        other => Err(anyhow!("unknown tool `{other}`")),
    }
}

fn json_result(mut val: Value, elapsed_ms: u64) -> Result<Value> {
    if let Some(obj) = val.as_object_mut() {
        obj.entry("elapsed_ms".to_string())
            .or_insert_with(|| json!(elapsed_ms));
    }
    text_result(&serde_json::to_string_pretty(&val)?)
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
        assert!(bytes <= 1850, "tools/list schema grew to {bytes} bytes");
    }

    #[test]
    fn schema_action_defaults_to_compact_index_and_supports_topics() {
        let idx = call_tool("kino_utils", &json!({ "action": "schema" })).unwrap();
        let idx_text = idx["content"][0]["text"].as_str().unwrap();
        assert!(idx_text.len() < 3500, "index schema too big: {}", idx_text.len());
        let cap = call_tool("kino_utils", &json!({ "action": "schema", "topic": "capture" })).unwrap();
        let cap_text = cap["content"][0]["text"].as_str().unwrap();
        assert!(cap_text.contains("share_state"));
        let ptr = call_tool("kino_utils", &json!({ "action": "schema", "topic": "pointer" })).unwrap();
        let ptr_text = ptr["content"][0]["text"].as_str().unwrap();
        assert!(ptr_text.contains("click_sfx"));
    }

    #[test]
    fn sfx_action_lists_presets() {
        let res = call_tool("kino_utils", &json!({ "action": "sfx" })).unwrap();
        let text = res["content"][0]["text"].as_str().unwrap();
        let presets: Vec<String> = serde_json::from_str(text).unwrap();
        assert!(presets.contains(&"click".to_string()));
        assert!(presets.contains(&"whoosh".to_string()));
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
        for id in [
            "ultrafast:display",
            "ultrafast:serif",
            "ultrafast:sans",
            "ultrafast:wide",
            "ultrafast:mono",
        ] {
            assert!(ids.contains(&id), "missing {id}");
        }
        let display = font_catalog()
            .into_iter()
            .find(|f| f.id == "ultrafast:display")
            .unwrap();
        assert_eq!(display.class, "serif");
    }

    #[test]
    fn mcp_utils_info_includes_elapsed_ms() {
        let res = call_tool("kino_utils", &json!({ "action": "info" })).unwrap();
        let text = res["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert!(parsed.get("elapsed_ms").and_then(Value::as_u64).is_some());
    }

    #[test]
    fn mcp_tool_error_returns_is_error_true() {
        let res = handle_request(
            "tools/call",
            &json!({ "name": "kino_check", "arguments": { "scene": "/nonexistent_kino_scene_xyz.json" } }),
        )
        .unwrap();
        assert_eq!(res.get("isError").and_then(Value::as_bool), Some(true));
    }
}
