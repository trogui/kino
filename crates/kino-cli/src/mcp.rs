use crate::capture::run_capture;
use crate::compare::{
    convert_to_greyscale_thumb, default_preview_size, render_compare, thumb_render_size,
    verify_loop,
};
use crate::visual::analyze_visual_rhythm;
use crate::{
    default_history_path, ensure_previewable, ensure_renderable, eval_cli_time as eval_time,
    history_path_for_scene, load_scene, parent_dir, run_full_check, schema_topic_for_cli,
};
use anyhow::{anyhow, Result};
use base64::Engine;
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{
    analyze_rhythm, analyze_slop, append_history, diff_scenes, fingerprint_scene,
    generate_spark_with_options, history_spark_stats, inspect_scene, load_history, resolve_scene,
    strip_text_nodes, Backend, FrameOptions, RenderOptions,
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

pub fn discover_system_fonts() -> Vec<String> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(&home).join(".local/share/fonts"));
            dirs.push(PathBuf::from(&home).join(".fonts"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        dirs.push(PathBuf::from("C:\\Windows\\Fonts"));
    }
    let mut found = std::collections::BTreeSet::new();
    for dir in dirs {
        collect_font_files(&dir, 0, &mut found);
    }
    found.into_iter().take(120).collect()
}

fn collect_font_files(dir: &Path, depth: usize, out: &mut std::collections::BTreeSet<String>) {
    if depth > 3 || out.len() >= 160 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_font_files(&p, depth + 1, out);
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if !stem.starts_with('.') {
                        out.insert(format!("{} ({})", stem, p.display()));
                    }
                }
            }
        }
    }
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
                "error": { "code": -32000, "message": format!("{err:#}") }
            }),
        };

        writeln!(out, "{}", serde_json::to_string(&response)?)?;
        out.flush()?;
    }
    Ok(())
}

struct SkillResource {
    uri: &'static str,
    name: &'static str,
    title: Option<&'static str>,
    description: Option<&'static str>,
    content: &'static str,
}

const SKILL_RESOURCES: &[SkillResource] = &[
    SkillResource {
        uri: "skill://kino-craft/SKILL.md",
        name: "kino-craft",
        title: Some("The kino-craft motion & video skill"),
        description: Some("Use for any kino motion graphics or video authoring. Covers Subject-First concepting, 8-field Director's Treatment, multi-shot editing, live 60 fps browser capture, procedural SFX, layout/geometry checks, and visual critique."),
        content: include_str!("../../../skills/kino-craft/SKILL.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/phases/0-concept.md",
        name: "phases/0-concept.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/phases/0-concept.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/phases/1-treatment.md",
        name: "phases/1-treatment.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/phases/1-treatment.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/phases/2-frames.md",
        name: "phases/2-frames.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/phases/2-frames.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/phases/3-produce.md",
        name: "phases/3-produce.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/phases/3-produce.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/phases/4-critique.md",
        name: "phases/4-critique.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/phases/4-critique.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/reference/material-finish.md",
        name: "reference/material-finish.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/reference/material-finish.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/reference/motion-grammar.md",
        name: "reference/motion-grammar.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/reference/motion-grammar.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/reference/slop-catalog.md",
        name: "reference/slop-catalog.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/reference/slop-catalog.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/reference/sound.md",
        name: "reference/sound.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/reference/sound.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/reference/brand-kit.md",
        name: "reference/brand-kit.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/reference/brand-kit.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/reference/troubleshooting.md",
        name: "reference/troubleshooting.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/reference/troubleshooting.md"),
    },
    SkillResource {
        uri: "skill://kino-critic/SKILL.md",
        name: "kino-critic",
        title: Some("The kino-critic review rubric"),
        description: Some("Rubric for a reviewer that sees only the rendered frames. Used in Phase 4 of kino-craft."),
        content: include_str!("../../../skills/kino-critic/SKILL.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/_contract.md",
        name: "lenses/_contract.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/_contract.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/subject.md",
        name: "lenses/subject.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/subject.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/ink-paper.md",
        name: "lenses/ink-paper.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/ink-paper.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/matrix.md",
        name: "lenses/matrix.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/matrix.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/matter.md",
        name: "lenses/matter.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/matter.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/monolith.md",
        name: "lenses/monolith.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/monolith.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/oner.md",
        name: "lenses/oner.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/oner.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/product-editorial.md",
        name: "lenses/product-editorial.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/product-editorial.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/rubber.md",
        name: "lenses/rubber.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/rubber.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/swiss-kinetic.md",
        name: "lenses/swiss-kinetic.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/swiss-kinetic.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/technical-blueprint.md",
        name: "lenses/technical-blueprint.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/technical-blueprint.md"),
    },
    SkillResource {
        uri: "skill://kino-craft/lenses/xerox.md",
        name: "lenses/xerox.md",
        title: None,
        description: None,
        content: include_str!("../../../skills/kino-craft/lenses/xerox.md"),
    },
];

fn mcp_skill_enabled() -> bool {
    std::env::var("KINO_MCP_SKILL")
        .map(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no"))
        .unwrap_or(true)
}

fn list_skill_resources() -> Vec<Value> {
    if !mcp_skill_enabled() {
        return Vec::new();
    }
    SKILL_RESOURCES
        .iter()
        .map(|r| {
            let mut obj = serde_json::Map::new();
            obj.insert("uri".to_string(), json!(r.uri));
            obj.insert("name".to_string(), json!(r.name));
            obj.insert("mimeType".to_string(), json!("text/markdown"));
            obj.insert("size".to_string(), json!(r.content.len()));
            if let Some(title) = r.title {
                obj.insert("title".to_string(), json!(title));
            }
            if let Some(desc) = r.description {
                obj.insert("description".to_string(), json!(desc));
            }
            Value::Object(obj)
        })
        .collect()
}

pub(crate) fn list_skill_entries() -> Vec<(&'static str, &'static str, Option<&'static str>)> {
    SKILL_RESOURCES
        .iter()
        .map(|r| (r.name, r.uri, r.title))
        .collect()
}

pub(crate) fn find_skill_text(query: &str) -> Result<&'static str> {
    let q = query.trim();
    if q.is_empty() || q.eq_ignore_ascii_case("craft") || q.eq_ignore_ascii_case("kino-craft") {
        return Ok(SKILL_RESOURCES[0].content);
    }
    if q.eq_ignore_ascii_case("critic") || q.eq_ignore_ascii_case("kino-critic") {
        if let Some(r) = SKILL_RESOURCES.iter().find(|r| r.name == "kino-critic") {
            return Ok(r.content);
        }
    }
    let with_md = if q.ends_with(".md") {
        q.to_string()
    } else {
        format!("{q}.md")
    };
    if let Some(found) = SKILL_RESOURCES.iter().find(|r| {
        r.uri == q
            || r.name == q
            || r.name == with_md
            || r.uri.ends_with(&format!("/{q}"))
            || r.uri.ends_with(&format!("/{with_md}"))
    }) {
        return Ok(found.content);
    }
    let available: Vec<&str> = SKILL_RESOURCES.iter().map(|r| r.name).collect();
    Err(anyhow!(
        "unknown skill document `{query}`. Available: {}",
        available.join(", ")
    ))
}

fn read_skill_resource(uri: &str) -> Result<Value> {
    if !mcp_skill_enabled() {
        return Err(anyhow!("resource not found: `{uri}`"));
    }
    let found = SKILL_RESOURCES
        .iter()
        .find(|r| r.uri == uri)
        .ok_or_else(|| anyhow!("resource not found: `{uri}`"))?;
    Ok(json!({
        "contents": [{
            "uri": found.uri,
            "mimeType": "text/markdown",
            "text": found.content
        }]
    }))
}

fn handle_request(method: &str, params: &Value) -> Result<Value> {
    match method {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-03-26");
            let version = if requested == "2024-11-05" {
                "2024-11-05"
            } else {
                "2025-03-26"
            };
            let mut result = serde_json::Map::new();
            result.insert("protocolVersion".to_string(), json!(version));
            result.insert(
                "serverInfo".to_string(),
                json!({
                    "name": "kino",
                    "title": "kino",
                    "version": env!("CARGO_PKG_VERSION")
                }),
            );
            if mcp_skill_enabled() {
                result.insert(
                    "capabilities".to_string(),
                    json!({
                        "tools": { "listChanged": false },
                        "resources": {},
                        "extensions": { "io.modelcontextprotocol/skills": {} }
                    }),
                );
                result.insert(
                    "instructions".to_string(),
                    json!(
                        "kino makes videos from a JSON scene. Loop: read the format (`kino_utils` {\"action\": \"schema\", \"topic\": \"example\"}, then topics `scene` and `nodes`), write a `.kino.json` file, run `kino_check`, look at it with `kino_preview` (`at`: \"0.5,1.5,3\"), fix, then `kino_render`. To record a real web page, start with topic `example:demo`. Two rules that are easy to miss: an `ease` goes on the key where the move STARTS, and times inside a shot start at 0. For work where the design matters, read `skill://kino-craft/SKILL.md` first; it says which parts a short video can skip. For a series in one style, read `skill://kino-craft/reference/brand-kit.md`. If setup, capture or rendering fails, call `kino_utils` {\"action\": \"info\"} and read `skill://kino-craft/reference/troubleshooting.md`."
                    ),
                );
            } else {
                result.insert(
                    "capabilities".to_string(),
                    json!({
                        "tools": { "listChanged": false }
                    }),
                );
            }
            Ok(Value::Object(result))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "resources/list" => Ok(json!({ "resources": list_skill_resources() })),
        "resources/read" => {
            let uri = params
                .get("uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("missing resource uri"))?;
            read_skill_resource(uri)
        }
        "prompts/list" => Ok(json!({ "prompts": [] })),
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
                    "content": [{ "type": "text", "text": format!("{err:#}") }],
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
            "description": "Find errors and likely mistakes in a scene without rendering it: bad fields, missing files, unreadable, overlapping or cropped text, lost easing. Run it after every edit. kino_render refuses a scene with errors.",
            "inputSchema": {
                "type": "object",
                "required": [
                    "scene"
                ],
                "properties": {
                    "scene": {
                        "type": "string",
                        "description": "Path of a .kino.json file"
                    },
                    "taste": {
                        "type": "boolean",
                        "description": "Also list design habits that look generic"
                    }
                }
            }
        },
        {
            "name": "kino_preview",
            "description": "See the video as one image. This is how you judge it, so look before you render. `at` with one time gives a frame; with several, a labelled sheet.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scene": {
                        "type": "string",
                        "description": "Path of a .kino.json file"
                    },
                    "at": {
                        "type": "string",
                        "description": "\"1.5\", \"@marker\" or \"0.5,1.2,@end\""
                    },
                    "review": {
                        "type": "string",
                        "enum": ["auto"],
                        "description": "Sheet of clicks, transitions, peak zoom, text and diagnostic times"
                    },
                    "transition": {
                        "type": "string",
                        "description": "Sheet across consecutive shots, e.g. intro:demo"
                    },
                    "frames": {
                        "type": "integer",
                        "description": "Sheet count (review limit, default 24)"
                    },
                    "cols": {
                        "type": "integer"
                    },
                    "size": {
                        "type": "string",
                        "description": "Frame size, such as 1920x1080. Default is half size"
                    },
                    "compare": {
                        "type": "array",
                        "description": "Scenes to show side by side at `at`",
                        "items": {
                            "type": "string"
                        }
                    },
                    "distance": {
                        "type": "boolean",
                        "description": "With compare: how different the frames at `at` are"
                    },
                    "loop": {
                        "type": "boolean",
                        "description": "Check that the end joins the start"
                    },
                    "mute": {
                        "type": "boolean",
                        "description": "Hide all text"
                    },
                    "thumb": {
                        "type": "boolean",
                        "description": "160x90 grayscale"
                    },
                    "out": {
                        "type": "string",
                        "description": "Save the PNG here"
                    },
                    "image": {
                        "type": "boolean",
                        "description": "false returns only the path"
                    }
                }
            }
        },
        {
            "name": "kino_inspect",
            "description": "Read exact values: boxes and visibility at a time, motion energy, text contrast on real pixels, or what changed between two scenes.",
            "inputSchema": {
                "type": "object",
                "required": [
                    "scene"
                ],
                "properties": {
                    "scene": {
                        "type": "string",
                        "description": "Path of a .kino.json file"
                    },
                    "at": {
                        "type": "string"
                    },
                    "node": {
                        "type": "string",
                        "description": "Only this node id"
                    },
                    "rhythm": {
                        "type": "boolean",
                        "description": "Motion energy over time, from the keyframes"
                    },
                    "visual": {
                        "type": "boolean",
                        "description": "Motion energy and text contrast, from rendered frames"
                    },
                    "samples": {
                        "type": "integer",
                        "description": "Frames for visual"
                    },
                    "diff_with": {
                        "type": "string",
                        "description": "Older scene to compare with"
                    }
                }
            }
        },
        {
            "name": "kino_render",
            "description": "Export the video with its sound: .mp4, .mov or .webm.",
            "inputSchema": {
                "type": "object",
                "required": [
                    "scene",
                    "out"
                ],
                "properties": {
                    "scene": {
                        "type": "string",
                        "description": "Path of a .kino.json file"
                    },
                    "out": {
                        "type": "string"
                    },
                    "shot": {
                        "type": "string",
                        "description": "Export only this shot ID with its incoming transition"
                    },
                    "quality": {
                        "type": "string",
                        "description": "draft, standard or high"
                    },
                    "codec": {
                        "type": "string"
                    },
                    "size": {
                        "type": "string",
                        "description": "WIDTHxHEIGHT"
                    },
                    "fps": {
                        "type": "number"
                    },
                    "crf": {
                        "type": "integer",
                        "description": "Quality target; slower CPU encode than bitrate"
                    },
                    "bitrate": {
                        "type": "string"
                    },
                    "max_bitrate": {
                        "type": "string"
                    },
                    "workers": {
                        "type": "string"
                    },
                    "keep_parts": {
                        "type": "boolean",
                        "description": "Faster re-render after a small edit"
                    },
                    "alpha": {
                        "type": "boolean"
                    },
                    "force": {
                        "type": "boolean",
                        "description": "Render although the check has errors"
                    }
                }
            }
        },
        {
            "name": "kino_utils",
            "description": "init: create product-demo, motion-graphics or captions (topic) in a new directory (out). schema: the scene format; start with topic `example`. capture: record a web page as 60 fps clips with cursor events, from a `spec` file. beats: find beats in `audio`. sfx, fonts: what is built in. spark: random creative limits. slop, fingerprint: how generic a scene is. info: check the setup.",
            "inputSchema": {
                "type": "object",
                "required": [
                    "action"
                ],
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "schema",
                            "init",
                            "capture",
                            "beats",
                            "sfx",
                            "fonts",
                            "spark",
                            "slop",
                            "fingerprint",
                            "info"
                        ]
                    },
                    "topic": {
                        "type": "string",
                        "description": "For schema: example, example:demo, example:captions, scene, nodes, shots, camera, audio, effects, capture, or a node type such as text"
                    },
                    "scene": {
                        "type": "string"
                    },
                    "spec": {
                        "type": "string",
                        "description": "Capture spec path"
                    },
                    "out": {
                        "type": "string"
                    },
                    "audio": {
                        "type": "string"
                    },
                    "seed": {
                        "type": "integer"
                    },
                    "duration": {
                        "type": "number"
                    },
                    "has_asset": {
                        "type": "boolean"
                    },
                    "has_audio": {
                        "type": "boolean",
                        "description": "For spark: true only when the user asked for sound or the project has music, voice or recordings. Without it, spark gives no sound rules"
                    }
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

            let review = args
                .get("review")
                .map(|_| req_str(args, "review"))
                .transpose()?;
            let transition = args
                .get("transition")
                .map(|_| req_str(args, "transition"))
                .transpose()?;
            if (review.is_some() || transition.is_some())
                && (args.get("at").is_some()
                    || args.get("compare").is_some()
                    || args.get("loop") == Some(&Value::Bool(true)))
            {
                return Err(anyhow!(
                    "review and transition cannot be combined with at, compare or loop"
                ));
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
                let report = ensure_previewable(path, &scene)?;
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
                let at_raw = args.get("at").and_then(Value::as_str);

                let frames = args
                    .get("frames")
                    .and_then(Value::as_u64)
                    .map(|n| n.clamp(1, 64) as usize);
                let times = if let Some(at) = at_raw.filter(|s| s.contains(',')) {
                    Some(crate::review::explicit_times(&scene, at.split(','))?)
                } else {
                    crate::review::select_times(&resolved, &report, review, transition, frames)?
                };
                if times.is_some() || frames.is_some() {
                    let res = crate::review::render_sheet(
                        &resolved, path, &out_path, times, frames, cols,
                    )?;
                    serde_json::to_string(&res)?
                } else {
                    let backend = UltrafastBackend::discover();
                    let base_dir = parent_dir(path);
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

            if include_image {
                let bytes = std::fs::read(&out_path)?;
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
            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
            let warnings = ensure_renderable(path, &scene, force)?;
            let base_dir = parent_dir(path);
            let backend = UltrafastBackend::discover();
            let shot = args
                .get("shot")
                .map(|_| req_str(args, "shot"))
                .transpose()?;
            let res = backend.render_video(
                &resolved,
                out,
                &RenderOptions {
                    shot: shot.map(str::to_owned),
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
            if shot.is_none() {
                let fp = fingerprint_scene(&resolved);
                let _ = append_history(
                    &history_path_for_scene(path),
                    &path.display().to_string(),
                    &fp,
                );
            }
            let mut summary = serde_json::to_value(&res)?;
            summary["check_warnings"] = json!(warnings);
            text_result(&serde_json::to_string_pretty(&summary)?)
        }
        "kino_utils" => {
            let action = req_str(args, "action")?;
            match action {
                "init" => {
                    let template = req_str(args, "topic")?;
                    let dir = Path::new(req_str(args, "out")?);
                    text_result(&crate::init::create_project(template, dir, false)?)
                }
                "schema" => {
                    let topic = args.get("topic").and_then(Value::as_str);
                    let s = schema_topic_for_cli(topic)?;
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
                "sfx" => {
                    let catalog = kino_core::scene_schema_topic(Some("sfx"))?;
                    text_result(&serde_json::to_string(&catalog)?)
                }
                "fonts" => {
                    if args.get("topic").and_then(Value::as_str) == Some("system") {
                        text_result(&serde_json::to_string(&json!({
                            "bundled": font_catalog(),
                            "system": discover_system_fonts(),
                        }))?)
                    } else {
                        text_result(&serde_json::to_string(&font_catalog())?)
                    }
                }
                "info" => {
                    let data = crate::collect_doctor_data(false);
                    json_result(data.report, started.elapsed().as_millis() as u64)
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
        assert!(bytes <= 5000, "tools/list schema grew to {bytes} bytes");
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
        assert!(text.len() < 16384, "sfx schema grew to {} bytes", text.len());
        let val: Value = serde_json::from_str(text).unwrap();
        let groups = val["by_use"].as_array().unwrap();
        let names: Vec<&str> = groups
            .iter()
            .flat_map(|g| g["presets"].as_array().unwrap().iter())
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(names.len(), kino_core::sfx_catalog_info().len());
        assert!(names.contains(&"click_soft"));
        assert!(names.contains(&"btn_pill"));
        assert!(names.contains(&"whoosh_soft"));
        assert!(names.contains(&"card_slide"));
        assert!(names.contains(&"wood_tap"));
        assert!(names.contains(&"ocean"));
        assert!(val["timing_dur_peak_s"]["click_soft"].is_array());
        assert!(val["sculpt_params"]["pitch"].is_string());
        assert!(val["sculpt_params"]["sound_seed"].is_string());
        assert!(val["synth"]["waves"].is_array());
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
    fn mcp_utils_info_includes_doctor_fields_and_elapsed_ms() {
        let res = call_tool("kino_utils", &json!({ "action": "info" })).unwrap();
        let text = res["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert!(parsed.get("elapsed_ms").and_then(Value::as_u64).is_some());
        assert!(parsed.get("platform").is_some());
        assert!(parsed.get("ultrafast").is_some());
        assert!(parsed.get("ffmpeg").is_some());
        assert!(parsed.get("ok").and_then(Value::as_bool).is_some());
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

    #[test]
    fn mcp_exposes_embedded_kino_craft_skill_resources() {
        let init = handle_request(
            "initialize",
            &json!({ "protocolVersion": "2025-03-26" }),
        )
        .unwrap();
        assert!(init["capabilities"]["extensions"]["io.modelcontextprotocol/skills"].is_object());
        assert!(init["instructions"].as_str().unwrap().contains("skill://kino-craft/SKILL.md"));

        let listed = handle_request("resources/list", &json!({})).unwrap();
        let arr = listed["resources"].as_array().unwrap();
        assert!(arr.len() >= 20);
        assert_eq!(arr[0]["uri"], "skill://kino-craft/SKILL.md");

        let read = handle_request(
            "resources/read",
            &json!({ "uri": "skill://kino-craft/SKILL.md" }),
        )
        .unwrap();
        let text = read["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("kino-craft"));
        let bk = handle_request(
            "resources/read",
            &json!({ "uri": "skill://kino-craft/reference/brand-kit.md" }),
        )
        .unwrap();
        assert!(bk["contents"][0]["text"].as_str().unwrap().contains("base.kino.json"));
        let ts = handle_request(
            "resources/read",
            &json!({ "uri": "skill://kino-craft/reference/troubleshooting.md" }),
        )
        .unwrap();
        assert!(ts["contents"][0]["text"].as_str().unwrap().contains("kino doctor --json"));
        assert!(handle_request("resources/read", &json!({ "uri": "skill://kino-craft/missing.md" })).is_err());
    }
}
