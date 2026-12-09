mod compare;
mod mcp;

use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};
use compare::render_compare;
use kino_backend_ultrafast::{compile_to_ultrafast, UltrafastBackend};
use kino_core::{
    analyze_rhythm, check_scene, diff_scenes, format_scene, generate_spark, inspect_scene,
    resolve_scene, scene_schema, Backend, FrameOptions, MarkerTable, RenderOptions, Scene,
    Severity, SheetOptions, TimeSpec,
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
    Info {
        #[arg(long)]
        json: bool,
    },
    Schema,
    Fonts {
        #[arg(long)]
        json: bool,
    },
    Spark {
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        json: bool,
    },
    Fmt {
        scene: PathBuf,
        #[arg(short, long)]
        write: bool,
    },
    Check {
        scene: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Inspect {
        scene: PathBuf,
        #[arg(long, default_value = "0", allow_hyphen_values = true)]
        at: String,
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        rhythm: bool,
        #[arg(long)]
        json: bool,
    },
    Diff {
        old: PathBuf,
        new: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Beats {
        audio: PathBuf,
    },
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
        json: bool,
    },
    Compile {
        scene: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    Frame {
        scene: PathBuf,
        #[arg(long, default_value = "0", allow_hyphen_values = true)]
        at: String,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long, conflicts_with = "full")]
        size: Option<String>,
        #[arg(long)]
        full: bool,
        #[arg(long)]
        alpha: bool,
        #[arg(long)]
        json: bool,
    },
    Sheet {
        scene: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long, default_value_t = 9, value_parser = clap::value_parser!(u16).range(1..=64))]
        frames: u16,
        #[arg(long, visible_alias = "at", conflicts_with = "frames", value_delimiter = ',', allow_hyphen_values = true)]
        times: Vec<String>,
        #[arg(long, visible_alias = "cols", value_parser = clap::value_parser!(u16).range(1..=16))]
        columns: Option<u16>,
        #[arg(long)]
        json: bool,
    },
    Render {
        scene: PathBuf,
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
        alpha: bool,
        #[arg(long)]
        json: bool,
    },
    Mcp,
}

pub(crate) fn load_scene(path: &Path) -> Result<Scene> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let scene = kino_core::parse_scene(&text)
        .with_context(|| format!("failed to parse kino scene {}", path.display()))?;
    Ok(scene)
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

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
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
        Commands::Schema => {
            let schema = scene_schema()?;
            println!("{}", serde_json::to_string_pretty(&schema)?);
        }
        Commands::Fonts { json } => {
            let fonts = mcp::font_catalog();
            if json {
                println!("{}", serde_json::to_string_pretty(&fonts)?);
            } else {
                for f in &fonts {
                    println!(
                        "{:<18} {:<17} {:<6} {:<12} {}",
                        f.id, f.family, f.class, f.weights, f.use_for
                    );
                }
                println!("\nitalic: wrap words in *stars* (em_style is italic); set em_font for a second face");
            }
        }
        Commands::Spark { seed, json } => {
            let s = seed.unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            });
            let spark = generate_spark(s);
            if json {
                println!("{}", serde_json::to_string_pretty(&spark)?);
            } else {
                println!("seed:     {}", spark.seed);
                println!("lens:     {}", spark.lens);
                println!("framing:  {}", spark.framing);
                println!("rhythm:   {}", spark.rhythm);
                println!("palette:  {}", spark.color_polarity);
                println!("finish:   {}", spark.finish);
            }
        }
        Commands::Fmt { scene: path, write } => {
            let scene = load_scene(&path)?;
            let formatted = format_scene(&scene)?;
            if write {
                std::fs::write(&path, formatted)?;
            } else {
                print!("{formatted}");
            }
        }
        Commands::Check { scene: path, json } => {
            let scene = load_scene(&path)?;
            let report = check_scene(&scene);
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
            json,
        } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;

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
                    println!("rhythm ({:.1}s, {} segments)", rep.duration, rep.animated_segments);
                    println!("  energy:    [{sparkline}]  range={:.2}  rest={:.0}%", rep.dynamic_range, rep.rest_ratio * 100.0);
                    println!(
                        "  ease:      {} ({:.0}%)",
                        rep.dominant_ease.as_deref().unwrap_or("none"),
                        rep.dominant_ease_share * 100.0
                    );
                    println!(
                        "  duration:  {}ms ({:.0}%)",
                        rep.dominant_duration_ms.unwrap_or(0),
                        rep.dominant_duration_share * 100.0
                    );
                    println!(
                        "  centering: {:.0}%  slide_syndrome={}",
                        rep.centered_share * 100.0,
                        rep.slide_syndrome_risk
                    );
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
        Commands::Compare {
            scenes,
            at,
            size,
            out,
            json,
        } => {
            let res = render_compare(&scenes, &at, &size, &out)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "compare ({} scenes) -> {} ({}x{}, {} ms)",
                    res.count, res.output, res.width, res.height, res.elapsed_ms
                );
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
            alpha,
            json,
        } => {
            let scene = load_scene(&path)?;
            let t = eval_cli_time(&at, &scene)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let backend = UltrafastBackend::discover();
            let chosen_size = if full {
                None
            } else {
                Some(size.unwrap_or_else(|| "960x540".to_string()))
            };
            let res = backend.render_frame(
                &resolved,
                &out,
                &FrameOptions {
                    at: t,
                    size: chosen_size,
                    alpha,
                    base_dir: parent_dir(&path),
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "frame -> {} ({} ms, backend={})",
                    res.output, res.elapsed_ms, res.backend
                );
            }
        }
        Commands::Sheet {
            scene: path,
            out,
            frames,
            times,
            columns,
            json,
        } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let mut parsed = Vec::new();
            for part in times.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
                parsed.push(eval_cli_time(part, &scene)?);
            }
            let parsed_times = if parsed.is_empty() { None } else { Some(parsed) };
            let backend = UltrafastBackend::discover();
            let res = backend.render_sheet(
                &resolved,
                &out,
                &SheetOptions {
                    count: frames as usize,
                    times: parsed_times,
                    columns: columns.map(usize::from),
                    base_dir: parent_dir(&path),
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "sheet -> {} ({} ms, backend={})",
                    res.output, res.elapsed_ms, res.backend
                );
            }
        }
        Commands::Render {
            scene: path,
            out,
            quality,
            size,
            fps,
            codec,
            alpha,
            json,
        } => {
            let scene = load_scene(&path)?;
            let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
            let backend = UltrafastBackend::discover();
            let res = backend.render_video(
                &resolved,
                &out,
                &RenderOptions {
                    quality,
                    size,
                    fps,
                    codec,
                    alpha,
                    base_dir: parent_dir(&path),
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "render -> {} ({} ms, backend={})\n{}",
                    res.output, res.elapsed_ms, res.backend, res.detail
                );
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
}
