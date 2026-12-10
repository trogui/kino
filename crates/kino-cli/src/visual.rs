use crate::compare::decode_rgba;
use anyhow::{anyhow, Result};
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{
    analyze_rhythm, inspect_scene, rhythm::score_arc_match, Backend, EnergyBucket, RectBox,
    ResolvedScene, SheetOptions,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualContrastCheck {
    pub node_id: String,
    pub time: f64,
    pub text_color: String,
    pub sampled_bg: String,
    pub contrast_ratio: f64,
    pub pass: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualRhythmReport {
    pub duration: f64,
    pub sampled_tiles: usize,
    pub elapsed_ms: u64,
    pub visual_peak_diff: f64,
    pub visual_mean_energy: f64,
    pub visual_rest_ratio: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc_declared: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual_arc_match: Option<f64>,
    pub visual_energy_curve: Vec<EnergyBucket>,
    pub contrast_checks: Vec<VisualContrastCheck>,
    pub low_contrast_count: usize,
}

pub fn analyze_visual_rhythm(
    scene: &ResolvedScene,
    base_dir: &Path,
    samples: usize,
) -> Result<VisualRhythmReport> {
    let started = Instant::now();
    let count = samples.clamp(8, 64);
    let cols = if count <= 24 { 6 } else { 8 };
    let rows = count.div_ceil(cols);
    let dur = scene.canvas.duration.max(0.1);
    let times: Vec<f64> = (0..count)
        .map(|i| (i as f64 + 0.5) / count as f64 * dur)
        .collect();

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("kino_vis_{}_{}.png", std::process::id(), stamp));

    let backend = UltrafastBackend::discover();
    backend.render_sheet(
        scene,
        &tmp,
        &SheetOptions {
            count,
            times: Some(times.clone()),
            columns: Some(cols),
            base_dir: base_dir.to_path_buf(),
        },
    )?;

    let (sheet_w, sheet_h, rgba) = decode_rgba(&tmp)?;
    let _ = std::fs::remove_file(&tmp);

    let (gutter, tile_w, tile_h) = detect_sheet_grid(sheet_w as usize, sheet_h as usize, cols, rows);
    if tile_w < 8 || tile_h < 8 {
        return Err(anyhow!("visual sheet tiles too small ({tile_w}x{tile_h})"));
    }

    let mut raw_diffs = vec![0.0_f64; count];
    for i in 1..count {
        let d = tile_diff(&rgba, sheet_w as usize, gutter, tile_w, tile_h, cols, i - 1, i);
        raw_diffs[i] = d;
    }
    if count > 1 {
        raw_diffs[0] = raw_diffs[1] * 0.5;
    }

    let peak_diff = raw_diffs.iter().copied().fold(0.0_f64, f64::max);
    let norm = if peak_diff > 1e-6 { peak_diff } else { 1.0 };

    let mut curve = Vec::with_capacity(count);
    let mut sum_e = 0.0;
    let mut rest_n = 0usize;
    for i in 0..count {
        let e = (raw_diffs[i] / norm).clamp(0.0, 1.0);
        sum_e += e;
        if e < 0.12 {
            rest_n += 1;
        }
        curve.push(EnergyBucket {
            t: (times[i] * 100.0).round() / 100.0,
            energy: (e * 1000.0).round() / 1000.0,
        });
    }

    let mean_energy = sum_e / count as f64;
    let rest_ratio = rest_n as f64 / count as f64;

    let static_rhythm = analyze_rhythm(scene);
    let arc_declared = static_rhythm.arc_declared.clone();
    let visual_arc_match = arc_declared
        .as_deref()
        .map(|arc| score_arc_match(arc, &curve));

    let cw = scene.canvas.width.max(1) as f64;
    let ch = scene.canvas.height.max(1) as f64;
    let mut text_colors: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    collect_text_colors(&scene.nodes, &mut text_colors);
    for shot in &scene.shots {
        collect_text_colors(&shot.nodes, &mut text_colors);
    }
    collect_text_colors(&scene.hud, &mut text_colors);

    let mut worst_by_node: std::collections::BTreeMap<String, VisualContrastCheck> =
        std::collections::BTreeMap::new();

    for (idx, &t) in times.iter().enumerate() {
        let insp = inspect_scene(scene, t, None);
        for n in &insp.nodes {
            if n.kind != "text" || !n.visible || n.opacity < 0.45 {
                continue;
            }
            let Some(color_hex) = text_colors.get(&n.pointer) else {
                continue;
            };
            let Some(fg_rgb) = kino_core::check::parse_hex_rgb(color_hex) else {
                continue;
            };
            let screen_box = project_node_box(n.ink_box, &n.pointer, scene, t);
            if screen_box.right() <= 0.0
                || screen_box.bottom() <= 0.0
                || screen_box.x >= cw
                || screen_box.y >= ch
            {
                continue;
            }
            let bg_rgb = sample_box_border_rgb(
                &rgba,
                sheet_w as usize,
                gutter,
                tile_w,
                tile_h,
                cols,
                idx,
                (screen_box.x / cw).clamp(0.0, 1.0),
                (screen_box.y / ch).clamp(0.0, 1.0),
                (screen_box.width / cw).clamp(0.0, 1.0),
                (screen_box.height / ch).clamp(0.0, 1.0),
            );
            let ratio = wcag_contrast(fg_rgb, bg_rgb);
            let bg_hex = format!(
                "#{:02x}{:02x}{:02x}",
                (bg_rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                (bg_rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                (bg_rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8,
            );
            let entry = VisualContrastCheck {
                node_id: n.id.clone(),
                time: (t * 100.0).round() / 100.0,
                text_color: color_hex.clone(),
                sampled_bg: bg_hex,
                contrast_ratio: (ratio * 100.0).round() / 100.0,
                pass: ratio >= 3.0,
            };
            match worst_by_node.get(&n.pointer) {
                Some(prev) if prev.contrast_ratio <= entry.contrast_ratio => {}
                _ => {
                    worst_by_node.insert(n.pointer.clone(), entry);
                }
            }
        }
    }

    let contrast_checks: Vec<VisualContrastCheck> = worst_by_node.into_values().collect();
    let low_contrast_count = contrast_checks.iter().filter(|c| !c.pass).count();

    Ok(VisualRhythmReport {
        duration: dur,
        sampled_tiles: count,
        elapsed_ms: started.elapsed().as_millis() as u64,
        visual_peak_diff: (peak_diff * 1000.0).round() / 1000.0,
        visual_mean_energy: (mean_energy * 1000.0).round() / 1000.0,
        visual_rest_ratio: (rest_ratio * 1000.0).round() / 1000.0,
        arc_declared,
        visual_arc_match: visual_arc_match.map(|v| (v * 1000.0).round() / 1000.0),
        visual_energy_curve: curve,
        contrast_checks,
        low_contrast_count,
    })
}

fn detect_sheet_grid(sheet_w: usize, sheet_h: usize, cols: usize, rows: usize) -> (usize, usize, usize) {
    let g = 8usize;
    let pad_w = (cols + 1) * g;
    let pad_h = (rows + 1) * g;
    if sheet_w > pad_w
        && sheet_h > pad_h
        && (sheet_w - pad_w) % cols == 0
        && (sheet_h - pad_h) % rows == 0
    {
        (g, (sheet_w - pad_w) / cols, (sheet_h - pad_h) / rows)
    } else {
        (0, sheet_w / cols.max(1), sheet_h / rows.max(1))
    }
}

fn project_node_box(rect: RectBox, pointer: &str, scene: &ResolvedScene, t: f64) -> RectBox {
    if pointer.starts_with("/hud") {
        return rect;
    }
    let shot = pointer
        .strip_prefix("/shots/")
        .and_then(|rest| rest.split('/').next())
        .and_then(|idx| idx.parse::<usize>().ok())
        .and_then(|idx| scene.shots.get(idx));
    let (camera, local_t) = match shot {
        Some(shot) => (shot.camera.as_ref(), t - shot.start),
        None => (scene.camera.as_ref(), t),
    };
    match camera {
        Some(cam) => project_box_through_camera(rect, cam, scene, local_t),
        None => rect,
    }
}

fn project_box_through_camera(
    rect: RectBox,
    cam: &kino_core::scene::ResolvedCamera,
    scene: &ResolvedScene,
    t: f64,
) -> RectBox {
    let cw = scene.canvas.width.max(1) as f64;
    let ch = scene.canvas.height.max(1) as f64;
    let cx = cw * 0.5;
    let cy = ch * 0.5;
    let [px, py] = cam.pan.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
    let zoom = cam.zoom.as_ref().map(|a| a.eval(t)).unwrap_or(1.0);
    let rot_rad = cam
        .rotation
        .as_ref()
        .map(|a| -a.eval(t).to_radians())
        .unwrap_or(0.0);
    let (cos, sin) = (rot_rad.cos(), rot_rad.sin());
    let corners = [
        [rect.x, rect.y],
        [rect.right(), rect.y],
        [rect.right(), rect.bottom()],
        [rect.x, rect.bottom()],
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for [x, y] in corners {
        let dx = (x - cx - px) * zoom;
        let dy = (y - cy - py) * zoom;
        let sx = dx * cos - dy * sin + cx;
        let sy = dx * sin + dy * cos + cy;
        min_x = min_x.min(sx);
        min_y = min_y.min(sy);
        max_x = max_x.max(sx);
        max_y = max_y.max(sy);
    }
    RectBox {
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(0.0),
        height: (max_y - min_y).max(0.0),
    }
}

#[allow(clippy::too_many_arguments)]
fn tile_diff(
    rgba: &[u8],
    sheet_w: usize,
    gutter: usize,
    tile_w: usize,
    tile_h: usize,
    cols: usize,
    a: usize,
    b: usize,
) -> f64 {
    let ax = gutter + (a % cols) * (tile_w + gutter);
    let ay = gutter + (a / cols) * (tile_h + gutter);
    let bx = gutter + (b % cols) * (tile_w + gutter);
    let by = gutter + (b / cols) * (tile_h + gutter);
    let badge_w = tile_w / 4;
    let badge_h = (tile_h as f64 * 0.16) as usize;
    let step = (tile_w / 64).max(1);
    let mut sum = 0.0_f64;
    let mut samples = 0usize;
    let mut y = 2usize;
    while y + 2 < tile_h {
        let mut x = 2usize;
        while x + 2 < tile_w {
            if !(x < badge_w && y < badge_h) {
                let ia = ((ay + y) * sheet_w + (ax + x)) * 4;
                let ib = ((by + y) * sheet_w + (bx + x)) * 4;
                let dr = (rgba[ia] as f64 - rgba[ib] as f64).abs();
                let dg = (rgba[ia + 1] as f64 - rgba[ib + 1] as f64).abs();
                let db = (rgba[ia + 2] as f64 - rgba[ib + 2] as f64).abs();
                sum += (dr + dg + db) / (3.0 * 255.0);
                samples += 1;
            }
            x += step;
        }
        y += step;
    }
    if samples > 0 {
        sum / samples as f64
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
fn sample_box_border_rgb(
    rgba: &[u8],
    sheet_w: usize,
    gutter: usize,
    tile_w: usize,
    tile_h: usize,
    cols: usize,
    tile_idx: usize,
    nx: f64,
    ny: f64,
    nw: f64,
    nh: f64,
) -> [f64; 3] {
    let ox = gutter + (tile_idx % cols) * (tile_w + gutter);
    let oy = gutter + (tile_idx / cols) * (tile_h + gutter);
    let badge_w = tile_w / 4;
    let badge_h = (tile_h as f64 * 0.16) as usize;
    let x0 = ((nx * tile_w as f64).floor() as isize).clamp(0, tile_w as isize - 1);
    let y0 = ((ny * tile_h as f64).floor() as isize).clamp(0, tile_h as isize - 1);
    let x1 = (((nx + nw) * tile_w as f64).ceil() as isize).clamp(x0 + 1, tile_w as isize - 1);
    let y1 = (((ny + nh) * tile_h as f64).ceil() as isize).clamp(y0 + 1, tile_h as isize - 1);

    let pad = 3isize;
    let rx0 = (x0 - pad).clamp(0, tile_w as isize - 1) as usize;
    let ry0 = (y0 - pad).clamp(0, tile_h as isize - 1) as usize;
    let rx1 = (x1 + pad).clamp(0, tile_w as isize - 1) as usize;
    let ry1 = (y1 + pad).clamp(0, tile_h as isize - 1) as usize;

    let mut r_sum = 0.0;
    let mut g_sum = 0.0;
    let mut b_sum = 0.0;
    let mut n = 0usize;

    let mut sample_pt = |px: usize, py: usize| {
        if px < badge_w && py < badge_h {
            return;
        }
        let idx = ((oy + py) * sheet_w + (ox + px)) * 4;
        r_sum += rgba[idx] as f64 / 255.0;
        g_sum += rgba[idx + 1] as f64 / 255.0;
        b_sum += rgba[idx + 2] as f64 / 255.0;
        n += 1;
    };

    for x in (rx0..=rx1).step_by(2) {
        sample_pt(x, ry0);
        sample_pt(x, ry1);
    }
    for y in (ry0..=ry1).step_by(2) {
        sample_pt(rx0, y);
        sample_pt(rx1, y);
    }

    if n == 0 {
        let px = rx1.min(tile_w - 1);
        let py = ry1.min(tile_h - 1);
        let idx = ((oy + py) * sheet_w + (ox + px)) * 4;
        return [
            rgba[idx] as f64 / 255.0,
            rgba[idx + 1] as f64 / 255.0,
            rgba[idx + 2] as f64 / 255.0,
        ];
    }
    [r_sum / n as f64, g_sum / n as f64, b_sum / n as f64]
}

fn collect_text_colors(
    nodes: &[kino_core::ResolvedNode],
    out: &mut std::collections::BTreeMap<String, String>,
) {
    for n in nodes {
        match &n.content {
            kino_core::ResolvedContent::Text { color, .. } => {
                out.insert(n.pointer.clone(), color.clone());
            }
            kino_core::ResolvedContent::Group { children, .. } => {
                collect_text_colors(children, out);
            }
            _ => {}
        }
    }
}

fn rel_luma([r, g, b]: [f64; 3]) -> f64 {
    let lin = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn wcag_contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = rel_luma(a);
    let lb = rel_luma(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}
