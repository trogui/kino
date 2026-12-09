use crate::curve::ResolvedAnim;
use crate::layout::compute_layout;
use crate::scene::{ResolvedContent, ResolvedNode, ResolvedScene};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyBucket {
    pub t: f64,
    pub energy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RhythmReport {
    pub duration: f64,
    pub animated_segments: usize,
    pub peak_energy: f64,
    pub mean_energy: f64,
    pub dynamic_range: f64,
    pub rest_ratio: f64,
    pub dominant_ease: Option<String>,
    pub dominant_ease_share: f64,
    pub dominant_duration_ms: Option<u64>,
    pub dominant_duration_share: f64,
    pub centered_share: f64,
    pub slide_syndrome_risk: String,
    pub energy_curve: Vec<EnergyBucket>,
    pub notes: Vec<String>,
}

pub fn analyze_rhythm(scene: &ResolvedScene) -> RhythmReport {
    let layout = compute_layout(scene);
    let duration = scene.canvas.duration.max(0.1);
    let buckets = 24usize;
    let dt = duration / buckets as f64;
    let eps = (dt * 0.25).clamp(0.01, 0.05);

    let mut raw_energies = Vec::with_capacity(buckets);
    for i in 0..buckets {
        let t = (i as f64 + 0.5) * dt;
        let e = scene_motion_energy(scene, t, eps);
        raw_energies.push((t, e));
    }

    let peak_raw = raw_energies
        .iter()
        .map(|(_, e)| *e)
        .fold(0.0_f64, f64::max);
    let norm = if peak_raw > 1e-6 { peak_raw } else { 1.0 };

    let energy_curve: Vec<EnergyBucket> = raw_energies
        .iter()
        .map(|(t, e)| EnergyBucket {
            t: (*t * 100.0).round() / 100.0,
            energy: ((*e / norm) * 1000.0).round() / 1000.0,
        })
        .collect();

    let mean_energy = if energy_curve.is_empty() {
        0.0
    } else {
        energy_curve.iter().map(|b| b.energy).sum::<f64>() / energy_curve.len() as f64
    };
    let min_energy = energy_curve
        .iter()
        .map(|b| b.energy)
        .fold(f64::INFINITY, f64::min);
    let peak_energy = energy_curve
        .iter()
        .map(|b| b.energy)
        .fold(0.0_f64, f64::max);
    let dynamic_range = (peak_energy - min_energy.min(peak_energy)).max(0.0);
    let rest_count = energy_curve.iter().filter(|b| b.energy < 0.12).count();
    let rest_ratio = rest_count as f64 / buckets as f64;

    let mut ease_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut dur_counts: BTreeMap<u64, usize> = BTreeMap::new();
    let mut total_segments = 0usize;

    if let Some(cam) = &scene.camera {
        if let Some(p) = &cam.pan {
            collect_vec2_segments(p, &mut ease_counts, &mut dur_counts, &mut total_segments);
        }
        if let Some(z) = &cam.zoom {
            collect_f64_segments(z, &mut ease_counts, &mut dur_counts, &mut total_segments);
        }
        if let Some(r) = &cam.rotation {
            collect_f64_segments(r, &mut ease_counts, &mut dur_counts, &mut total_segments);
        }
    }

    for n in &scene.nodes {
        collect_node_segments(n, &mut ease_counts, &mut dur_counts, &mut total_segments);
    }

    let (dominant_ease, dominant_ease_share) = if total_segments > 0 {
        let (k, c) = ease_counts
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .unwrap();
        (Some(k), c as f64 / total_segments as f64)
    } else {
        (None, 0.0)
    };

    let (dominant_duration_ms, dominant_duration_share) = if total_segments > 0 {
        let (k, c) = dur_counts
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .unwrap();
        (Some(k), c as f64 / total_segments as f64)
    } else {
        (None, 0.0)
    };

    let canvas_cx = scene.canvas.width as f64 * 0.5;
    let center_tol = scene.canvas.width as f64 * 0.08;
    let mut leaf_count = 0usize;
    let mut centered_count = 0usize;
    for n in &scene.nodes {
        count_centered_leaves(n, &layout.boxes, canvas_cx, center_tol, &mut leaf_count, &mut centered_count);
    }
    let centered_share = if leaf_count > 0 {
        centered_count as f64 / leaf_count as f64
    } else {
        0.0
    };

    let mut notes = Vec::new();
    if total_segments == 0 {
        notes.push("Scene has no animated keyframes (static frame).".to_string());
    } else {
        if dominant_ease_share > 0.75 {
            if let Some(ref e) = dominant_ease {
                notes.push(format!(
                    "{:.0}% of motion segments share the same ease (`{e}`); mix contrasting curves for stronger pacing.",
                    dominant_ease_share * 100.0
                ));
            }
        }
        if dominant_duration_share > 0.75 && total_segments >= 4 {
            if let Some(ms) = dominant_duration_ms {
                notes.push(format!(
                    "{:.0}% of motion segments have identical duration (~{ms}ms); vary timing between fast hits and slow settles.",
                    dominant_duration_share * 100.0
                ));
            }
        }
        if rest_ratio < 0.15 {
            notes.push("Low breathing room (<15% rest buckets); add holds so viewers can register key beats.".to_string());
        }
        if dynamic_range < 0.35 && total_segments >= 3 {
            notes.push("Flat energy curve; introduce sharper contrast between bursts and stillness.".to_string());
        }
    }

    let slide_syndrome_risk = if centered_share >= 0.75 && dominant_ease_share >= 0.7 {
        notes.push("High slide-syndrome signal: most elements sit on the center axis with uniform motion.".to_string());
        "high"
    } else if centered_share >= 0.65 {
        notes.push("Moderate center-axis bias; consider asymmetric staging or edge-bleeding framing.".to_string());
        "medium"
    } else {
        "low"
    };

    RhythmReport {
        duration,
        animated_segments: total_segments,
        peak_energy: (peak_energy * 1000.0).round() / 1000.0,
        mean_energy: (mean_energy * 1000.0).round() / 1000.0,
        dynamic_range: (dynamic_range * 1000.0).round() / 1000.0,
        rest_ratio: (rest_ratio * 1000.0).round() / 1000.0,
        dominant_ease,
        dominant_ease_share: (dominant_ease_share * 1000.0).round() / 1000.0,
        dominant_duration_ms,
        dominant_duration_share: (dominant_duration_share * 1000.0).round() / 1000.0,
        centered_share: (centered_share * 1000.0).round() / 1000.0,
        slide_syndrome_risk: slide_syndrome_risk.to_string(),
        energy_curve,
        notes,
    }
}

fn scene_motion_energy(scene: &ResolvedScene, t: f64, eps: f64) -> f64 {
    let mut energy = 0.0;
    if let Some(cam) = &scene.camera {
        if let Some(p) = &cam.pan {
            let a = p.eval(t - eps);
            let b = p.eval(t + eps);
            energy += ((b[0] - a[0]).hypot(b[1] - a[1]) / (2.0 * eps)) * 0.015;
        }
        if let Some(z) = &cam.zoom {
            energy += ((z.eval(t + eps) - z.eval(t - eps)).abs() / (2.0 * eps)) * 4.0;
        }
        if let Some(r) = &cam.rotation {
            energy += ((r.eval(t + eps) - r.eval(t - eps)).abs() / (2.0 * eps)) * 0.2;
        }
    }
    for n in &scene.nodes {
        energy += node_motion_energy(n, t, eps);
    }
    energy
}

fn node_motion_energy(node: &ResolvedNode, t: f64, eps: f64) -> f64 {
    if t < node.time_in - eps || t > node.time_out + eps {
        return 0.0;
    }
    let mut energy = 0.0;
    let op_d = (node.opacity.eval(t + eps) - node.opacity.eval(t - eps)).abs() / (2.0 * eps);
    energy += op_d * 0.8;

    if let Some(tr) = &node.transform {
        if let Some(tr_xy) = &tr.translate {
            let a = tr_xy.eval(t - eps);
            let b = tr_xy.eval(t + eps);
            energy += ((b[0] - a[0]).hypot(b[1] - a[1]) / (2.0 * eps)) * 0.01;
        }
        if let Some(sc) = &tr.scale {
            let a = sc.eval(t - eps);
            let b = sc.eval(t + eps);
            energy += ((b[0] - a[0]).hypot(b[1] - a[1]) / (2.0 * eps)) * 2.5;
        }
        if let Some(rot) = &tr.rotation {
            energy += ((rot.eval(t + eps) - rot.eval(t - eps)).abs() / (2.0 * eps)) * 0.08;
        }
    }

    if let Some(mask) = &node.mask {
        energy += node_motion_energy(&mask.node, t, eps);
    }

    match &node.content {
        ResolvedContent::Group { children, .. } => {
            for c in children {
                energy += node_motion_energy(c, t, eps);
            }
        }
        ResolvedContent::Path { trim_start, trim_end, .. } => {
            if let Some(a) = trim_start {
                energy += ((a.eval(t + eps) - a.eval(t - eps)).abs() / (2.0 * eps)) * 1.5;
            }
            if let Some(a) = trim_end {
                energy += ((a.eval(t + eps) - a.eval(t - eps)).abs() / (2.0 * eps)) * 1.5;
            }
        }
        ResolvedContent::Text {
            weight,
            path_offset,
            number,
            scramble,
            glyphs,
            ..
        } => {
            if let Some(a) = weight {
                energy += ((a.eval(t + eps) - a.eval(t - eps)).abs() / (2.0 * eps)) * 0.004;
            }
            if let Some(a) = path_offset {
                energy += ((a.eval(t + eps) - a.eval(t - eps)).abs() / (2.0 * eps)) * 0.01;
            }
            if let Some(a) = number {
                energy += ((a.eval(t + eps) - a.eval(t - eps)).abs() / (2.0 * eps)).min(100.0) * 0.02;
            }
            if let Some(a) = scramble {
                energy += ((a.eval(t + eps) - a.eval(t - eps)).abs() / (2.0 * eps)) * 1.2;
            }
            if let Some(g) = glyphs {
                if let Some(off) = &g.offset {
                    let a = off.eval(t - eps);
                    let b = off.eval(t + eps);
                    energy += ((b[0] - a[0]).hypot(b[1] - a[1]) / (2.0 * eps)) * 0.012;
                }
            }
        }
        _ => {}
    }

    energy
}

fn collect_node_segments(
    node: &ResolvedNode,
    ease_counts: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    total: &mut usize,
) {
    collect_f64_segments(&node.opacity, ease_counts, dur_counts, total);
    if let Some(tr) = &node.transform {
        if let Some(a) = &tr.translate {
            collect_vec2_segments(a, ease_counts, dur_counts, total);
        }
        if let Some(a) = &tr.scale {
            collect_vec2_segments(a, ease_counts, dur_counts, total);
        }
        if let Some(a) = &tr.rotation {
            collect_f64_segments(a, ease_counts, dur_counts, total);
        }
        if let Some(a) = &tr.skew {
            collect_f64_segments(a, ease_counts, dur_counts, total);
        }
    }
    if let Some(mask) = &node.mask {
        collect_node_segments(&mask.node, ease_counts, dur_counts, total);
    }
    match &node.content {
        ResolvedContent::Group { children, .. } => {
            for c in children {
                collect_node_segments(c, ease_counts, dur_counts, total);
            }
        }
        ResolvedContent::Path { trim_start, trim_end, .. } => {
            if let Some(a) = trim_start {
                collect_f64_segments(a, ease_counts, dur_counts, total);
            }
            if let Some(a) = trim_end {
                collect_f64_segments(a, ease_counts, dur_counts, total);
            }
        }
        ResolvedContent::Text {
            weight,
            tracking,
            reveal,
            path_offset,
            number,
            scramble,
            glyphs,
            ..
        } => {
            for opt in [weight, tracking, reveal, path_offset, number, scramble] {
                if let Some(a) = opt {
                    collect_f64_segments(a, ease_counts, dur_counts, total);
                }
            }
            if let Some(g) = glyphs {
                if let Some(a) = &g.offset {
                    collect_vec2_segments(a, ease_counts, dur_counts, total);
                }
                if let Some(a) = &g.opacity {
                    collect_f64_segments(a, ease_counts, dur_counts, total);
                }
                if let Some(a) = &g.rotation {
                    collect_f64_segments(a, ease_counts, dur_counts, total);
                }
            }
        }
        _ => {}
    }
}

fn collect_f64_segments(
    anim: &ResolvedAnim<f64>,
    ease_counts: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    total: &mut usize,
) {
    if let ResolvedAnim::Keys(keys) = anim {
        for w in keys.windows(2) {
            let dur_ms = (((w[1].t - w[0].t).max(0.0) * 1000.0) / 50.0).round() as u64 * 50;
            *ease_counts.entry(w[0].ease.label()).or_insert(0) += 1;
            *dur_counts.entry(dur_ms).or_insert(0) += 1;
            *total += 1;
        }
    }
}

fn collect_vec2_segments(
    anim: &ResolvedAnim<[f64; 2]>,
    ease_counts: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    total: &mut usize,
) {
    if let ResolvedAnim::Keys(keys) = anim {
        for w in keys.windows(2) {
            let dur_ms = (((w[1].t - w[0].t).max(0.0) * 1000.0) / 50.0).round() as u64 * 50;
            *ease_counts.entry(w[0].ease.label()).or_insert(0) += 1;
            *dur_counts.entry(dur_ms).or_insert(0) += 1;
            *total += 1;
        }
    }
}

fn count_centered_leaves(
    node: &ResolvedNode,
    boxes: &BTreeMap<String, crate::layout::RectBox>,
    canvas_cx: f64,
    tol: f64,
    total: &mut usize,
    centered: &mut usize,
) {
    match &node.content {
        ResolvedContent::Group { children, .. } => {
            for c in children {
                count_centered_leaves(c, boxes, canvas_cx, tol, total, centered);
            }
        }
        _ => {
            if let Some(b) = boxes.get(&node.id) {
                if b.width > 1.0 && b.height > 1.0 {
                    *total += 1;
                    if (b.center()[0] - canvas_cx).abs() <= tol {
                        *centered += 1;
                    }
                }
            }
        }
    }
}
