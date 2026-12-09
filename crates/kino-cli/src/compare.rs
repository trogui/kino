use anyhow::{anyhow, Context, Result};
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{resolve_scene, Backend, FrameOptions, MarkerTable, Scene, TimeSpec};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareResult {
    pub output: String,
    pub count: usize,
    pub width: u32,
    pub height: u32,
    pub elapsed_ms: u64,
}

pub fn render_compare(
    scene_paths: &[PathBuf],
    at_raw: &str,
    size: &str,
    out_path: &Path,
) -> Result<CompareResult> {
    if scene_paths.len() < 2 {
        return Err(anyhow!("compare requires at least 2 scene files"));
    }
    let started = Instant::now();
    let backend = UltrafastBackend::discover();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    let mut decoded: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(scene_paths.len());
    let mut temp_files = Vec::new();

    for (idx, path) in scene_paths.iter().enumerate() {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let scene: Scene = serde_json::from_str(&text)
            .with_context(|| format!("failed to parse {}", path.display()))?;
        let markers = MarkerTable::resolve_all(&scene.markers)
            .map_err(|(m, e)| anyhow!("marker `{m}` error: {e}"))?;
        let spec = if let Ok(v) = at_raw.parse::<f64>() {
            TimeSpec::Seconds(v)
        } else {
            TimeSpec::Expr(at_raw.to_string())
        };
        let t = markers.eval(&spec).map_err(|e| anyhow!("{e}"))?;
        let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
        let base_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));

        let target_h = parse_target_height(size).unwrap_or(360);
        let cw = scene.canvas.width.max(1) as f64;
        let ch = scene.canvas.height.max(1) as f64;
        let scale = target_h as f64 / ch;
        let out_w = (((cw * scale) / 2.0).round() as u32 * 2).max(2);
        let out_h = ((target_h / 2) * 2).max(2);
        let frame_size = format!("{out_w}x{out_h}");

        let tmp = std::env::temp_dir().join(format!(
            "kino_cmp_{}_{}_{}.png",
            std::process::id(),
            stamp,
            idx
        ));
        backend.render_frame(
            &resolved,
            &tmp,
            &FrameOptions {
                at: t,
                size: Some(frame_size),
                alpha: false,
                base_dir,
            },
        )?;
        let img = decode_rgba(&tmp)?;
        decoded.push(img);
        temp_files.push(tmp);
    }

    for f in temp_files {
        let _ = std::fs::remove_file(f);
    }

    let gap = 16u32;
    let pad = 16u32;
    let total_w: u32 =
        pad * 2 + decoded.iter().map(|(w, _, _)| *w).sum::<u32>() + gap * (decoded.len() as u32 - 1);
    let max_h: u32 = decoded.iter().map(|(_, h, _)| *h).max().unwrap_or(1);
    let total_h = pad * 2 + max_h;

    let mut canvas = vec![0u8; (total_w as usize) * (total_h as usize) * 4];
    for chunk in canvas.chunks_exact_mut(4) {
        chunk[0] = 18;
        chunk[1] = 19;
        chunk[2] = 22;
        chunk[3] = 255;
    }

    let mut x_cursor = pad;
    for (w, h, rgba) in &decoded {
        let y_off = pad + (max_h - *h) / 2;
        for row in 0..(*h as usize) {
            let src_start = row * (*w as usize) * 4;
            let dst_start = ((y_off as usize + row) * (total_w as usize) + x_cursor as usize) * 4;
            let len = (*w as usize) * 4;
            canvas[dst_start..dst_start + len].copy_from_slice(&rgba[src_start..src_start + len]);
        }
        x_cursor += *w + gap;
    }

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(out_path)
        .with_context(|| format!("failed to create {}", out_path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), total_w, total_h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&canvas)?;

    Ok(CompareResult {
        output: out_path.display().to_string(),
        count: decoded.len(),
        width: total_w,
        height: total_h,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn parse_target_height(size: &str) -> Option<u32> {
    if let Some((_, h)) = size.split_once('x') {
        return h.parse::<u32>().ok();
    }
    size.trim_end_matches('p').parse::<u32>().ok()
}

fn decode_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let file = File::open(path)?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    let bytes = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for c in bytes.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        _ => return Err(anyhow!("unsupported PNG color type {:?}", info.color_type)),
    };
    Ok((info.width, info.height, rgba))
}
