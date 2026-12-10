use crate::check::{parse_hex_rgb, rel_luminance};
use crate::curve::{Ease, ResolvedAnim};
use crate::layout::{compute_layout, path_ink_box, LayoutMap, RectBox};
use crate::scene::{FillSpec, ResolvedContent, ResolvedNode, ResolvedScene};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyBucket {
    pub t: f64,
    pub energy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlashViolation {
    pub window_start: f64,
    pub window_end: f64,
    pub flash_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RhythmReport {
    pub duration: f64,
    pub fps: f64,
    pub sampled_frames: usize,
    pub animated_segments: usize,
    pub peak_energy: f64,
    pub mean_energy: f64,
    pub dynamic_range: f64,
    pub rest_ratio: f64,
    pub crest_factor: f64,
    pub energy_concentration_20pct: f64,
    pub longest_hold_s: f64,
    pub camera_mean_energy: f64,
    pub camera_peak_energy: f64,
    pub cut_count: usize,
    pub ease_family_entropy: f64,
    pub ease_families: BTreeMap<String, usize>,
    pub duration_spread_p90_p10: f64,
    pub dominant_ease: Option<String>,
    pub dominant_ease_share: f64,
    pub dominant_duration_ms: Option<u64>,
    pub dominant_duration_share: f64,
    pub centered_share: f64,
    pub slide_syndrome_risk: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc_declared: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc_match: Option<f64>,
    #[serde(default)]
    pub shader_driven: bool,
    pub wcag_flash_violations: Vec<FlashViolation>,
    pub energy_curve: Vec<EnergyBucket>,
    pub notes: Vec<String>,
}

pub fn analyze_rhythm(scene: &ResolvedScene) -> RhythmReport {
    let layout = compute_layout(scene);
    analyze_rhythm_with_layout(scene, &layout)
}

pub fn analyze_rhythm_with_layout(scene: &ResolvedScene, layout: &LayoutMap) -> RhythmReport {
    let duration = scene.canvas.duration.max(0.1);
    let fps = scene.canvas.fps.clamp(1.0, 120.0);
    let dt = 1.0 / fps;
    let total_frames = ((duration * fps).ceil() as usize).max(2);
    let canvas_area = ((scene.canvas.width as f64) * (scene.canvas.height as f64)).max(1.0);

    let mut content_series = vec![0.0_f64; total_frames];
    let mut camera_series = vec![0.0_f64; total_frames];
    let mut flash_events: Vec<f64> = Vec::new();
    let mut cut_frames: BTreeSet<isize> = BTreeSet::new();

    let mut leaves: Vec<(&ResolvedNode, f64, f64, f64)> = Vec::new();
    collect_weighted_nodes(
        &scene.nodes,
        &layout.boxes,
        canvas_area,
        None,
        0.0,
        duration,
        &mut leaves,
    );
    for shot in &scene.shots {
        collect_weighted_nodes(
            &shot.nodes,
            &layout.boxes,
            canvas_area,
            None,
            shot.start,
            shot.duration,
            &mut leaves,
        );
        let f_shot = (shot.start * fps).round() as isize;
        if f_shot > 0 && (f_shot as usize) < total_frames {
            content_series[f_shot as usize] += 1.2;
            cut_frames.insert(f_shot);
        }
    }
    collect_weighted_nodes(
        &scene.hud,
        &layout.boxes,
        canvas_area,
        None,
        0.0,
        duration,
        &mut leaves,
    );

    let has_video = leaves
        .iter()
        .any(|(n, _, _, _)| matches!(n.content, ResolvedContent::Video { .. }));
    let shader_driven = has_video
        || leaves.iter().any(|(n, _, _, _)| {
            matches!(
                &n.content,
                ResolvedContent::Gpu { op, .. } if matches!(op.as_str(), "shader" | "raymarch" | "feedback")
            )
        });

    for (node, w, offset, stage_dur) in &leaves {
        if *w <= 1e-6 {
            continue;
        }
        let g_in = offset + node.time_in.clamp(0.0, *stage_dur);
        let f_in = (g_in * fps).round() as isize;
        if f_in > 0 && (f_in as usize) < total_frames {
            let alpha = node.opacity.eval(node.time_in + dt * 0.5).clamp(0.0, 1.0);
            if alpha > 0.05 {
                content_series[f_in as usize] += w * alpha * 1.4;
                cut_frames.insert(f_in);
            }
        }
        let g_out = offset + node.time_out.clamp(0.0, *stage_dur);
        let f_out = (g_out * fps).round() as isize;
        if f_out > 0 && (f_out as usize) < total_frames {
            let alpha = node.opacity.eval((node.time_out - dt * 0.5).max(0.0)).clamp(0.0, 1.0);
            if alpha > 0.05 {
                content_series[f_out as usize] += w * alpha * 1.4;
                cut_frames.insert(f_out);
            }
        }
    }
    let mut cut_count = 0usize;
    let mut prev_cut: Option<isize> = None;
    for f in cut_frames {
        if prev_cut.map(|p| f - p > 1).unwrap_or(true) {
            cut_count += 1;
            prev_cut = Some(f);
        }
    }

    let bg_luma = scene
        .canvas
        .background
        .as_ref()
        .and_then(fill_rel_luma)
        .unwrap_or(0.0);
    let mut prev_screen_luma = bg_luma;
    let mut anchor_luma = bg_luma;
    let mut flash_dir: i8 = 0;

    for frame in 0..total_frames {
        let t = frame as f64 * dt;
        let t_prev = (t - dt).max(0.0);

        let active_cam = if !scene.shots.is_empty() {
            scene
                .shots
                .iter()
                .rev()
                .find(|s| t >= s.start && t <= s.start + s.duration)
                .and_then(|s| s.camera.as_ref().map(|c| (c, s.start)))
                .or_else(|| scene.camera.as_ref().map(|c| (c, 0.0)))
        } else {
            scene.camera.as_ref().map(|c| (c, 0.0))
        };
        if let Some((cam, cam_offset)) = active_cam {
            let ct = (t - cam_offset).max(0.0);
            let ct_prev = (t_prev - cam_offset).max(0.0);
            let mut ce = 0.0;
            if let Some(p) = &cam.pan {
                let a = p.eval(ct_prev);
                let b = p.eval(ct);
                ce += (b[0] - a[0]).hypot(b[1] - a[1]) / dt * 0.012;
            }
            if let Some(z) = &cam.zoom {
                let z0 = z.eval(ct_prev);
                let z1 = z.eval(ct);
                let dz = (z1 - z0).abs() / z0.abs().max(z1.abs()).max(0.5);
                ce += dz / dt * 4.0;
            }
            if let Some(r) = &cam.rotation {
                ce += (r.eval(ct) - r.eval(ct_prev)).abs() / dt * 0.2;
            }
            camera_series[frame] = ce;
        }

        let mut e_frame = 0.0;
        let mut screen_luma = bg_luma;
        for (node, w, offset, stage_dur) in &leaves {
            if *w <= 1e-6 {
                continue;
            }
            let lt = t - *offset;
            let lt_prev = t_prev - *offset;
            let in_stage_now = lt >= 0.0 && lt <= *stage_dur;
            let in_stage_prev = frame > 0 && lt_prev >= 0.0 && lt_prev <= *stage_dur;
            let active_now = in_stage_now && lt >= node.time_in && lt <= node.time_out;
            let active_prev = in_stage_prev && lt_prev >= node.time_in && lt_prev <= node.time_out;
            let alpha_now = if active_now {
                node.opacity.eval(lt).clamp(0.0, 1.0)
            } else {
                0.0
            };

            if *w >= 0.5 && alpha_now > 0.01 {
                if let Some(surf_luma) = node_surface_rel_luma(node) {
                    let cov = (*w * *w).clamp(0.0, 1.0);
                    let eff_a = alpha_now * cov;
                    screen_luma = screen_luma * (1.0 - eff_a) + surf_luma * eff_a;
                }
            }

            if !active_now && !active_prev {
                continue;
            }
            if frame == 0 || !in_stage_now || !in_stage_prev {
                continue;
            }

            let ne = node_frame_delta_energy(node, lt_prev, lt, dt, *w, alpha_now);
            e_frame += ne;
        }

        if frame > 0 {
            let step_dl = screen_luma - prev_screen_luma;
            if step_dl.abs() > 1e-4 {
                let cur_dir: i8 = if step_dl > 0.0 { 1 } else { -1 };
                if flash_dir == 0 {
                    if (screen_luma - anchor_luma).abs() >= 0.10
                        && screen_luma.min(anchor_luma) < 0.80
                    {
                        flash_dir = cur_dir;
                        anchor_luma = screen_luma;
                    }
                } else if cur_dir == flash_dir {
                    anchor_luma = if cur_dir > 0 {
                        anchor_luma.max(screen_luma)
                    } else {
                        anchor_luma.min(screen_luma)
                    };
                } else if (screen_luma - anchor_luma).abs() >= 0.10
                    && screen_luma.min(anchor_luma) < 0.80
                {
                    flash_events.push(t);
                    flash_dir = 0;
                    anchor_luma = screen_luma;
                }
            }
        } else {
            anchor_luma = screen_luma;
        }
        prev_screen_luma = screen_luma;

        content_series[frame] += e_frame;
    }

    let wcag_flash_violations = detect_wcag_flashes(&flash_events);

    let peak_raw = content_series.iter().copied().fold(0.0_f64, f64::max);
    let mut nz_raw: Vec<f64> = content_series.iter().copied().filter(|&e| e > 1e-4).collect();
    nz_raw.sort_by(|a, b| a.total_cmp(b));
    let robust_peak = if nz_raw.len() >= 12 {
        let p90 = percentile(&nz_raw, 0.90);
        peak_raw.min((p90 * 2.5).max(1e-6))
    } else {
        peak_raw
    };
    let norm = if robust_peak > 1e-6 { robust_peak } else { 1.0 };
    let norm_series: Vec<f64> = content_series.iter().map(|e| (e / norm).min(1.0)).collect();

    let buckets = 24usize;
    let mut energy_curve = Vec::with_capacity(buckets);
    for b in 0..buckets {
        let start = b * total_frames / buckets;
        let end = ((b + 1) * total_frames / buckets).max(start + 1).min(total_frames);
        let peak_b = norm_series[start..end]
            .iter()
            .copied()
            .fold(0.0_f64, f64::max);
        let t_mid = (b as f64 + 0.5) * (duration / buckets as f64);
        energy_curve.push(EnergyBucket {
            t: round2(t_mid),
            energy: round3(peak_b),
        });
    }

    let mean_energy = norm_series.iter().sum::<f64>() / norm_series.len() as f64;
    let min_energy = norm_series.iter().copied().fold(f64::INFINITY, f64::min);
    let peak_energy = norm_series.iter().copied().fold(0.0_f64, f64::max);
    let dynamic_range = (peak_energy - min_energy.min(peak_energy)).max(0.0);

    let rest_thresh = 0.08;
    let raw_active_floor = 0.25;
    let is_rest = |idx: usize| -> bool {
        norm_series[idx] < rest_thresh && (content_series[idx] + camera_series[idx]) < raw_active_floor
    };
    let rest_frames = (0..total_frames).filter(|&i| is_rest(i)).count();
    let rest_ratio = rest_frames as f64 / total_frames as f64;

    let mut cur_hold = 0usize;
    let mut max_hold = 0usize;
    for i in 0..total_frames {
        if is_rest(i) {
            cur_hold += 1;
            max_hold = max_hold.max(cur_hold);
        } else {
            cur_hold = 0;
        }
    }
    let longest_hold_s = max_hold as f64 * dt;

    let mut active_sorted: Vec<f64> = norm_series
        .iter()
        .copied()
        .filter(|&e| e > 0.01)
        .collect();
    active_sorted.sort_by(|a, b| a.total_cmp(b));
    let crest_factor = if active_sorted.is_empty() {
        0.0
    } else {
        let p95 = percentile(&active_sorted, 0.95);
        let med = percentile(&active_sorted, 0.50).max(1e-4);
        p95 / med
    };

    let sum_energy: f64 = norm_series.iter().sum();
    let energy_concentration_20pct = if sum_energy > 1e-6 {
        let mut desc = norm_series.clone();
        desc.sort_by(|a, b| b.total_cmp(a));
        let top_k = ((total_frames as f64 * 0.20).ceil() as usize).max(1);
        desc.iter().take(top_k).sum::<f64>() / sum_energy
    } else {
        0.0
    };

    let camera_peak_energy = camera_series.iter().copied().fold(0.0_f64, f64::max);
    let camera_mean_energy = camera_series.iter().sum::<f64>() / total_frames as f64;

    let mut ease_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut ease_families: BTreeMap<String, usize> = BTreeMap::new();
    let mut dur_counts: BTreeMap<u64, usize> = BTreeMap::new();
    let mut raw_durs_ms: Vec<f64> = Vec::new();
    let mut total_segments = 0usize;

    let collect_cam = |cam: &crate::scene::ResolvedCamera,
                       ease_counts: &mut BTreeMap<String, usize>,
                       ease_families: &mut BTreeMap<String, usize>,
                       dur_counts: &mut BTreeMap<u64, usize>,
                       raw_durs_ms: &mut Vec<f64>,
                       total_segments: &mut usize| {
        if !cam.synthetic_motion {
            if let Some(p) = &cam.pan {
                collect_vec2_segments(
                    p,
                    ease_counts,
                    ease_families,
                    dur_counts,
                    raw_durs_ms,
                    total_segments,
                );
            }
            if let Some(z) = &cam.zoom {
                collect_f64_segments(
                    z,
                    ease_counts,
                    ease_families,
                    dur_counts,
                    raw_durs_ms,
                    total_segments,
                );
            }
        }
        if let Some(r) = &cam.rotation {
            collect_f64_segments(
                r,
                ease_counts,
                ease_families,
                dur_counts,
                raw_durs_ms,
                total_segments,
            );
        }
    };

    if let Some(cam) = &scene.camera {
        collect_cam(
            cam,
            &mut ease_counts,
            &mut ease_families,
            &mut dur_counts,
            &mut raw_durs_ms,
            &mut total_segments,
        );
    }

    for n in &scene.nodes {
        collect_node_segments(
            n,
            &mut ease_counts,
            &mut ease_families,
            &mut dur_counts,
            &mut raw_durs_ms,
            &mut total_segments,
        );
    }

    for shot in &scene.shots {
        if let Some(cam) = &shot.camera {
            collect_cam(
                cam,
                &mut ease_counts,
                &mut ease_families,
                &mut dur_counts,
                &mut raw_durs_ms,
                &mut total_segments,
            );
        }
        for n in &shot.nodes {
            collect_node_segments(
                n,
                &mut ease_counts,
                &mut ease_families,
                &mut dur_counts,
                &mut raw_durs_ms,
                &mut total_segments,
            );
        }
    }

    for n in &scene.hud {
        collect_node_segments(
            n,
            &mut ease_counts,
            &mut ease_families,
            &mut dur_counts,
            &mut raw_durs_ms,
            &mut total_segments,
        );
    }

    let (dominant_ease, dominant_ease_share) = if total_segments > 0 {
        let (k, c) = ease_counts.into_iter().max_by_key(|(_, c)| *c).unwrap();
        (Some(k), c as f64 / total_segments as f64)
    } else {
        (None, 0.0)
    };

    let (dominant_duration_ms, dominant_duration_share) = if total_segments > 0 {
        let (k, c) = dur_counts.into_iter().max_by_key(|(_, c)| *c).unwrap();
        (Some(k), c as f64 / total_segments as f64)
    } else {
        (None, 0.0)
    };

    let ease_family_entropy = if total_segments > 0 {
        let total_f = total_segments as f64;
        ease_families
            .values()
            .filter(|&&c| c > 0)
            .map(|&c| {
                let p = c as f64 / total_f;
                -p * p.log2()
            })
            .sum()
    } else {
        0.0
    };

    raw_durs_ms.sort_by(|a, b| a.total_cmp(b));
    let duration_spread_p90_p10 = if raw_durs_ms.len() >= 2 {
        let p90 = percentile(&raw_durs_ms, 0.90);
        let p10 = percentile(&raw_durs_ms, 0.10).max(1.0);
        p90 / p10
    } else {
        1.0
    };

    let canvas_cx = scene.canvas.width as f64 * 0.5;
    let center_tol = scene.canvas.width as f64 * 0.08;
    let mut weight_sum = 0.0;
    let mut centered_weight = 0.0;
    for (n, w, _, _) in &leaves {
        if let Some(b) = layout.boxes.get(&n.id) {
            if b.width > 1.0 && b.height > 1.0 && *w > 0.0 {
                weight_sum += *w;
                if (b.center()[0] - canvas_cx).abs() <= center_tol {
                    centered_weight += *w;
                }
            }
        }
    }
    let centered_share = if weight_sum > 1e-6 {
        centered_weight / weight_sum
    } else {
        0.0
    };

    let arc_declared = scene
        .meta
        .as_ref()
        .and_then(|m| m.treatment.as_ref())
        .and_then(|t| t.arc.clone());
    let arc_match = arc_declared
        .as_deref()
        .map(|arc| score_arc_match(arc, &energy_curve));

    let mut notes = Vec::new();
    if shader_driven {
        if has_video {
            notes.push("Scene uses video/GPU media; static keyframe energy does not measure in-clip motion (use `kino inspect --visual`).".to_string());
        } else {
            notes.push("Scene uses GPU shaders; static keyframe energy does not measure in-shader motion (use `kino inspect --visual`).".to_string());
        }
    }
    if !wcag_flash_violations.is_empty() {
        notes.push(format!(
            "WCAG 2.3.1 flash violation: {} 1-second window(s) exceed 3 high-contrast flashes.",
            wcag_flash_violations.len()
        ));
    }
    if total_segments == 0 && cut_count == 0 {
        notes.push("Scene has no animated keyframes or cuts (static frame).".to_string());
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
            notes.push("Low breathing room (<15% rest frames); add holds so viewers can register key beats.".to_string());
        }
        if crest_factor > 0.0 && crest_factor < 1.6 && total_segments >= 3 {
            notes.push("Low crest factor (<1.6): energy is overly uniform; sharpen accents against quiet holds.".to_string());
        }
        if let (Some(arc), Some(score)) = (&arc_declared, arc_match) {
            if score < 0.45 && !shader_driven {
                notes.push(format!(
                    "Energy profile weakly matches declared treatment arc `{arc}` (score {:.2}).",
                    score
                ));
            }
        }
    }

    let slide_syndrome_risk = if centered_share >= 0.75 && dominant_ease_share >= 0.7 {
        notes.push("High slide-syndrome signal: most perceptual mass sits on the center axis with uniform motion.".to_string());
        "high"
    } else if centered_share >= 0.65 {
        notes.push("Moderate center-axis bias; consider asymmetric staging or edge-bleeding framing.".to_string());
        "medium"
    } else {
        "low"
    };

    RhythmReport {
        duration,
        fps,
        sampled_frames: total_frames,
        animated_segments: total_segments,
        peak_energy: round3(peak_energy),
        mean_energy: round3(mean_energy),
        dynamic_range: round3(dynamic_range),
        rest_ratio: round3(rest_ratio),
        crest_factor: round3(crest_factor),
        energy_concentration_20pct: round3(energy_concentration_20pct),
        longest_hold_s: round3(longest_hold_s),
        camera_mean_energy: round3(camera_mean_energy),
        camera_peak_energy: round3(camera_peak_energy),
        cut_count,
        ease_family_entropy: round3(ease_family_entropy),
        ease_families,
        duration_spread_p90_p10: round3(duration_spread_p90_p10),
        dominant_ease,
        dominant_ease_share: round3(dominant_ease_share),
        dominant_duration_ms,
        dominant_duration_share: round3(dominant_duration_share),
        centered_share: round3(centered_share),
        slide_syndrome_risk: slide_syndrome_risk.to_string(),
        arc_declared,
        arc_match: arc_match.map(round3),
        shader_driven,
        wcag_flash_violations,
        energy_curve,
        notes,
    }
}

pub fn sample_energy_bins(scene: &ResolvedScene, bins: usize) -> Vec<f64> {
    let report = analyze_rhythm(scene);
    sample_energy_bins_from_report(&report, bins)
}

pub fn sample_energy_bins_from_report(report: &RhythmReport, bins: usize) -> Vec<f64> {
    if bins == report.energy_curve.len() {
        return report.energy_curve.iter().map(|b| b.energy).collect();
    }
    let src: Vec<f64> = report.energy_curve.iter().map(|b| b.energy).collect();
    if src.is_empty() || bins == 0 {
        return vec![0.0; bins];
    }
    (0..bins)
        .map(|i| {
            let pos = i as f64 * (src.len().saturating_sub(1) as f64) / (bins.saturating_sub(1).max(1) as f64);
            let lo = pos.floor() as usize;
            let hi = (lo + 1).min(src.len() - 1);
            let frac = pos - lo as f64;
            round3(src[lo] * (1.0 - frac) + src[hi] * frac)
        })
        .collect()
}

fn intersect_rects(a: RectBox, b: RectBox) -> RectBox {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    RectBox {
        x: x0,
        y: y0,
        width: (x1 - x0).max(0.0),
        height: (y1 - y0).max(0.0),
    }
}

fn union_rects(a: RectBox, b: RectBox) -> RectBox {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = a.right().max(b.right());
    let y1 = a.bottom().max(b.bottom());
    RectBox {
        x: x0,
        y: y0,
        width: (x1 - x0).max(0.0),
        height: (y1 - y0).max(0.0),
    }
}

fn effective_node_box(node: &ResolvedNode, boxes: &BTreeMap<String, RectBox>) -> Option<RectBox> {
    let raw = boxes.get(&node.id).copied();
    match &node.content {
        ResolvedContent::Path { d, stroke, .. } => {
            let base = raw.unwrap_or(RectBox {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            });
            if base.width <= 0.5 || base.height <= 0.5 {
                let sw = stroke.as_ref().map(|s| s.width).unwrap_or(0.0);
                path_ink_box(base, d, sw).or(raw)
            } else {
                raw
            }
        }
        ResolvedContent::Group { children, .. } => {
            if let Some(b) = raw.filter(|b| b.width > 0.5 && b.height > 0.5) {
                return Some(b);
            }
            let mut acc: Option<RectBox> = None;
            for c in children {
                if let Some(cb) = effective_node_box(c, boxes) {
                    if cb.width > 0.5 && cb.height > 0.5 {
                        acc = Some(match acc {
                            Some(prev) => union_rects(prev, cb),
                            None => cb,
                        });
                    }
                }
            }
            acc.or(raw)
        }
        _ => raw,
    }
}

fn collect_weighted_nodes<'a>(
    nodes: &'a [ResolvedNode],
    boxes: &BTreeMap<String, RectBox>,
    canvas_area: f64,
    clip_bounds: Option<RectBox>,
    offset: f64,
    stage_dur: f64,
    out: &mut Vec<(&'a ResolvedNode, f64, f64, f64)>,
) {
    for n in nodes {
        if n.hidden {
            continue;
        }
        let raw_box = effective_node_box(n, boxes);
        let eff_box = match (raw_box, clip_bounds) {
            (Some(b), Some(c)) => Some(intersect_rects(b, c)),
            (Some(b), None) => Some(b),
            _ => None,
        };
        let area = eff_box
            .map(|b| (b.width * b.height).max(0.0))
            .unwrap_or(0.0);
        let mut w = (area / canvas_area).clamp(0.0, 1.0).sqrt();
        if matches!(n.content, ResolvedContent::Path { fill: None, .. }) {
            if let Some(b) = eff_box {
                let extent = b.width.hypot(b.height) / canvas_area.sqrt().max(1.0);
                w = w.max((extent * 0.45).clamp(0.0, 0.75));
            }
        }
        match &n.content {
            ResolvedContent::Group { children, fill, glass, clip, .. } => {
                if fill.is_some() || glass.is_some() || n.transform.is_some() || matches!(n.opacity, ResolvedAnim::Keys(_)) {
                    out.push((n, w, offset, stage_dur));
                }
                let child_clip = if *clip { eff_box } else { clip_bounds };
                collect_weighted_nodes(children, boxes, canvas_area, child_clip, offset, stage_dur, out);
            }
            _ => {
                out.push((n, w, offset, stage_dur));
            }
        }
    }
}

fn node_frame_delta_energy(
    node: &ResolvedNode,
    t0: f64,
    t1: f64,
    dt: f64,
    w: f64,
    alpha: f64,
) -> f64 {
    let mut e = 0.0;
    let op_d = (node.opacity.eval(t1) - node.opacity.eval(t0)).abs();
    e += w * (op_d / dt) * 0.9;
    if is_step_jump_f64(&node.opacity, t0, t1) && op_d > 0.05 {
        e += w * op_d * 1.2;
    }

    let vis_w = w * alpha.max(0.15);
    if let Some(tr) = &node.transform {
        if let Some(a) = &tr.translate {
            let p0 = a.eval(t0);
            let p1 = a.eval(t1);
            let d = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
            e += vis_w * (d / dt) * 0.012;
            if is_step_jump_vec2(a, t0, t1) && d > 1.0 {
                e += vis_w * (d * 0.008);
            }
        }
        if !node.synthetic_scale {
            if let Some(a) = &tr.scale {
                let s0 = a.eval(t0);
                let s1 = a.eval(t1);
                let dx = (s1[0] - s0[0]).abs() / s0[0].abs().max(s1[0].abs()).max(0.5);
                let dy = (s1[1] - s0[1]).abs() / s0[1].abs().max(s1[1].abs()).max(0.5);
                let d = dx.hypot(dy).min(2.0);
                e += vis_w * (d / dt) * 2.4;
                if is_step_jump_vec2(a, t0, t1) && d > 0.02 {
                    e += vis_w * d * 1.5;
                }
            }
        }
        if let Some(a) = &tr.rotation {
            let d = (a.eval(t1) - a.eval(t0)).abs();
            e += vis_w * (d / dt) * 0.08;
        }
        if let Some(a) = &tr.rotate_x {
            let d = (a.eval(t1) - a.eval(t0)).abs();
            e += vis_w * (d / dt) * 0.08;
        }
        if let Some(a) = &tr.rotate_y {
            let d = (a.eval(t1) - a.eval(t0)).abs();
            e += vis_w * (d / dt) * 0.08;
        }
        if let Some(a) = &tr.z {
            let d = (a.eval(t1) - a.eval(t0)).abs();
            e += vis_w * (d / dt) * 0.008;
        }
    }

    if let Some(mask) = &node.mask {
        e += node_frame_delta_energy(&mask.node, t0, t1, dt, w, alpha);
    }

    match &node.content {
        ResolvedContent::Path {
            morph,
            dash_offset,
            trim_start,
            trim_end,
            ..
        } => {
            if let Some(a) = morph {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 1.8;
            }
            if let Some(a) = dash_offset {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 0.015;
            }
            if let Some(a) = trim_start {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 1.6;
            }
            if let Some(a) = trim_end {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 1.6;
            }
        }
        ResolvedContent::Text {
            weight,
            axes,
            em_draw,
            path_offset,
            number,
            scramble,
            reveal,
            glyphs,
            ..
        } => {
            if let Some(a) = weight {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 0.004;
            }
            for a in axes.values() {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 0.006;
            }
            if let Some(a) = em_draw {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 1.4;
            }
            if let Some(a) = path_offset {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 0.01;
            }
            if let Some(a) = number {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt).min(100.0) * 0.02;
            }
            if let Some(a) = scramble {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 1.2;
            }
            if let Some(a) = reveal {
                e += vis_w * ((a.eval(t1) - a.eval(t0)).abs() / dt) * 1.4;
            }
            if let Some(g) = glyphs {
                if let Some(off) = &g.offset {
                    let p0 = off.eval(t0);
                    let p1 = off.eval(t1);
                    e += vis_w * ((p1[0] - p0[0]).hypot(p1[1] - p0[1]) / dt) * 0.012;
                }
                if let Some(sc) = &g.scale {
                    let s0 = sc.eval(t0);
                    let s1 = sc.eval(t1);
                    e += vis_w * ((s1[0] - s0[0]).hypot(s1[1] - s0[1]) / dt) * 2.0;
                }
            }
        }
        _ => {}
    }

    e
}

fn is_step_jump_f64(anim: &ResolvedAnim<f64>, t0: f64, t1: f64) -> bool {
    if let ResolvedAnim::Keys(keys) = anim {
        for w in keys.windows(2) {
            if t1 >= w[0].t && t0 <= w[1].t && w[0].ease.is_stepped() {
                return true;
            }
        }
    }
    false
}

fn is_step_jump_vec2(anim: &ResolvedAnim<[f64; 2]>, t0: f64, t1: f64) -> bool {
    if let ResolvedAnim::Keys(keys) = anim {
        for w in keys.windows(2) {
            if t1 >= w[0].t && t0 <= w[1].t && w[0].ease.is_stepped() {
                return true;
            }
        }
    }
    false
}

fn fill_rel_luma(fill: &FillSpec) -> Option<f64> {
    let hex = match fill {
        FillSpec::Color(c) => c.as_str(),
        FillSpec::Gradient(g) => g.stops.first()?.color.as_str(),
    };
    parse_hex_rgb(hex).map(rel_luminance)
}

fn node_surface_rel_luma(node: &ResolvedNode) -> Option<f64> {
    let color = match &node.content {
        ResolvedContent::Rect { fill, .. }
        | ResolvedContent::Ellipse { fill, .. }
        | ResolvedContent::Group { fill, .. }
        | ResolvedContent::Path { fill, .. } => match fill {
            Some(FillSpec::Color(c)) => Some(c.as_str()),
            Some(FillSpec::Gradient(g)) => g.stops.first().map(|s| s.color.as_str()),
            None => None,
        },
        ResolvedContent::Text { color, .. } => Some(color.as_str()),
        _ => None,
    };
    color.and_then(parse_hex_rgb).map(rel_luminance)
}

fn detect_wcag_flashes(events: &[f64]) -> Vec<FlashViolation> {
    if events.len() <= 3 {
        return Vec::new();
    }
    let mut sorted = events.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mut violations = Vec::new();
    let mut i = 0usize;
    while i < sorted.len() {
        let start = sorted[i];
        let mut j = i;
        while j < sorted.len() && sorted[j] <= start + 1.0 + 1e-6 {
            j += 1;
        }
        let count = j - i;
        if count > 3 {
            violations.push(FlashViolation {
                window_start: round2(start),
                window_end: round2(start + 1.0),
                flash_count: count,
            });
            i = j;
        } else {
            i += 1;
        }
    }
    violations
}

fn parse_numeric_arc(arc: &str) -> Option<Vec<f64>> {
    let vals: Vec<f64> = arc
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    if vals.len() < 2 {
        return None;
    }
    let scale = vals
        .iter()
        .copied()
        .fold(0.0_f64, f64::max)
        .max(10.0);
    Some(vals.into_iter().map(|v| (v / scale).clamp(0.0, 1.0)).collect())
}

pub fn score_arc_match(arc: &str, curve: &[EnergyBucket]) -> f64 {
    if curve.is_empty() {
        return 0.0;
    }
    let n = curve.len();
    let target: Vec<f64> = if let Some(nums) = parse_numeric_arc(arc) {
        let m = nums.len();
        (0..n)
            .map(|i| {
                let u = i as f64 / (n.saturating_sub(1).max(1) as f64);
                let pos = u * (m - 1) as f64;
                let lo = pos.floor() as usize;
                let hi = (lo + 1).min(m - 1);
                let frac = pos - lo as f64;
                nums[lo] + (nums[hi] - nums[lo]) * frac
            })
            .collect()
    } else {
        (0..n)
            .map(|i| {
                let u = i as f64 / (n.saturating_sub(1).max(1) as f64);
                match arc.to_ascii_lowercase().as_str() {
                    "crescendo" | "build" => u,
                    "decrescendo" | "settle" => 1.0 - u,
                    "peak_hold" | "front_loaded" => {
                        if u < 0.35 {
                            1.0
                        } else {
                            0.15
                        }
                    }
                    "bookend" => {
                        if u < 0.25 || u > 0.75 {
                            0.9
                        } else {
                            0.2
                        }
                    }
                    "pulse" | "staccato" => {
                        if i % 3 == 0 {
                            0.9
                        } else {
                            0.15
                        }
                    }
                    "calm" | "still" => 0.2,
                    _ => (std::f64::consts::PI * u).sin(),
                }
            })
            .collect()
    };

    let diff_sum: f64 = curve
        .iter()
        .zip(target.iter())
        .map(|(b, t)| (b.energy - t).abs())
        .sum();
    (1.0 - diff_sum / n as f64).clamp(0.0, 1.0)
}

fn collect_node_segments(
    node: &ResolvedNode,
    ease_counts: &mut BTreeMap<String, usize>,
    ease_families: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    raw_durs: &mut Vec<f64>,
    total: &mut usize,
) {
    if node.hidden {
        return;
    }
    collect_f64_segments(
        &node.opacity,
        ease_counts,
        ease_families,
        dur_counts,
        raw_durs,
        total,
    );
    if let Some(tr) = &node.transform {
        if let Some(a) = &tr.translate {
            collect_vec2_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
        }
        if !node.synthetic_scale {
            if let Some(a) = &tr.scale {
                collect_vec2_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
            }
        }
        if let Some(a) = &tr.rotation {
            collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
        }
        if let Some(a) = &tr.skew {
            collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
        }
        if let Some(a) = &tr.rotate_x {
            collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
        }
        if let Some(a) = &tr.rotate_y {
            collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
        }
        if let Some(a) = &tr.z {
            collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
        }
    }
    if let Some(mask) = &node.mask {
        collect_node_segments(
            &mask.node,
            ease_counts,
            ease_families,
            dur_counts,
            raw_durs,
            total,
        );
    }
    match &node.content {
        ResolvedContent::Group { children, .. } => {
            for c in children {
                collect_node_segments(c, ease_counts, ease_families, dur_counts, raw_durs, total);
            }
        }
        ResolvedContent::Path {
            morph,
            dash_offset,
            trim_start,
            trim_end,
            ..
        } => {
            for opt in [morph, dash_offset, trim_start, trim_end] {
                if let Some(a) = opt {
                    collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
                }
            }
        }
        ResolvedContent::Text {
            weight,
            tracking,
            dash_offset,
            axes,
            em_draw,
            reveal,
            path_offset,
            number,
            scramble,
            glyphs,
            ..
        } => {
            for opt in [
                weight,
                tracking,
                dash_offset,
                em_draw,
                reveal,
                path_offset,
                number,
                scramble,
            ] {
                if let Some(a) = opt {
                    collect_f64_segments(
                        a,
                        ease_counts,
                        ease_families,
                        dur_counts,
                        raw_durs,
                        total,
                    );
                }
            }
            for a in axes.values() {
                collect_f64_segments(a, ease_counts, ease_families, dur_counts, raw_durs, total);
            }
            if let Some(g) = glyphs {
                if let Some(a) = &g.offset {
                    collect_vec2_segments(
                        a,
                        ease_counts,
                        ease_families,
                        dur_counts,
                        raw_durs,
                        total,
                    );
                }
                if let Some(a) = &g.scale {
                    collect_vec2_segments(
                        a,
                        ease_counts,
                        ease_families,
                        dur_counts,
                        raw_durs,
                        total,
                    );
                }
                if let Some(a) = &g.opacity {
                    collect_f64_segments(
                        a,
                        ease_counts,
                        ease_families,
                        dur_counts,
                        raw_durs,
                        total,
                    );
                }
                if let Some(a) = &g.rotation {
                    collect_f64_segments(
                        a,
                        ease_counts,
                        ease_families,
                        dur_counts,
                        raw_durs,
                        total,
                    );
                }
            }
        }
        _ => {}
    }
}

fn record_segment(
    ease: &Ease,
    dt: f64,
    ease_counts: &mut BTreeMap<String, usize>,
    ease_families: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    raw_durs: &mut Vec<f64>,
    total: &mut usize,
) {
    let raw_ms = (dt.max(0.0) * 1000.0).max(1.0);
    let dur_ms = (raw_ms / 50.0).round() as u64 * 50;
    *ease_counts.entry(ease.label()).or_insert(0) += 1;
    *ease_families.entry(ease.family().to_string()).or_insert(0) += 1;
    *dur_counts.entry(dur_ms).or_insert(0) += 1;
    raw_durs.push(raw_ms);
    *total += 1;
}

fn collect_f64_segments(
    anim: &ResolvedAnim<f64>,
    ease_counts: &mut BTreeMap<String, usize>,
    ease_families: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    raw_durs: &mut Vec<f64>,
    total: &mut usize,
) {
    if let ResolvedAnim::Keys(keys) = anim {
        for w in keys.windows(2) {
            record_segment(
                &w[0].ease,
                w[1].t - w[0].t,
                ease_counts,
                ease_families,
                dur_counts,
                raw_durs,
                total,
            );
        }
    }
}

fn collect_vec2_segments(
    anim: &ResolvedAnim<[f64; 2]>,
    ease_counts: &mut BTreeMap<String, usize>,
    ease_families: &mut BTreeMap<String, usize>,
    dur_counts: &mut BTreeMap<u64, usize>,
    raw_durs: &mut Vec<f64>,
    total: &mut usize,
) {
    if let ResolvedAnim::Keys(keys) = anim {
        for w in keys.windows(2) {
            record_segment(
                &w[0].ease,
                w[1].t - w[0].t,
                ease_counts,
                ease_families,
                dur_counts,
                raw_durs,
                total,
            );
        }
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
