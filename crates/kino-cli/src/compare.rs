use crate::{ensure_previewable, eval_cli_time, load_scene, parent_dir};
use anyhow::{anyhow, Context, Result};
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{
    fingerprint_distance, fingerprint_scene, resolve_scene, structural_distance, Backend,
    FrameOptions, SceneFingerprint,
};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairDistance {
    pub a: String,
    pub b: String,
    pub distance: f64,
    pub structural_distance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_distance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_structural_distance: Option<f64>,
    pub color_variant_warning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareResult {
    pub output: String,
    pub count: usize,
    pub width: u32,
    pub height: u32,
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub distances: Vec<PairDistance>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

pub fn render_compare(
    scene_paths: &[PathBuf],
    at_raw: &str,
    size: &str,
    out_path: &Path,
    compute_distance: bool,
) -> Result<CompareResult> {
    if scene_paths.len() < 2 {
        return Err(anyhow!(
            "compare needs at least 2 scene files, got {}",
            scene_paths.len()
        ));
    }
    let target_h = parse_target_height(size).ok_or_else(|| {
        anyhow!("invalid size `{size}`: use WIDTHxHEIGHT (`640x360`) or a height (`360`, `360p`)")
    })?;
    let started = Instant::now();
    let backend = UltrafastBackend::discover();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    let mut decoded: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(scene_paths.len());
    let mut fingerprints: Vec<(String, SceneFingerprint)> = Vec::new();
    let mut temp_files = Vec::new();

    for (idx, path) in scene_paths.iter().enumerate() {
        let scene = load_scene(path)?;
        ensure_previewable(path, &scene)?;
        let t = eval_cli_time(at_raw, &scene)
            .with_context(|| format!("--at for {}", path.display()))?;
        let resolved = resolve_scene(&scene)
            .map_err(|e| anyhow!("{}: {e}", path.display()))?;
        if compute_distance {
            let label = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            fingerprints.push((label, fingerprint_scene(&resolved)));
        }
        let base_dir = parent_dir(path);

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

    let (distances, warnings) = if compute_distance {
        compute_pair_frame_distances(&fingerprints, &decoded)
    } else {
        (Vec::new(), Vec::new())
    };

    Ok(CompareResult {
        output: out_path.display().to_string(),
        count: decoded.len(),
        width: total_w,
        height: total_h,
        elapsed_ms: started.elapsed().as_millis() as u64,
        distances,
        warnings,
    })
}

pub fn compute_pair_frame_distances(
    fingerprints: &[(String, SceneFingerprint)],
    decoded: &[(u32, u32, Vec<u8>)],
) -> (Vec<PairDistance>, Vec<String>) {
    const W: u32 = 64;
    const H: u32 = 36;
    let thumbs: Vec<(Vec<f64>, Vec<f64>, Vec<f64>)> = decoded
        .iter()
        .map(|(w, h, rgba)| frame_signature(rgba, *w, *h, W, H))
        .collect();
    let mut distances = Vec::new();
    let mut warnings = Vec::new();
    for i in 0..fingerprints.len() {
        for j in (i + 1)..fingerprints.len() {
            let (a_name, a_fp) = &fingerprints[i];
            let (b_name, b_fp) = &fingerprints[j];
            let scene_d = fingerprint_distance(a_fp, b_fp);
            let scene_sd = structural_distance(a_fp, b_fp);
            let (frame_d, frame_sd) = match (thumbs.get(i), thumbs.get(j)) {
                (Some(a), Some(b)) => compare_frame_signatures(a, b),
                _ => (scene_d, scene_sd),
            };
            let color_variant_warning = frame_sd < 0.16 && (frame_d < 0.12 || scene_sd < 0.25);
            if color_variant_warning {
                warnings.push(format!(
                    "{a_name} vs {b_name}: structural_distance={frame_sd:.3}, distance={frame_d:.3} at this frame — likely a color variant rather than a distinct direction"
                ));
            }
            distances.push(PairDistance {
                a: a_name.clone(),
                b: b_name.clone(),
                distance: (frame_d * 1000.0).round() / 1000.0,
                structural_distance: (frame_sd * 1000.0).round() / 1000.0,
                scene_distance: Some((scene_d * 1000.0).round() / 1000.0),
                scene_structural_distance: Some((scene_sd * 1000.0).round() / 1000.0),
                color_variant_warning,
            });
        }
    }
    (distances, warnings)
}

fn frame_signature(rgba: &[u8], src_w: u32, src_h: u32, tw: u32, th: u32) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let n = (tw * th) as usize;
    let mut rgb = vec![0.0_f64; n * 3];
    let mut luma = vec![0.0_f64; n];
    let sw = src_w.max(1) as f64;
    let sh = src_h.max(1) as f64;
    for dy in 0..th {
        let sy0 = ((dy as f64) * sh / th as f64).floor() as u32;
        let sy1 = (((dy + 1) as f64) * sh / th as f64).ceil() as u32;
        let sy0 = sy0.min(src_h.saturating_sub(1));
        let sy1 = sy1.max(sy0 + 1).min(src_h);
        for dx in 0..tw {
            let sx0 = ((dx as f64) * sw / tw as f64).floor() as u32;
            let sx1 = (((dx + 1) as f64) * sw / tw as f64).ceil() as u32;
            let sx0 = sx0.min(src_w.saturating_sub(1));
            let sx1 = sx1.max(sx0 + 1).min(src_w);
            let mut sr = 0.0;
            let mut sg = 0.0;
            let mut sb = 0.0;
            let mut cnt = 0.0_f64;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let idx = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
                    sr += rgba[idx] as f64 / 255.0;
                    sg += rgba[idx + 1] as f64 / 255.0;
                    sb += rgba[idx + 2] as f64 / 255.0;
                    cnt += 1.0;
                }
            }
            let c = cnt.max(1.0);
            let r = sr / c;
            let g = sg / c;
            let b = sb / c;
            let p = (dy * tw + dx) as usize;
            rgb[p * 3] = r;
            rgb[p * 3 + 1] = g;
            rgb[p * 3 + 2] = b;
            luma[p] = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        }
    }
    let mut edges = vec![0.0_f64; n];
    let w = tw as usize;
    let h = th as usize;
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let gx = luma[y * w + (x + 1)] - luma[y * w + (x - 1)];
            let gy = luma[(y + 1) * w + x] - luma[(y - 1) * w + x];
            edges[y * w + x] = gx.hypot(gy);
        }
    }
    (rgb, luma, edges)
}

fn compare_frame_signatures(
    a: &(Vec<f64>, Vec<f64>, Vec<f64>),
    b: &(Vec<f64>, Vec<f64>, Vec<f64>),
) -> (f64, f64) {
    let n = a.1.len().max(1) as f64;
    let rgb_diff = a
        .0
        .iter()
        .zip(&b.0)
        .map(|(x, y)| (x - y).abs())
        .sum::<f64>()
        / (n * 3.0);

    let norm_vec = |v: &[f64]| -> Vec<f64> {
        let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
        let var = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / v.len().max(1) as f64;
        let std = var.sqrt();
        if std < 1e-4 {
            vec![0.0; v.len()]
        } else {
            v.iter().map(|x| (x - mean) / std).collect()
        }
    };
    let corr_dist = |va: &[f64], vb: &[f64]| -> f64 {
        let na = norm_vec(va);
        let nb = norm_vec(vb);
        let a_zero = na.iter().all(|&x| x == 0.0);
        let b_zero = nb.iter().all(|&x| x == 0.0);
        if a_zero && b_zero {
            return 0.0;
        }
        if a_zero || b_zero {
            return 1.0;
        }
        let dot: f64 = na.iter().zip(&nb).map(|(x, y)| x * y).sum::<f64>() / na.len().max(1) as f64;
        (1.0 - dot.abs().clamp(0.0, 1.0)).clamp(0.0, 1.0)
    };
    let edge_dist = corr_dist(&a.2, &b.2);
    let luma_dist = corr_dist(&a.1, &b.1);
    let struct_dist = (0.65 * edge_dist + 0.35 * luma_dist).clamp(0.0, 1.0);
    let frame_dist = (0.55 * rgb_diff.min(1.0) + 0.45 * struct_dist).clamp(0.0, 1.0);
    (frame_dist, struct_dist)
}

pub fn convert_to_greyscale_thumb(path: &Path, target_w: u32, target_h: u32) -> Result<()> {
    let (src_w, src_h, rgba) = decode_rgba(path)?;
    let grey = build_greyscale_thumb(&rgba, src_w, src_h, target_w, target_h);
    let file = File::create(path)
        .with_context(|| format!("failed to overwrite thumbnail {}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), target_w, target_h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&grey)?;
    Ok(())
}

pub fn build_greyscale_thumb(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    target_w: u32,
    target_h: u32,
) -> Vec<u8> {
    let tw = target_w.max(1);
    let th = target_h.max(1);
    let sw = src_w.max(1) as f64;
    let sh = src_h.max(1) as f64;
    let scale = (tw as f64 / sw).min(th as f64 / sh);
    let fit_w = ((sw * scale).round() as u32).clamp(1, tw);
    let fit_h = ((sh * scale).round() as u32).clamp(1, th);
    let x_off = (tw - fit_w) / 2;
    let y_off = (th - fit_h) / 2;

    let mut out = vec![18u8; (tw as usize) * (th as usize)];
    for dy in 0..fit_h {
        let sy0 = ((dy as f64) * sh / fit_h as f64).floor() as u32;
        let sy1 = (((dy + 1) as f64) * sh / fit_h as f64).ceil() as u32;
        let sy0 = sy0.min(src_h.saturating_sub(1));
        let sy1 = sy1.max(sy0 + 1).min(src_h);
        for dx in 0..fit_w {
            let sx0 = ((dx as f64) * sw / fit_w as f64).floor() as u32;
            let sx1 = (((dx + 1) as f64) * sw / fit_w as f64).ceil() as u32;
            let sx0 = sx0.min(src_w.saturating_sub(1));
            let sx1 = sx1.max(sx0 + 1).min(src_w);

            let mut sum = 0.0_f64;
            let mut count = 0u32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let idx = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
                    let r = rgba[idx] as f64;
                    let g = rgba[idx + 1] as f64;
                    let b = rgba[idx + 2] as f64;
                    sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    count += 1;
                }
            }
            let lum = if count > 0 {
                (sum / count as f64).round().clamp(0.0, 255.0) as u8
            } else {
                0
            };
            out[((y_off + dy) as usize) * (tw as usize) + (x_off + dx) as usize] = lum;
        }
    }
    out
}

pub fn thumb_render_size(canvas_w: u32, canvas_h: u32) -> String {
    let cw = canvas_w.max(1) as f64;
    let ch = canvas_h.max(1) as f64;
    let scale = (320.0 / cw).min(180.0 / ch);
    let w = (((cw * scale) / 2.0).round() as u32 * 2).max(32);
    let h = (((ch * scale) / 2.0).round() as u32 * 2).max(32);
    format!("{w}x{h}")
}

pub fn default_preview_size(canvas_w: u32, canvas_h: u32) -> String {
    let cw = canvas_w.max(1) as f64;
    let ch = canvas_h.max(1) as f64;
    let scale = (960.0 / cw.max(ch)).min(1.0);
    let w = (((cw * scale) / 2.0).round() as u32 * 2).max(2);
    let h = (((ch * scale) / 2.0).round() as u32 * 2).max(2);
    format!("{w}x{h}")
}

fn parse_target_height(size: &str) -> Option<u32> {
    let size = size.trim().to_ascii_lowercase();
    let h = match size.split_once('x') {
        Some((w, h)) => {
            w.trim().parse::<u32>().ok()?;
            h.trim().parse::<u32>().ok()?
        }
        None => size.trim_end_matches('p').parse::<u32>().ok()?,
    };
    (16..=4320).contains(&h).then_some(h)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoopReport {
    pub duration: f64,
    pub first_t: f64,
    pub last_t: f64,
    pub psnr_db: f64,
    pub mean_abs_diff: f64,
    pub max_diff: u8,
    pub seamless: bool,
    pub elapsed_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

pub fn verify_loop(
    scene_path: &Path,
    size: &str,
    out_path: Option<&Path>,
) -> Result<LoopReport> {
    let target_h = parse_target_height(size).ok_or_else(|| {
        anyhow!("invalid size `{size}`: use WIDTHxHEIGHT (`960x540`) or a height (`540`, `540p`)")
    })?;
    let started = Instant::now();
    let scene = load_scene(scene_path)?;
    ensure_previewable(scene_path, &scene)?;
    let resolved = resolve_scene(&scene).map_err(|e| anyhow!("{e}"))?;
    let base_dir = parent_dir(scene_path);
    let backend = UltrafastBackend::discover();

    let cw = scene.canvas.width.max(1) as f64;
    let ch = scene.canvas.height.max(1) as f64;
    let scale = target_h as f64 / ch;
    let out_w = (((cw * scale) / 2.0).round() as u32 * 2).max(2);
    let out_h = ((target_h / 2) * 2).max(2);
    let frame_size = format!("{out_w}x{out_h}");

    let first_t = 0.0;
    let last_t = (scene.canvas.duration - 1.0 / scene.canvas.fps.max(1.0)).max(0.0);

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_a = std::env::temp_dir().join(format!("kino_loop_a_{}_{}.png", std::process::id(), stamp));
    let tmp_b = std::env::temp_dir().join(format!("kino_loop_b_{}_{}.png", std::process::id(), stamp));

    backend.render_frame(
        &resolved,
        &tmp_a,
        &FrameOptions {
            at: first_t,
            size: Some(frame_size.clone()),
            alpha: false,
            base_dir: base_dir.clone(),
        },
    )?;
    backend.render_frame(
        &resolved,
        &tmp_b,
        &FrameOptions {
            at: last_t,
            size: Some(frame_size),
            alpha: false,
            base_dir,
        },
    )?;

    let (wa, ha, rgba_a) = decode_rgba(&tmp_a)?;
    let (wb, hb, rgba_b) = decode_rgba(&tmp_b)?;
    let _ = std::fs::remove_file(&tmp_a);
    let _ = std::fs::remove_file(&tmp_b);

    let w = wa.min(wb);
    let h = ha.min(hb);
    let (psnr_db, mean_abs_diff, max_diff) = compute_loop_metrics(&rgba_a, &rgba_b, w, h, wa, wb);

    let output = if let Some(out_p) = out_path {
        let gap = 12u32;
        let pad = 12u32;
        let total_w = pad * 2 + w * 3 + gap * 2;
        let total_h = pad * 2 + h;
        let mut canvas = vec![0u8; (total_w as usize) * (total_h as usize) * 4];
        for px in canvas.chunks_exact_mut(4) {
            px[0] = 18;
            px[1] = 19;
            px[2] = 22;
            px[3] = 255;
        }
        for y in 0..h as usize {
            for x in 0..w as usize {
                let ia = (y * wa as usize + x) * 4;
                let ib = (y * wb as usize + x) * 4;
                let d0 = ((pad as usize + y) * total_w as usize + pad as usize + x) * 4;
                let d1 = ((pad as usize + y) * total_w as usize + (pad + w + gap) as usize + x) * 4;
                let d2 = ((pad as usize + y) * total_w as usize + (pad + (w + gap) * 2) as usize + x) * 4;
                canvas[d0..d0 + 4].copy_from_slice(&rgba_a[ia..ia + 4]);
                canvas[d1..d1 + 4].copy_from_slice(&rgba_b[ib..ib + 4]);
                let dr = (rgba_a[ia] as i16 - rgba_b[ib] as i16).unsigned_abs().saturating_mul(4).min(255) as u8;
                let dg = (rgba_a[ia + 1] as i16 - rgba_b[ib + 1] as i16).unsigned_abs().saturating_mul(4).min(255) as u8;
                let db = (rgba_a[ia + 2] as i16 - rgba_b[ib + 2] as i16).unsigned_abs().saturating_mul(4).min(255) as u8;
                canvas[d2] = dr;
                canvas[d2 + 1] = dg;
                canvas[d2 + 2] = db;
                canvas[d2 + 3] = 255;
            }
        }
        if let Some(parent) = out_p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(out_p)?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), total_w, total_h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&canvas)?;
        Some(out_p.display().to_string())
    } else {
        None
    };

    Ok(LoopReport {
        duration: scene.canvas.duration,
        first_t,
        last_t: (last_t * 10000.0).round() / 10000.0,
        psnr_db: (psnr_db * 100.0).round() / 100.0,
        mean_abs_diff: (mean_abs_diff * 100.0).round() / 100.0,
        max_diff,
        seamless: psnr_db >= 32.0 || mean_abs_diff <= 3.0,
        elapsed_ms: started.elapsed().as_millis() as u64,
        output,
    })
}

pub fn compute_loop_metrics(
    rgba_a: &[u8],
    rgba_b: &[u8],
    w: u32,
    h: u32,
    stride_a: u32,
    stride_b: u32,
) -> (f64, f64, u8) {
    let mut sq_sum = 0.0_f64;
    let mut abs_sum = 0.0_f64;
    let mut max_d = 0u8;
    let mut count = 0usize;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let ia = (y * stride_a as usize + x) * 4;
            let ib = (y * stride_b as usize + x) * 4;
            for c in 0..3 {
                let d = (rgba_a[ia + c] as i16 - rgba_b[ib + c] as i16).unsigned_abs() as u8;
                sq_sum += (d as f64) * (d as f64);
                abs_sum += d as f64;
                if d > max_d {
                    max_d = d;
                }
                count += 1;
            }
        }
    }
    if count == 0 {
        return (99.0, 0.0, 0);
    }
    let mse = sq_sum / count as f64;
    let psnr = if mse <= 1e-12 {
        99.0
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    };
    (psnr, abs_sum / count as f64, max_d)
}

pub(crate) fn decode_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_target_height("640x360"), Some(360));
        assert_eq!(parse_target_height("360p"), Some(360));
        assert_eq!(parse_target_height(" 720 "), Some(720));
        assert_eq!(parse_target_height("1920X1080"), Some(1080));
        assert_eq!(parse_target_height("foo"), None);
        assert_eq!(parse_target_height("axb"), None);
        assert_eq!(parse_target_height("0"), None);
    }

    #[test]
    fn greyscale_thumb_produces_exact_160x90() {
        let mut rgba = vec![0u8; 320 * 180 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = 200;
            px[1] = 100;
            px[2] = 50;
            px[3] = 255;
        }
        let grey = build_greyscale_thumb(&rgba, 320, 180, 160, 90);
        assert_eq!(grey.len(), 160 * 90);
        let expected = (0.2126_f64 * 200.0 + 0.7152 * 100.0 + 0.0722 * 50.0).round() as u8;
        assert_eq!(grey[0], expected);
        assert_eq!(grey[grey.len() - 1], expected);
    }

    #[test]
    fn loop_metrics_detect_identical_and_differing_frames() {
        let a = vec![100u8; 16 * 16 * 4];
        let (psnr_same, mean_same, max_same) = compute_loop_metrics(&a, &a, 16, 16, 16, 16);
        assert_eq!(psnr_same, 99.0);
        assert_eq!(mean_same, 0.0);
        assert_eq!(max_same, 0);

        let b = vec![110u8; 16 * 16 * 4];
        let (psnr_diff, mean_diff, max_diff) = compute_loop_metrics(&a, &b, 16, 16, 16, 16);
        assert!(psnr_diff > 27.0 && psnr_diff < 29.0);
        assert!((mean_diff - 10.0).abs() < 1e-6);
        assert_eq!(max_diff, 10);
    }

    #[test]
    fn default_preview_size_preserves_aspect_ratios() {
        assert_eq!(default_preview_size(1920, 1080), "960x540");
        assert_eq!(default_preview_size(1080, 1920), "540x960");
        assert_eq!(default_preview_size(1080, 1080), "960x960");
        assert_eq!(default_preview_size(1080, 1350), "768x960");
        assert_eq!(default_preview_size(640, 360), "640x360");
    }

    #[test]
    fn frame_distance_distinguishes_compositions_and_flags_color_swaps() {
        let make = |bg: [u8; 3], fg: [u8; 3], left_box: bool| -> (u32, u32, Vec<u8>) {
            let (w, h) = (64u32, 36u32);
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let in_fg = if left_box {
                        (4..24).contains(&x) && (6..30).contains(&y)
                    } else {
                        (38..60).contains(&x) && (12..24).contains(&y)
                    };
                    let c = if in_fg { fg } else { bg };
                    let idx = ((y * w + x) * 4) as usize;
                    rgba[idx] = c[0];
                    rgba[idx + 1] = c[1];
                    rgba[idx + 2] = c[2];
                    rgba[idx + 3] = 255;
                }
            }
            (w, h, rgba)
        };
        let a = frame_signature(&make([20, 40, 80], [240, 220, 200], true).2, 64, 36, 64, 36);
        let swap = frame_signature(&make([80, 20, 40], [200, 240, 220], true).2, 64, 36, 64, 36);
        let diff = frame_signature(&make([20, 40, 80], [240, 220, 200], false).2, 64, 36, 64, 36);
        let (_, sd_swap) = compare_frame_signatures(&a, &swap);
        let (_, sd_diff) = compare_frame_signatures(&a, &diff);
        assert!(sd_swap < 0.16, "sd_swap={sd_swap}");
        assert!(sd_diff > 0.5, "sd_diff={sd_diff}");
    }
}
