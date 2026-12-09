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
        #[arg(long, default_value = "0")]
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
        scenes: Vec<PathBuf>,
        #[arg(long, default_value = "1.5s")]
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
        #[arg(long, default_value = "0")]
        at: String,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long)]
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
        #[arg(long, default_value_t = 9)]
        frames: usize,
        #[arg(long)]
        times: Option<String>,
        #[arg(long)]
        columns: Option<usize>,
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

fn load_scene(path: &Path) -> Result<Scene> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let scene: Scene = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse kino scene {}", path.display()))?;
    Ok(scene)
}

fn eval_cli_time(raw: &str, scene: &Scene) -> Result<f64> {
    let markers = MarkerTable::resolve_all(&scene.markers)
        .map_err(|(m, e)| anyhow!("marker `{m}` error: {e}"))?;
    let spec = if let Ok(v) = raw.parse::<f64>() {
        TimeSpec::Seconds(v)
    } else {
        TimeSpec::Expr(raw.to_string())
    };
    markers.eval(&spec).map_err(|e| anyhow!("{e}"))
}

fn parent_dir(path: &Path) -> PathBuf {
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
                if report.audio_changed {
                    println!("audio: changed");
                }
                for m in &report.markers_changed {
                    println!("marker: {m}");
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
            let parsed_times = match times {
                Some(list) => {
                    let mut out_t = Vec::new();
                    for part in list.split(',') {
                        out_t.push(eval_cli_time(part.trim(), &scene)?);
                    }
                    Some(out_t)
                }
                None => None,
            };
            let backend = UltrafastBackend::discover();
            let res = backend.render_sheet(
                &resolved,
                &out,
                &SheetOptions {
                    count: frames,
                    times: parsed_times,
                    columns,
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
