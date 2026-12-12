mod capture;
mod compare;
mod init;
mod mcp;
mod review;
mod visual;

use anyhow::{anyhow, Context, Result};
use capture::run_capture;
use clap::{Parser, Subcommand};
use compare::{
    convert_to_greyscale_thumb, default_preview_size, render_compare, thumb_render_size,
    verify_loop,
};
use visual::analyze_visual_rhythm;
use kino_backend_ultrafast::{
    cached_ultrafast_dir, check_platform_support, compile_to_ultrafast, kino_cache_dir,
    UltrafastBackend, ULTRAFAST_VERSION,
};
use kino_core::{
    analyze_rhythm, analyze_slop, append_history, check_scene_for_path, diff_scenes,
    fingerprint_scene, format_scene_raw, generate_spark_with_options, history_spark_stats,
    inspect_scene, load_history, load_scene_from_path, resolve_scene, scene_schema_topic,
    strip_text_nodes, Backend, CheckReport, Diagnostic, FrameOptions, MarkerTable, RenderOptions,
    Scene, Severity, SparkOptions, TimeSpec,
};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(name = "kino", version, about = "Headless motion and video engine for AI agents")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    #[command(about = "Create an editable example in a new directory")]
    Init {
        #[arg(value_parser = ["product-demo", "motion-graphics", "captions"])]
        template: String,
        /// New directory (defaults to the template name)
        directory: Option<PathBuf>,
        /// Also capture if needed, check the scene, create a review sheet and export video.mp4
        #[arg(long)]
        render: bool,
    },
    #[command(about = "Show render backend and GPU status")]
    Info {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Check or install local dependencies (OS/GPU, ultrafast, ffmpeg, node, playwright)")]
    Doctor {
        #[arg(long)]
        install: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Print compact schema by topic (index, scene, shots, camera, audio, effects, nodes, <node_type>, capture, sfx, all)")]
    Schema {
        topic: Option<String>,
    },
    #[command(about = "List bundled fonts (and optional --system installed fonts)")]
    Fonts {
        #[arg(long)]
        system: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Generate anti-mean creative constraints for Phase 1 treatment")]
    Spark {
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        duration: Option<f64>,
        #[arg(long)]
        has_asset: bool,
        #[arg(long, help = "The video has sound: the user asked for it, or the project has music, voice or recordings. Without it, spark gives no sound rules")]
        has_audio: bool,
        #[arg(long, default_value_t = 5)]
        max_cost: u8,
        #[arg(long)]
        no_history: bool,
        #[arg(long)]
        history: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(hide = true)]
    Fingerprint {
        scene: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(hide = true)]
    Slop {
        scene: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Format and validate a scene JSON file")]
    Fmt {
        scene: PathBuf,
        #[arg(short, long)]
        write: bool,
    },
    #[command(about = "Validate schema, assets, timing, WCAG flashes, layout & visual overlaps")]
    Check {
        scene: PathBuf,
        #[arg(long)]
        taste: bool,
        #[arg(long)]
        no_history: bool,
        #[arg(long)]
        no_uf: bool,
        #[arg(long)]
        history: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Inspect boxes at a timestamp, motion rhythm (--rhythm), or pixels (--visual)")]
    Inspect {
        scene: PathBuf,
        #[arg(long, default_value = "0", allow_hyphen_values = true)]
        at: String,
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        rhythm: bool,
        #[arg(long)]
        visual: bool,
        #[arg(long, default_value_t = 36, value_parser = clap::value_parser!(u16).range(8..=64))]
        samples: u16,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Capture live 60 fps browser clips (events.json) and still states (boxes.json)")]
    Capture {
        spec: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Verify seamless loop PSNR between start and end frames")]
    Loop {
        scene: PathBuf,
        #[arg(long, default_value = "960x540")]
        size: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Semantic diff between two scene versions")]
    Diff {
        old: PathBuf,
        new: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(hide = true)]
    Beats {
        audio: PathBuf,
    },
    #[command(about = "List, sculpt, or synthesize procedural stereo SFX WAVs")]
    Sfx {
        #[arg(long)]
        list: bool,
        #[arg(long)]
        preset: Option<String>,
        #[arg(long)]
        spec: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        pitch: Option<f64>,
        #[arg(long)]
        note: Option<String>,
        #[arg(long, value_delimiter = ',')]
        chord: Vec<String>,
        #[arg(long)]
        strum: Option<f64>,
        #[arg(long)]
        freq: Option<f64>,
        #[arg(long)]
        duration: Option<f64>,
        #[arg(long)]
        brightness: Option<f64>,
        #[arg(long)]
        damping: Option<f64>,
        #[arg(long)]
        material: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        pan: Option<f64>,
        #[arg(long, allow_hyphen_values = true)]
        pan_to: Option<f64>,
        #[arg(long)]
        space: Option<f64>,
        #[arg(long)]
        drive: Option<f64>,
        #[arg(long)]
        reverse: bool,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        bpm: Option<f64>,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Render side-by-side comparison grid across scenes (--distance)")]
    Compare {
        #[arg(required = true, num_args = 2..)]
        scenes: Vec<PathBuf>,
        #[arg(long, default_value = "1.5s", allow_hyphen_values = true)]
        at: String,
        #[arg(long, default_value = "640x360")]
        size: String,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long)]
        distance: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(hide = true)]
    Compile {
        scene: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    #[command(about = "Render a single PNG preview frame (--at, --mute, --thumb)")]
    Frame {
        scene: PathBuf,
        #[arg(long, default_value = "0", allow_hyphen_values = true)]
        at: String,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long, conflicts_with_all = ["full", "thumb"])]
        size: Option<String>,
        #[arg(long, conflicts_with = "thumb")]
        full: bool,
        #[arg(long)]
        mute: bool,
        #[arg(long)]
        thumb: bool,
        #[arg(long)]
        alpha: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Render a contact sheet grid across timestamps or beats")]
    Sheet {
        scene: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
        /// Frame count (default 9) or automatic review limit (default 24)
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=64))]
        frames: Option<u16>,
        /// Select clicks, transitions, peak zoom, text and diagnostic times
        #[arg(long, value_parser = ["auto"], conflicts_with_all = ["times", "transition"])]
        review: Option<String>,
        /// Preview a transition between consecutive shots, e.g. intro:demo
        #[arg(long, conflicts_with = "times")]
        transition: Option<String>,
        #[arg(long, visible_alias = "at", conflicts_with = "frames", value_delimiter = ',', allow_hyphen_values = true)]
        times: Vec<String>,
        #[arg(long, visible_alias = "cols", value_parser = clap::value_parser!(u16).range(1..=16))]
        columns: Option<u16>,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Export final MP4/MOV/WebM video and mixed audio")]
    Render {
        scene: PathBuf,
        /// Export only this shot ID, including its incoming transition
        #[arg(long)]
        shot: Option<String>,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long, default_value = "standard")]
        quality: String,
        #[arg(long)]
        size: Option<String>,
        #[arg(long)]
        fps: Option<f64>,
        #[arg(long)]
        codec: Option<String>,
        #[arg(long)]
        crf: Option<u8>,
        #[arg(long)]
        bitrate: Option<String>,
        #[arg(long)]
        max_bitrate: Option<String>,
        #[arg(long)]
        workers: Option<String>,
        #[arg(long)]
        keep_parts: bool,
        #[arg(long)]
        alpha: bool,
        #[arg(long, help = "Render even when `kino check` reports errors")]
        force: bool,
        #[arg(long)]
        no_history: bool,
        #[arg(long)]
        history: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Print the embedded kino-craft / kino-critic skill guides (--list)")]
    Skill {
        name: Option<String>,
        #[arg(long)]
        list: bool,
    },
    #[command(about = "Run stdio MCP server")]
    Mcp,
}

pub(crate) fn default_history_path() -> PathBuf {
    PathBuf::from(".kino/history.jsonl")
}

pub(crate) fn history_path_for_scene(scene_path: &Path) -> PathBuf {
    let base = parent_dir(scene_path);
    let mut cur = base.canonicalize().unwrap_or(base);
    let start = cur.clone();
    for _ in 0..6 {
        if cur.join(".kino").is_dir() || cur.join(".git").exists() {
            return cur.join(".kino").join("history.jsonl");
        }
        if !cur.pop() {
            break;
        }
    }
    start.join(".kino").join("history.jsonl")
}

fn system_fonts(scene: &kino_core::ResolvedScene) -> Vec<(String, String, String)> {
    fn visit(nodes: &[kino_core::ResolvedNode], out: &mut Vec<(String, String, String)>) {
        for node in nodes {
            let fonts = match &node.content {
                kino_core::ResolvedContent::Text { font, em_font, .. } => {
                    vec![("font", font.as_ref()), ("em_font", em_font.as_ref())]
                }
                kino_core::ResolvedContent::Captions { font, .. }
                | kino_core::ResolvedContent::Code { font, .. } => vec![("font", font.as_ref())],
                kino_core::ResolvedContent::Group { children, .. } => {
                    visit(children, out);
                    Vec::new()
                }
                _ => Vec::new(),
            };
            for (key, font) in fonts {
                let Some(font) = font else { continue };
                let is_path = font.contains('/') || font.contains('\\') || font.contains('.');
                let known = font.starts_with("ultrafast:") || font.to_lowercase().starts_with("helvetica");
                if is_path || known || out.iter().any(|(seen, _, _)| seen == font) {
                    continue;
                }
                out.push((font.clone(), node.id.clone(), format!("{}/{key}", node.pointer)));
            }
        }
    }
    let mut out = Vec::new();
    visit(&scene.nodes, &mut out);
    for shot in &scene.shots {
        visit(&shot.nodes, &mut out);
    }
    visit(&scene.hud, &mut out);
    out
}

fn ultrafast_check_failure_hint(err_msg: &str, scene_path: &Path) -> String {
    let scene = scene_path.display();
    if err_msg.contains("uf check failed (signal ")
        || err_msg.contains("uf check failed (exit code 134)")
        || err_msg.contains("uf check failed (exit code 139)")
    {
        format!(
            "Ultrafast is installed but crashed while checking this scene. Run `kino compile {scene} -o /tmp/uf.json && ultrafast check /tmp/uf.json` to inspect the failing node or isolate recent scene changes."
        )
    } else if err_msg.contains("uf check failed") {
        format!(
            "Ultrafast rejected or failed to validate this compiled scene. Run `kino compile {scene} -o /tmp/uf.json && ultrafast check /tmp/uf.json` to inspect the raw backend error."
        )
    } else {
        "Run `kino doctor` to verify the ultrafast backend binary and check write permissions for the scene directory.".into()
    }
}

pub(crate) fn run_full_check(
    path: &Path,
    scene: &Scene,
    taste: bool,
    history_path: Option<&Path>,
    run_uf: bool,
) -> CheckReport {
    let mut report = check_scene_for_path(scene, taste, history_path, Some(path));
    if !run_uf {
        return report;
    }
    let Ok(resolved) = resolve_scene(scene) else {
        return report;
    };
    let backend = UltrafastBackend::discover();
    if !backend.is_available() {
        return report;
    }
    for (font, node_id, pointer) in system_fonts(&resolved) {
        if backend.font_falls_back(&font) == Some(true) {
            report.diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                code: "font_fallback".to_string(),
                message: format!("font `{font}` is not installed here, so `{node_id}` renders in a default sans"),
                json_pointer: pointer,
                node_id: Some(node_id),
                time: None,
                fix_hint: Some(format!(
                    "Use a bundled font ({}) or a path to a .ttf/.otf file.",
                    kino_core::layout::BUNDLED_FONT_IDS.join(", ")
                )),
            });
            report.warnings += 1;
        }
    }
    let uf = match backend.check_compiled(&resolved, &parent_dir(path)) {
        Ok(uf) => uf,
        Err(err) => {
            let err_msg = format!("{err:#}");
            report.errors += 1;
            report.ok = false;
            report.diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "ultrafast_check_failed".into(),
                message: err_msg.clone(),
                json_pointer: String::new(),
                node_id: None,
                time: None,
                fix_hint: Some(ultrafast_check_failure_hint(&err_msg, path)),
            });
            return report;
        }
    };
    let has_missing_asset = report.diagnostics.iter().any(|d| d.code == "missing_asset");
    let has_empty_window = report
        .diagnostics
        .iter()
        .any(|d| d.code == "empty_time_window");
    for issue in uf.issues {
        if has_missing_asset
            && (issue.message.contains("No such file or directory")
                || issue.message.contains("no font in "))
        {
            continue;
        }
        if has_empty_window && issue.message.contains("its window closes") {
            continue;
        }
        let sev = match issue.severity.to_ascii_lowercase().as_str() {
            "warning" | "warn" => Severity::Warning,
            "info" => Severity::Info,
            _ => Severity::Error,
        };
        report.diagnostics.push(Diagnostic {
            severity: sev,
            code: "ultrafast_check".to_string(),
            message: issue.message,
            json_pointer: issue.pointer.unwrap_or_else(|| "/nodes".to_string()),
            node_id: issue.source_node.or(issue.node),
            time: None,
            fix_hint: Some("Fix the compiled ultrafast/shader error reported above.".to_string()),
        });
    }
    report.errors = report
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    report.warnings = report
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    report.ok = report.errors == 0;
    report
}

pub(crate) fn ensure_previewable(path: &Path, scene: &Scene) -> Result<CheckReport> {
    let report = check_scene_for_path(scene, false, None, Some(path));
    let missing: Vec<String> = report
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && d.code == "missing_asset")
        .map(|d| {
            let hint = d.fix_hint.as_deref().map(|h| format!(" Fix: {h}")).unwrap_or_default();
            format!("- {} ({}): {}{hint}", d.code, d.json_pointer, d.message)
        })
        .collect();
    if missing.is_empty() {
        return Ok(report);
    }
    Err(anyhow!(
        "not previewed: {} missing file(s). Fix them before previewing.\n{}",
        missing.len(),
        missing.join("\n")
    ))
}

pub(crate) fn schema_topic_for_cli(topic: Option<&str>) -> Result<serde_json::Value> {
    let raw = topic.map(str::trim).unwrap_or("");
    let lower = raw.to_ascii_lowercase();
    if let Some(op) = lower.strip_prefix("gpu:") {
        let op = op.trim();
        if op.is_empty() {
            return Err(anyhow!("specify an op name after `gpu:`, e.g. `gpu:noise` or `gpu:film_look`"));
        }
        let backend = UltrafastBackend::discover();
        let detail = backend.op_detail(op)?;
        let kino_notes: Option<&str> = match op {
            "mesh" => Some("`primitive: \"path\"` auto-centers each SVG path at (0,0,0) individually; offset multi-part marks by each path's SVG bbox center relative to the viewBox center divided by `units` (SVG Y-down -> 3D Y-up). Animated params accept kino keyframes, `@markers`, and kino named eases."),
            "render3d" => Some("Default 3D path (fast GPU rasterization). Wire a procedural equirectangular `shader` or image to `inputs.environment` for realistic metallic specular reflections. `pin3d.inputs.scene` automatically resolves to the raw unwrapped `render3d` node even if `effects` or `opacity` are applied."),
            "pin3d" => Some("Pins a `hidden: true` 2D kino node (`inputs.source`) to a 3D world point of a `render3d` node (`inputs.scene`). `kino check` validates typography and internal layout inside `pin3d` sources automatically."),
            "raymarch" => Some("Reserve for sculptural SDF / glossy reflection hero shots. `raymarch` has NO `motion_blur` param and inherits `canvas.motion_blur` (~8x slower): omit `canvas.motion_blur` (or set `shutter: 0`). `kino` injects `srgb()`/`srgb3()` and expands `srgb(\"#HEX\")`. Common Slang signatures: `sdBox(float3 p, float3 b, float r)`, `fbm3(float3 p, int oct)`. `pin3d` does not attach to `raymarch`."),
            _ => None,
        };
        let mut res = serde_json::json!({
            "topic": format!("gpu:{op}"),
            "op": op,
            "usage": "Use inside a `{\"type\": \"gpu\", \"op\": \"...\", \"params\": {...}, \"inputs\": {...}}` node. Wire another node's id or `\"$backdrop\"` to an input port. Animated params accept kino keyframes, `@markers`, and kino eases.",
            "spec": detail,
        });
        if let Some(notes) = kino_notes {
            res["kino_notes"] = serde_json::json!(notes);
        }
        return Ok(res);
    }
    let mut val = scene_schema_topic(topic)?;
    if matches!(lower.as_str(), "gpu" | "node:gpu") {
        let backend = UltrafastBackend::discover();
        let ops_text = backend.ops_index().unwrap_or_else(|_| {
            "Common ops: noise, shader, feedback, raymarch, film_look, glass_pane, grade, halftone, engrave, glitch, crt, dot_matrix, bloom, grain, aberration, lens_flare, light_leak, marble, starfield, sky, clouds, water, fire, smoke, rain, snowfall, particles, fluid, mesh, light, camera, render3d, pin3d. Run `kino doctor --install` to query live op params.".to_string()
        });
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "ops_usage".to_string(),
                serde_json::json!("Query topic `gpu:<op>` (e.g. `gpu:noise`, `gpu:film_look`) to see an op's exact params, defaults and input ports."),
            );
            obj.insert("ops".to_string(), serde_json::json!(ops_text));
        }
    }
    Ok(val)
}

pub(crate) fn ensure_renderable(path: &Path, scene: &Scene, force: bool) -> Result<usize> {
    let report = check_scene_for_path(scene, false, None, Some(path));
    if report.ok || force {
        return Ok(report.warnings);
    }
    let lines: Vec<String> = report
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .take(5)
        .map(|d| {
            let hint = d.fix_hint.as_deref().map(|h| format!(" Fix: {h}")).unwrap_or_default();
            format!("- {} ({}): {}{hint}", d.code, d.json_pointer, d.message)
        })
        .collect();
    Err(anyhow!(
        "not rendered: the scene has {} error(s). Fix them, or pass `force` to render anyway.\n{}",
        report.errors,
        lines.join("\n")
    ))
}

pub(crate) fn load_scene(path: &Path) -> Result<Scene> {
    load_scene_from_path(path)
}

fn time_spec(raw: &str) -> TimeSpec {
    match raw.parse::<f64>() {
        Ok(v) => TimeSpec::Seconds(v),
        Err(_) => TimeSpec::Expr(raw.to_string()),
    }
}

fn marker_hint(scene: &Scene) -> String {
    if scene.markers.is_empty() {
        "the scene has no markers".to_string()
    } else {
        let names: Vec<String> = scene.markers.keys().map(|k| format!("@{k}")).collect();
        format!("markers: {}", names.join(", "))
    }
}

pub(crate) fn eval_cli_time(raw: &str, scene: &Scene) -> Result<f64> {
    let markers = MarkerTable::resolve_all(&scene.markers)
        .map_err(|(m, e)| anyhow!("marker `{m}` error: {e}"))?;
    let trimmed = raw.trim();
    let t = match markers.eval(&time_spec(trimmed)) {
        Ok(t) => t,
        Err(first) => {
            let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
            let retry = if compact != trimmed && !compact.contains('@') {
                markers.eval(&time_spec(&compact)).ok()
            } else {
                None
            };
            match retry {
                Some(t) => t,
                None => {
                    return Err(anyhow!(
                        "invalid time `{raw}`: {first}. Use seconds (`1.5`, `1.5s`, `800ms`) or a marker expression (`@name`, `@name + 0.2s`); {}",
                        marker_hint(scene)
                    ))
                }
            }
        }
    };
    let duration = scene.canvas.duration;
    if !t.is_finite() || t < 0.0 || t > duration + 1e-9 {
        return Err(anyhow!(
            "time `{raw}` = {t:.3}s is outside the scene (0s to {duration}s)"
        ));
    }
    Ok(t)
}

pub(crate) fn parent_dir(path: &Path) -> PathBuf {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn probe_tool_version(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string()).filter(|s| !s.is_empty())
}

fn probe_playwright() -> Option<String> {
    if let Ok(env_p) = std::env::var("KINO_PLAYWRIGHT_PATH") {
        let p = PathBuf::from(env_p.trim());
        if p.exists() {
            return Some(p.display().to_string());
        }
    }
    let mut roots: Vec<PathBuf> = vec![PathBuf::from("node_modules")];
    if let Ok(np) = std::env::var("NODE_PATH") {
        roots.extend(std::env::split_paths(&np));
    }
    roots.push(PathBuf::from("/opt/homebrew/lib/node_modules"));
    roots.push(PathBuf::from("/usr/local/lib/node_modules"));
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(&home);
        roots.push(h.join(".npm-global/lib/node_modules"));
        let npx_dir = h.join(".npm/_npx");
        if let Ok(entries) = std::fs::read_dir(&npx_dir) {
            for entry in entries.flatten() {
                roots.push(entry.path().join("node_modules"));
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(appdata).join("npm").join("node_modules"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let npx_dir = PathBuf::from(local).join("npm-cache").join("_npx");
        if let Ok(entries) = std::fs::read_dir(&npx_dir) {
            for entry in entries.flatten() {
                roots.push(entry.path().join("node_modules"));
            }
        }
    }
    for root in roots {
        for pkg in ["playwright", "playwright-core"] {
            let candidate = root.join(pkg);
            if candidate.is_dir() {
                return Some(candidate.display().to_string());
            }
        }
    }
    None
}

pub(crate) struct DoctorData {
    pub report: serde_json::Value,
    pub platform: kino_backend_ultrafast::PlatformSupport,
    pub uf_info: kino_core::BackendInfo,
    pub uf_installed: bool,
    pub install_error: Option<String>,
    pub ffmpeg: Option<String>,
    pub ffmpeg_required: bool,
    pub ffmpeg_note: &'static str,
    pub node: Option<String>,
    pub playwright: Option<String>,
}

pub(crate) fn collect_doctor_data(install: bool) -> DoctorData {
    let platform = check_platform_support();
    let uf = UltrafastBackend::discover();
    let mut install_error: Option<String> = None;
    if install {
        if let Err(e) = uf.install_ultrafast() {
            install_error = Some(e.to_string());
        }
    }
    let uf_info = uf.info();
    let ffmpeg = probe_tool_version("ffmpeg", &["-version"]).or_else(|| {
        let beside = uf
            .binary_path()
            .and_then(|p| p.parent())
            .map(|d| d.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }));
        beside
            .filter(|p| p.is_file())
            .and_then(|p| probe_tool_version(&p.display().to_string(), &["-version"]))
    });
    let ffmpeg_required = cfg!(any(target_os = "linux", target_os = "windows"));
    let ffmpeg_note = if cfg!(target_os = "linux") {
        "required on Linux for video exports (and for `kino capture` clips)"
    } else if cfg!(target_os = "windows") {
        "required on Windows for video exports (auto-downloaded beside ultrafast.exe, or install via `winget install Gyan.FFmpeg`)"
    } else {
        "optional on macOS (only needed for `kino capture` live clips)"
    };
    let node = probe_tool_version("node", &["-v"]);
    let playwright = probe_playwright();
    let ok = platform.supported
        && uf_info.available
        && uf_info.gpu
        && (!ffmpeg_required || ffmpeg.is_some())
        && install_error.is_none();
    let report = serde_json::json!({
        "kino": {
            "version": env!("CARGO_PKG_VERSION"),
            "exe": std::env::current_exe().ok().map(|p| p.display().to_string()),
            "cache_dir": kino_cache_dir().display().to_string(),
        },
        "platform": platform,
        "ultrafast": {
            "available": uf_info.available,
            "gpu": uf_info.gpu,
            "path": uf.binary_path().map(|p| p.display().to_string()),
            "pinned_version": ULTRAFAST_VERSION,
            "cache_dir": cached_ultrafast_dir().display().to_string(),
            "detail": uf_info.detail,
            "install_error": install_error,
        },
        "ffmpeg": {
            "available": ffmpeg.is_some(),
            "required": ffmpeg_required,
            "requirement": ffmpeg_note,
            "version": ffmpeg,
        },
        "node": {
            "available": node.is_some(),
            "required_for": "kino capture",
            "version": node,
        },
        "playwright": {
            "available": playwright.is_some(),
            "required_for": "kino capture",
            "path": playwright,
        },
        "ok": ok,
    });
    DoctorData {
        report,
        platform,
        uf_info,
        uf_installed: uf.is_available(),
        install_error,
        ffmpeg,
        ffmpeg_required,
        ffmpeg_note,
        node,
        playwright,
    }
}

fn main() -> Result<()> {
    run(Cli::parse().command)
}

// Keep clap's parser and the command handlers in separate stack frames in debug builds.
fn run(command: Commands) -> Result<()> {
    match command {
        Commands::Init {
            template,
            directory,
            render,
        } => {
            let dir = directory.as_deref().unwrap_or_else(|| Path::new(&template));
            println!("{}", init::create_project(&template, dir, render)?);
        }
        Commands::Info { json } => {
            let uf = UltrafastBackend::discover();
            let info = uf.info();
            if json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!(
                    "backend: {} ({})\ngpu:     {}\ndetail:  {}",
                    info.name,
                    if info.available { "available" } else { "unavailable" },
                    info.gpu,
                    info.detail
                );
            }
        }
        Commands::Doctor { install, json } => {
            let data = collect_doctor_data(install);
            if json {
                println!("{}", serde_json::to_string_pretty(&data.report)?);
            } else {
                println!("kino       v{}", env!("CARGO_PKG_VERSION"));
                println!(
                    "platform   {}/{} ({}) — {}",
                    data.platform.os,
                    data.platform.arch,
                    if data.platform.supported { "supported" } else { "unsupported for GPU render" },
                    data.platform.note
                );
                println!(
                    "ultrafast  {} — {}",
                    if data.uf_info.available && data.uf_info.gpu {
                        "ok"
                    } else if data.uf_info.available {
                        "no GPU"
                    } else if data.uf_installed {
                        "failed"
                    } else {
                        "missing"
                    },
                    data.uf_info.detail
                );
                if let Some(err) = &data.install_error {
                    println!("           install error: {err}");
                }
                println!(
                    "ffmpeg     {} ({})",
                    data.ffmpeg.as_deref().unwrap_or(if data.ffmpeg_required { "MISSING" } else { "missing" }),
                    data.ffmpeg_note
                );
                println!(
                    "node       {} (optional; needed for `kino capture`)",
                    data.node.as_deref().unwrap_or("missing")
                );
                println!(
                    "playwright {} (optional; needed for `kino capture`)",
                    data.playwright.as_deref().unwrap_or("missing")
                );
                if !data.platform.supported {
                    println!(
                        "\nNote: GPU rendering is not supported on {}/{}. Static checks (`kino check`, `kino inspect`, `kino schema`) still work without a GPU.",
                        data.platform.os, data.platform.arch
                    );
                } else if data.uf_installed && !data.uf_info.available {
                    println!(
                        "\nultrafast is installed but cannot use the GPU. {}",
                        if cfg!(target_os = "macos") {
                            "Run `kino doctor --json` and read `ultrafast.detail`."
                        } else {
                            "Update the GPU driver from the vendor (Vulkan 1.3 is required), then run `kino doctor` again."
                        }
                    );
                } else if !data.uf_info.available {
                    println!("\nRun `kino doctor --install` to download ultrafast v{ULTRAFAST_VERSION} automatically.");
                } else if data.ffmpeg_required && data.ffmpeg.is_none() {
                    if cfg!(windows) {
                        println!("\nInstall `ffmpeg` (e.g. `winget install Gyan.FFmpeg`) or re-run `kino doctor --install`.");
                    } else {
                        println!("\nInstall `ffmpeg` via your package manager to export video on Linux.");
                    }
                }
            }
            if data.install_error.is_some() {
                std::process::exit(1);
            }
        }
        Commands::Schema { topic } => {
            let schema = schema_topic_for_cli(topic.as_deref())?;
            println!("{}", serde_json::to_string_pretty(&schema)?);
        }
        Commands::Fonts { system, json } => {
            let fonts = mcp::font_catalog();
            let sys_fonts = if system {
                mcp::discover_system_fonts()
            } else {
                Vec::new()
            };
            if json {
                if system {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "bundled": fonts,
                            "system": sys_fonts,
                        }))?
                    );
                } else {
                    println!("{}", serde_json::to_string_pretty(&fonts)?);
                }
            } else {
                for f in &fonts {
                    println!(
                        "{:<18} {:<17} {:<6} {:<12} {}",
                        f.id, f.family, f.class, f.weights, f.use_for
                    );
                }
                if system {
                    println!("\ninstalled system fonts ({}):", sys_fonts.len());
                    for sf in &sys_fonts {
                        println!("  {sf}");
                    }
                }
                println!("\ntip: any installed font family name or .ttf/.otf/.ttc path works in `font`; run `kino fonts --system` to list local files");
            }
        }
        Commands::Spark {
            seed,
            duration,
            has_asset,
            has_audio,
            max_cost,
            no_history,
            history,
            json,
        } => {
            let s = seed.unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            });
            let (recent_ids, history_counts) = if no_history {
                Default::default()
            } else {
                let hpath = history.unwrap_or_else(default_history_path);
                let entries = load_history(&hpath);
                history_spark_stats(&entries)
            };
            let spark = generate_spark_with_options(&SparkOptions {
                seed: s,
                duration,
                has_asset,
                has_audio,
                max_cost,
                recent_ids,
                history_counts,
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&spark)?);
            } else {
                println!("seed: {}  total_cost: {}/{}", spark.seed, spark.total_cost, max_cost);
                for c in &spark.constraints {
                    println!("  [{}] {:<12} (cost {}) {}", c.id, c.axis, c.cost, c.title);
                    println!("       {}", c.rule);
                }
            }
        }
        Commands::Fingerprint { scene: path, json } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let fp = fingerprint_scene(&resolved);
            if json {
                println!("{}", serde_json::to_string_pretty(&fp)?);
            } else {
                println!(
                    "fingerprint ({}x{}, {:.1}s, polarity={})",
                    fp.canvas[0], fp.canvas[1], fp.duration, fp.polarity
                );
                println!(
                    "  bg_oklab:   L={:.3} a={:.3} b={:.3}  mean_L={:.3}",
                    fp.background_oklab.l,
                    fp.background_oklab.a,
                    fp.background_oklab.b,
                    fp.mean_luminance
                );
                println!("  palette:    {}", fp.palette_hex.join(", "));
                println!(
                    "  staging:    centroid=({:.2}, {:.2})  centered={:.0}%",
                    fp.centroid[0],
                    fp.centroid[1],
                    fp.centered_share * 100.0
                );
                println!(
                    "  type:       scale_ratio={:.2}  words={}  fonts=[{}]",
                    fp.type_scale_ratio,
                    fp.word_count,
                    fp.font_families.join(", ")
                );
                println!(
                    "  motion:     cuts={}  cam_energy={:.3}  dom_dur={}ms",
                    fp.cut_count,
                    fp.camera_motion,
                    fp.dominant_duration_ms.unwrap_or(0)
                );
                if !fp.spark_ids.is_empty() {
                    println!("  spark:      {}", fp.spark_ids.join(", "));
                }
            }
        }
        Commands::Slop { scene: path, json } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let report = analyze_slop(&resolved);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if report.findings.is_empty() {
                println!("ok (0 taste findings)");
            } else {
                for d in &report.findings {
                    println!("[info] {} ({}): {}", d.code, d.json_pointer, d.message);
                    if let Some(hint) = &d.fix_hint {
                        println!("       fix: {hint}");
                    }
                }
                println!("\nsummary: {} advisory taste finding(s)", report.count);
            }
        }
        Commands::Fmt { scene: path, write } => {
            let raw = std::fs::read_to_string(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let formatted = format_scene_raw(&raw)
                .with_context(|| format!("failed to format {}", path.display()))?;
            if write {
                std::fs::write(&path, formatted)?;
            } else {
                print!("{formatted}");
            }
        }
        Commands::Check {
            scene: path,
            taste,
            no_history,
            no_uf,
            history,
            json,
        } => {
            let scene = load_scene(&path)?;
            let hpath = if no_history {
                None
            } else {
                Some(history.unwrap_or_else(default_history_path))
            };
            let report = run_full_check(&path, &scene, taste, hpath.as_deref(), !no_uf);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if report.diagnostics.is_empty() {
                println!("ok (0 errors, 0 warnings)");
            } else {
                for d in &report.diagnostics {
                    let sev = match d.severity {
                        Severity::Error => "error",
                        Severity::Warning => "warn",
                        Severity::Info => "info",
                    };
                    let at = d.time.map(|t| format!(" @{t:.2}s")).unwrap_or_default();
                    println!("[{sev}] {} ({}{at}): {}", d.code, d.json_pointer, d.message);
                    if let Some(hint) = &d.fix_hint {
                        println!("       fix: {hint}");
                    }
                }
                println!(
                    "\nsummary: {} error(s), {} warning(s), requires_gpu={}",
                    report.errors, report.warnings, report.requires_gpu
                );
            }
            if !report.ok {
                std::process::exit(1);
            }
        }
        Commands::Inspect {
            scene: path,
            at,
            node,
            rhythm,
            visual,
            samples,
            json,
        } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;

            if visual {
                let vrep = analyze_visual_rhythm(&resolved, &parent_dir(&path), samples as usize)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&vrep)?);
                } else {
                    let sparkline: String = vrep
                        .visual_energy_curve
                        .iter()
                        .map(|b| {
                            let chars = [' ', '.', ':', '-', '=', '+', '*', '#'];
                            let idx = ((b.energy * (chars.len() - 1) as f64).round() as usize)
                                .min(chars.len() - 1);
                            chars[idx]
                        })
                        .collect();
                    println!(
                        "visual rhythm ({:.1}s, {} tiles, {} ms)",
                        vrep.duration, vrep.sampled_tiles, vrep.elapsed_ms
                    );
                    println!(
                        "  pixels:    [{}]  peak_diff={:.3}  mean={:.2}  rest={:.0}%",
                        sparkline,
                        vrep.visual_peak_diff,
                        vrep.visual_mean_energy,
                        vrep.visual_rest_ratio * 100.0
                    );
                    if let (Some(arc), Some(score)) = (&vrep.arc_declared, vrep.visual_arc_match) {
                        println!("  arc:       {arc} (visual_match={score:.2})");
                    }
                    println!(
                        "  contrast:  {} text node(s) audited, {} below 3.0:1",
                        vrep.contrast_checks.len(),
                        vrep.low_contrast_count
                    );
                    for c in vrep.contrast_checks.iter().filter(|c| !c.pass) {
                        println!(
                            "    [warn] {} @{:.2}s: {} on {} ({:.2}:1)",
                            c.node_id, c.time, c.text_color, c.sampled_bg, c.contrast_ratio
                        );
                    }
                }
                return Ok(());
            }

            if rhythm {
                let rep = analyze_rhythm(&resolved);
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    let sparkline: String = rep
                        .energy_curve
                        .iter()
                        .map(|b| {
                            let chars = [' ', '.', ':', '-', '=', '+', '*', '#'];
                            let idx = ((b.energy * (chars.len() - 1) as f64).round() as usize)
                                .min(chars.len() - 1);
                            chars[idx]
                        })
                        .collect();
                    println!(
                        "rhythm ({:.1}s @ {:.0}fps, {} segments, {} cuts)",
                        rep.duration, rep.fps, rep.animated_segments, rep.cut_count
                    );
                    println!(
                        "  energy:    [{sparkline}]  range={:.2}  crest={:.2}  top20%={:.0}%  rest={:.0}%  hold={:.2}s",
                        rep.dynamic_range,
                        rep.crest_factor,
                        rep.energy_concentration_20pct * 100.0,
                        rep.rest_ratio * 100.0,
                        rep.longest_hold_s
                    );
                    println!(
                        "  camera:    mean={:.3}  peak={:.3}",
                        rep.camera_mean_energy, rep.camera_peak_energy
                    );
                    println!(
                        "  ease:      {} ({:.0}%)  entropy={:.2} bits",
                        rep.dominant_ease.as_deref().unwrap_or("none"),
                        rep.dominant_ease_share * 100.0,
                        rep.ease_family_entropy
                    );
                    println!(
                        "  duration:  {}ms ({:.0}%)  spread_p90_p10={:.2}x",
                        rep.dominant_duration_ms.unwrap_or(0),
                        rep.dominant_duration_share * 100.0,
                        rep.duration_spread_p90_p10
                    );
                    println!(
                        "  centering: {:.0}%  slide_syndrome={}",
                        rep.centered_share * 100.0,
                        rep.slide_syndrome_risk
                    );
                    if let (Some(arc), Some(score)) = (&rep.arc_declared, rep.arc_match) {
                        println!("  arc:       {arc} (match={score:.2})");
                    }
                    if !rep.wcag_flash_violations.is_empty() {
                        println!(
                            "  WCAG 2.3.1: {} flash violation window(s) (>3 large flashes/s)",
                            rep.wcag_flash_violations.len()
                        );
                    }
                    for note in &rep.notes {
                        println!("  note: {note}");
                    }
                }
                return Ok(());
            }

            let t = eval_cli_time(&at, &scene)?;
            let report = inspect_scene(&resolved, t, node.as_deref());
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "t={:.3}s  canvas={}x{}  visible={}",
                    report.time, report.canvas[0], report.canvas[1], report.visible_count
                );
                for n in &report.nodes {
                    let oob = if n.out_of_bounds { " [OUT_OF_BOUNDS]" } else { "" };
                    let txt = n
                        .text
                        .as_ref()
                        .map(|s| format!(" {:?}", s))
                        .unwrap_or_default();
                    println!(
                        "  {:<20} {:<7} op={:.2} box=[{:.0},{:.0} {:.0}x{:.0}]{oob}{txt}",
                        n.id,
                        n.kind,
                        n.opacity,
                        n.visual_box.x,
                        n.visual_box.y,
                        n.visual_box.width,
                        n.visual_box.height
                    );
                }
                if !report.text_overlaps.is_empty() {
                    println!("text overlaps:");
                    for ov in &report.text_overlaps {
                        println!("  {} <-> {}", ov.a, ov.b);
                    }
                }
            }
        }
        Commands::Capture { spec, out, json } => {
            let rep = run_capture(&spec, out.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "captured {} shot(s), {} clip(s), {} box(es) -> {} (blocked_writes={}, {} ms)",
                    rep.shots.len(),
                    rep.clips.len(),
                    rep.box_count,
                    rep.boxes_file,
                    rep.blocked_writes,
                    rep.elapsed_ms
                );
                if let Some(ef) = &rep.events_file {
                    println!("  events -> {ef}");
                }
                for missing in &rep.missing_selectors {
                    eprintln!("warn: selector matched nothing: {missing}");
                }
            }
        }
        Commands::Loop {
            scene: path,
            size,
            out,
            json,
        } => {
            let rep = verify_loop(&path, &size, out.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                let status = if rep.seamless { "SEAMLESS" } else { "SEAM DETECTED" };
                println!(
                    "loop [{status}] t=0.00s vs t={:.3}s  PSNR={:.2} dB  mean_diff={:.2}  max_diff={} ({} ms)",
                    rep.last_t, rep.psnr_db, rep.mean_abs_diff, rep.max_diff, rep.elapsed_ms
                );
                if let Some(o) = &rep.output {
                    println!("  diff -> {o}");
                }
            }
        }
        Commands::Diff { old, new, json } => {
            let old_res = resolve_scene(&load_scene(&old)?).map_err(|e| anyhow!("{e}"))?;
            let new_res = resolve_scene(&load_scene(&new)?).map_err(|e| anyhow!("{e}"))?;
            let report = diff_scenes(&old_res, &new_res);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                if report.canvas_changed {
                    println!("canvas: changed");
                }
                for c in &report.camera_changes {
                    println!("camera: {c}");
                }
                for s in &report.shots_changed {
                    println!("shot: {s}");
                }
                if report.audio_changed {
                    println!("audio: changed");
                }
                for m in &report.markers_changed {
                    println!("marker: {m}");
                }
                if report.timing_cascades > 0 {
                    println!("timing: {} node(s) shifted with marker change", report.timing_cascades);
                }
                for a in &report.added {
                    println!("+ {a}");
                }
                for r in &report.removed {
                    println!("- {r}");
                }
                for m in &report.modified {
                    println!("~ {}: {}", m.id, m.changes.join("; "));
                }
            }
        }
        Commands::Beats { audio } => {
            let backend = UltrafastBackend::discover();
            let beats = backend.extract_beats(&audio)?;
            println!("{}", serde_json::to_string_pretty(&beats)?);
        }
        Commands::Sfx {
            list,
            preset,
            spec,
            pitch,
            note,
            chord,
            strum,
            freq,
            duration,
            brightness,
            damping,
            material,
            pan,
            pan_to,
            space,
            drive,
            reverse,
            seed,
            bpm,
            out,
            json,
        } => {
            if list || (preset.is_none() && spec.is_none()) {
                let info = kino_core::sfx_catalog_info();
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "count": info.len(),
                            "by_use": kino_core::sfx_catalog_by_use(),
                            "presets": info,
                            "materials": kino_core::SFX_MATERIALS,
                            "synth_waves": kino_core::SYNTH_WAVES,
                        }))?
                    );
                } else {
                    let mut cur_group = ("", "");
                    for item in &info {
                        let key = (item.category, item.use_group);
                        if key != cur_group {
                            if !cur_group.0.is_empty() {
                                println!();
                            }
                            cur_group = key;
                            println!("[{} / {}]", item.category, item.use_group);
                        }
                        let tag = if item.pitched {
                            " [pitched]"
                        } else if item.atmosphere {
                            " [bed]"
                        } else {
                            ""
                        };
                        println!(
                            "  {:<18} dur={:.3}s  peak={:.3}s{tag}",
                            item.name, item.duration_s, item.peak_s
                        );
                    }
                    println!(
                        "\n{} presets across 7 families. sculpt: --pitch <st> --note <C4> --chord <C4,E4,G4> --duration <s> --brightness <0..1> --damping <0..1> --material <{}> --pan <-1..1> --pan-to <-1..1> --space <0..1> --drive <0..1> --reverse --seed <n>",
                        info.len(),
                        kino_core::SFX_MATERIALS.join("|")
                    );
                }
            } else {
                let mut params: kino_core::SfxParams = if let Some(ref raw_spec) = spec {
                    serde_json::from_str(raw_spec)
                        .with_context(|| "failed to parse --spec JSON as SfxParams")?
                } else {
                    kino_core::SfxParams::default()
                };
                if let Some(p) = preset {
                    params.preset = Some(p);
                }
                if pitch.is_some() {
                    params.pitch = pitch;
                }
                if note.is_some() {
                    params.note = note;
                }
                if !chord.is_empty() {
                    params.chord = chord;
                }
                if strum.is_some() {
                    params.strum = strum;
                }
                if freq.is_some() {
                    params.freq = freq;
                }
                if duration.is_some() {
                    params.duration = duration;
                }
                if brightness.is_some() {
                    params.brightness = brightness;
                }
                if damping.is_some() {
                    params.damping = damping;
                }
                if material.is_some() {
                    params.material = material;
                }
                if pan.is_some() {
                    params.pan = pan;
                }
                if pan_to.is_some() {
                    params.pan_to = pan_to;
                }
                if space.is_some() {
                    params.space = space;
                }
                if drive.is_some() {
                    params.drive = drive;
                }
                if reverse {
                    params.reverse = true;
                }
                if seed.is_some() {
                    params.seed = seed;
                }
                if bpm.is_some() {
                    params.bpm = bpm;
                }
                let bytes = kino_core::synthesize_sfx_params_wav(&params)?;
                let (dur_s, peak_s) = kino_core::sfx_params_duration_and_peak(&params);
                let label = params
                    .preset
                    .clone()
                    .or_else(|| params.synth.as_ref().map(|s| format!("synth_{}", s.wave)))
                    .unwrap_or_else(|| "layered".to_string());
                let target = out.unwrap_or_else(|| PathBuf::from(format!("{label}.wav")));
                if let Some(parent) = target.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                std::fs::write(&target, &bytes)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "label": label,
                            "duration_s": dur_s,
                            "peak_s": peak_s,
                            "out": target.display().to_string(),
                            "bytes": bytes.len(),
                        }))?
                    );
                } else {
                    println!(
                        "sfx `{label}` (dur={dur_s:.3}s, peak={peak_s:.3}s) -> {} ({} bytes)",
                        target.display(),
                        bytes.len()
                    );
                }
            }
        }
        Commands::Compare {
            scenes,
            at,
            size,
            out,
            distance,
            json,
        } => {
            let res = render_compare(&scenes, &at, &size, &out, distance)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "compare ({} scenes) -> {} ({}x{}, {} ms)",
                    res.count, res.output, res.width, res.height, res.elapsed_ms
                );
                for pair in &res.distances {
                    let flag = if pair.color_variant_warning {
                        " [WARN: color-variant]"
                    } else {
                        ""
                    };
                    println!(
                        "  {} <-> {}: dist={:.3}  struct={:.3}{flag}",
                        pair.a, pair.b, pair.distance, pair.structural_distance
                    );
                }
                for w in &res.warnings {
                    println!("  warn: {w}");
                }
            }
        }
        Commands::Compile { scene: path, out } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let uf_doc = compile_to_ultrafast(&resolved);
            let formatted = serde_json::to_string_pretty(&uf_doc)?;
            if let Some(out_path) = out {
                std::fs::write(&out_path, formatted)?;
            } else {
                println!("{formatted}");
            }
        }
        Commands::Frame {
            scene: path,
            at,
            out,
            size,
            full,
            mute,
            thumb,
            alpha,
            json,
        } => {
            let scene = load_scene(&path)?;
            ensure_previewable(&path, &scene)?;
            let t = eval_cli_time(&at, &scene)?;
            let mut resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            if mute {
                strip_text_nodes(&mut resolved);
            }
            let backend = UltrafastBackend::discover();
            let chosen_size = if thumb {
                Some(thumb_render_size(scene.canvas.width, scene.canvas.height))
            } else if full {
                None
            } else {
                Some(
                    size.unwrap_or_else(|| {
                        default_preview_size(scene.canvas.width, scene.canvas.height)
                    }),
                )
            };
            let res = backend.render_frame(
                &resolved,
                &out,
                &FrameOptions {
                    at: t,
                    size: chosen_size,
                    alpha: if thumb { false } else { alpha },
                    base_dir: parent_dir(&path),
                },
            )?;
            if thumb {
                convert_to_greyscale_thumb(&out, 160, 90)?;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                let extra = match (mute, thumb) {
                    (true, true) => ", mute, thumb=160x90 grey",
                    (true, false) => ", mute",
                    (false, true) => ", thumb=160x90 grey",
                    (false, false) => "",
                };
                println!(
                    "frame -> {} ({} ms, backend={}{extra})",
                    res.output, res.elapsed_ms, res.backend
                );
            }
        }
        Commands::Sheet {
            scene: path,
            out,
            frames,
            review,
            transition,
            times,
            columns,
            json,
        } => {
            let scene = load_scene(&path)?;
            let report = ensure_previewable(&path, &scene)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let frames = frames.map(usize::from);
            let parsed_times = if times.is_empty() {
                review::select_times(
                    &resolved,
                    &report,
                    review.as_deref(),
                    transition.as_deref(),
                    frames,
                )?
            } else {
                Some(review::explicit_times(
                    &scene,
                    times.iter().map(String::as_str),
                )?)
            };
            let res = review::render_sheet(
                &resolved,
                &path,
                &out,
                parsed_times,
                frames,
                columns.map(usize::from),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "sheet -> {} ({} ms, backend={})",
                    res.render.output, res.render.elapsed_ms, res.render.backend
                );
            }
        }
        Commands::Render {
            scene: path,
            shot,
            out,
            quality,
            size,
            fps,
            codec,
            crf,
            bitrate,
            max_bitrate,
            workers,
            keep_parts,
            alpha,
            force,
            no_history,
            history,
            json,
        } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let warnings = ensure_renderable(&path, &scene, force)?;
            if warnings > 0 && !json {
                eprintln!("note: `kino check` has {warnings} warning(s) on this scene");
            }
            let backend = UltrafastBackend::discover();
            let record_history = !no_history && shot.is_none();
            let res = backend.render_video(
                &resolved,
                &out,
                &RenderOptions {
                    shot,
                    quality,
                    size,
                    fps,
                    codec,
                    crf,
                    bitrate,
                    max_bitrate,
                    workers,
                    keep_parts,
                    alpha,
                    base_dir: parent_dir(&path),
                },
            )?;
            if record_history {
                let hpath = history.unwrap_or_else(default_history_path);
                let fp = fingerprint_scene(&resolved);
                if let Err(err) = append_history(&hpath, &path.display().to_string(), &fp) {
                    eprintln!("warn: failed to record history at {}: {err}", hpath.display());
                }
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "render -> {} ({} ms, backend={})\n{}",
                    res.output, res.elapsed_ms, res.backend, res.detail
                );
            }
        }
        Commands::Skill { name, list } => {
            if list {
                for (n, uri, title) in mcp::list_skill_entries() {
                    match title {
                        Some(t) => println!("{:<34} {} — {}", n, uri, t),
                        None => println!("{:<34} {}", n, uri),
                    }
                }
            } else {
                let query = name.as_deref().unwrap_or("kino-craft");
                let text = mcp::find_skill_text(query)?;
                print!("{text}");
                if !text.ends_with('\n') {
                    println!();
                }
            }
        }
        Commands::Mcp => {
            mcp::run_mcp_stdio()?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        serde_json::from_value(serde_json::json!({
            "canvas": { "width": 320, "height": 180, "duration": 4.0 },
            "markers": { "hero": "1s" },
            "nodes": []
        }))
        .unwrap()
    }

    #[test]
    fn evaluates_cli_times() {
        let s = scene();
        assert_eq!(eval_cli_time("1.5", &s).unwrap(), 1.5);
        assert_eq!(eval_cli_time("800ms", &s).unwrap(), 0.8);
        assert_eq!(eval_cli_time("2 s", &s).unwrap(), 2.0);
        assert!((eval_cli_time("@hero + 0.5s", &s).unwrap() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn explains_bad_cli_times() {
        let s = scene();
        let err = eval_cli_time("@nope", &s).unwrap_err().to_string();
        assert!(err.contains("@hero"), "{err}");
        let err = eval_cli_time("9", &s).unwrap_err().to_string();
        assert!(err.contains("outside the scene"), "{err}");
    }

    #[test]
    fn ensure_previewable_rejects_missing_image_and_missing_font() {
        let img_scene: Scene = serde_json::from_value(serde_json::json!({
            "canvas": { "width": 320, "height": 180, "duration": 2.0 },
            "nodes": [{ "id": "pic", "type": "image", "src": "missing_xyz.png" }]
        }))
        .unwrap();
        let err = ensure_previewable(Path::new("/tmp/test.kino.json"), &img_scene)
            .unwrap_err()
            .to_string();
        assert!(err.contains("missing_xyz.png"), "{err}");

        let font_scene: Scene = serde_json::from_value(serde_json::json!({
            "canvas": { "width": 320, "height": 180, "duration": 2.0 },
            "nodes": [{ "id": "txt", "type": "text", "text": "Hi", "font": "fonts/Missing.ttf" }]
        }))
        .unwrap();
        let err = ensure_previewable(Path::new("/tmp/test.kino.json"), &font_scene)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Missing.ttf"), "{err}");
    }

    #[test]
    fn skill_lookup_finds_kino_craft_critic_and_phases() {
        assert!(mcp::find_skill_text("kino-craft").unwrap().contains("Tool Map"));
        assert!(mcp::find_skill_text("critic").unwrap().contains("kino-critic"));
        assert!(mcp::find_skill_text("phases/3-produce").unwrap().contains("Pass 1"));
        assert!(mcp::find_skill_text("nonexistent").is_err());
    }

    #[test]
    fn ultrafast_check_failure_hint_distinguishes_scene_crash_from_install_issue() {
        let scene_path = Path::new("/tmp/demo.kino.json");
        let crash_hint = ultrafast_check_failure_hint("uf check failed (signal 6): ", scene_path);
        assert!(crash_hint.contains("kino compile /tmp/demo.kino.json"), "{crash_hint}");
        assert!(!crash_hint.contains("kino doctor"), "{crash_hint}");

        let reject_hint = ultrafast_check_failure_hint("uf check failed (exit code 1): bad", scene_path);
        assert!(reject_hint.contains("ultrafast check /tmp/uf.json"), "{reject_hint}");
        assert!(!reject_hint.contains("kino doctor"), "{reject_hint}");

        let spawn_hint = ultrafast_check_failure_hint("failed to invoke uf check", scene_path);
        assert!(spawn_hint.contains("kino doctor"), "{spawn_hint}");
    }
}
