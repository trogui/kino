use crate::curve::{Ease, ResolvedAnim};
use crate::expand::resolve_scene;
use crate::fingerprint::{fingerprint_distance, fingerprint_scene_with, load_history};
use crate::layout::{apply_transform_to_box, compute_layout, strip_text_markup, LayoutMap, RectBox};
use crate::rhythm::analyze_rhythm_with_layout;
use crate::scene::{
    FillSpec, ImageFit, ResolvedCamera, ResolvedContent, ResolvedEffect, ResolvedNode,
    ResolvedScene, Scene, StrokeSpec,
};
use crate::slop::analyze_slop_with;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    pub json_pointer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckReport {
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub requires_gpu: bool,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn check_scene(scene: &Scene) -> CheckReport {
    check_scene_with_options(scene, false, None)
}

pub fn check_scene_with_options(
    scene: &Scene,
    include_taste: bool,
    history_path: Option<&Path>,
) -> CheckReport {
    check_scene_for_path(scene, include_taste, history_path, None)
}

pub fn check_scene_for_path(
    scene: &Scene,
    include_taste: bool,
    history_path: Option<&Path>,
    scene_path: Option<&Path>,
) -> CheckReport {
    let mut diagnostics = Vec::new();

    if scene.canvas.width == 0 || scene.canvas.height == 0 {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: "invalid_canvas_size".to_string(),
            message: format!(
                "canvas size {}x{} must be positive",
                scene.canvas.width, scene.canvas.height
            ),
            json_pointer: "/canvas".to_string(),
            node_id: None,
            time: None,
            fix_hint: Some("Set canvas.width and canvas.height to positive integers, e.g. 1920x1080.".to_string()),
        });
    }
    if scene.canvas.fps <= 0.0 {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: "invalid_fps".to_string(),
            message: format!("canvas.fps ({}) must be > 0", scene.canvas.fps),
            json_pointer: "/canvas/fps".to_string(),
            node_id: None,
            time: None,
            fix_hint: Some("Set canvas.fps to 30 or 60.".to_string()),
        });
    }
    if scene.canvas.duration <= 0.0 {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: "invalid_duration".to_string(),
            message: format!("canvas.duration ({}) must be > 0", scene.canvas.duration),
            json_pointer: "/canvas/duration".to_string(),
            node_id: None,
            time: None,
            fix_hint: Some("Set canvas.duration to a positive number of seconds.".to_string()),
        });
    }

    for u in &scene.unknown_fields {
        let loc_line = u.line.map(|l| format!(" (line {l})")).unwrap_or_default();
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            code: "unknown_field".to_string(),
            message: format!(
                "unknown field `{}` on {}{loc_line} will be ignored",
                u.field, u.context
            ),
            json_pointer: u.pointer.clone(),
            node_id: None,
            time: None,
            fix_hint: u
                .suggestion
                .clone()
                .or_else(|| Some("Remove this key or check the spelling in `kino schema`.".to_string())),
        });
    }

    if let Some(bg) = &scene.canvas.background {
        for c in fill_strings(bg) {
            if has_placeholder(c) {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "unresolved_placeholder".to_string(),
                    message: format!("`canvas.background` still contains a placeholder: `{c}`"),
                    json_pointer: "/canvas/background".to_string(),
                    node_id: None,
                    time: None,
                    fix_hint: Some("Define the key in top-level `vars` or fix the placeholder name.".to_string()),
                });
                break;
            }
        }
    }

    let resolved = match resolve_scene(scene) {
        Ok(r) => r,
        Err(err) => {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "resolve_failed".to_string(),
                message: err.to_string(),
                json_pointer: "/".to_string(),
                node_id: None,
                time: None,
                fix_hint: Some("Check marker names, cyclic references, and def names.".to_string()),
            });
            return build_report(diagnostics, false);
        }
    };

    let base_dir = scene_path.and_then(|p| p.parent());

    for (idx, track) in resolved.audio.iter().enumerate() {
        lint_audio(track, idx, base_dir, &mut diagnostics);
    }

    if let Some(cues) = &resolved.cues {
        if let Some(src) = &cues.src {
            if has_placeholder(src) {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    code: "unresolved_placeholder".to_string(),
                    message: format!("`cues.src` still contains a placeholder: `{src}`"),
                    json_pointer: "/cues/src".to_string(),
                    node_id: None,
                    time: None,
                    fix_hint: Some("Define the key in top-level `vars`.".to_string()),
                });
            } else if let Some(dir) = base_dir {
                let p = resolve_asset_path(dir, src);
                if !p.is_file() {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: "missing_asset".to_string(),
                        message: format!("cues file not found: `{}`", p.display()),
                        json_pointer: "/cues/src".to_string(),
                        node_id: None,
                        time: None,
                        fix_hint: Some("Provide a Whisper/word JSON, SRT, or VTT file or fix `cues.src`.".to_string()),
                    });
                }
            }
        }
    }

    if let Some(cam) = &resolved.camera {
        lint_camera(cam, "/camera", "camera", base_dir, &mut diagnostics);
    }

    let layout = compute_layout(&resolved);
    let bg_rgb = resolved.canvas.background.as_ref().and_then(fill_primary_rgb);
    let mut seen_ids = HashSet::new();

    lint_siblings(
        &resolved.nodes,
        &resolved,
        resolved.canvas.duration,
        resolved.camera.as_ref(),
        &layout,
        bg_rgb,
        false,
        base_dir,
        1.0,
        &mut seen_ids,
        &mut diagnostics,
    );

    for (idx, shot) in resolved.shots.iter().enumerate() {
        let shot_ptr = format!("/shots/{idx}");
        if shot.duration <= 0.0 {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "invalid_duration".to_string(),
                message: format!("shot `{}` duration ({:.3}s) must be > 0", shot.id, shot.duration),
                json_pointer: format!("{shot_ptr}/duration"),
                node_id: Some(shot.id.clone()),
                time: Some(shot.start),
                fix_hint: Some("Set shot `duration` to a positive number of seconds.".to_string()),
            });
        }
        if let Some(bg) = &shot.background {
            for c in fill_strings(bg) {
                if has_placeholder(c) {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: "unresolved_placeholder".to_string(),
                        message: format!("shot `{}` `background` still contains a placeholder: `{c}`", shot.id),
                        json_pointer: format!("{shot_ptr}/background"),
                        node_id: Some(shot.id.clone()),
                        time: Some(shot.start),
                        fix_hint: Some("Define the key in top-level `vars`.".to_string()),
                    });
                    break;
                }
            }
        }
        if let Some(cam) = &shot.camera {
            lint_camera(
                cam,
                &format!("{shot_ptr}/camera"),
                &format!("{}.camera", shot.id),
                base_dir,
                &mut diagnostics,
            );
        }
        let shot_bg = shot
            .background
            .as_ref()
            .or(resolved.canvas.background.as_ref())
            .and_then(fill_primary_rgb);
        lint_siblings(
            &shot.nodes,
            &resolved,
            shot.duration,
            shot.camera.as_ref(),
            &layout,
            shot_bg,
            false,
            base_dir,
            1.0,
            &mut seen_ids,
            &mut diagnostics,
        );
    }

    if !resolved.hud.is_empty() {
        lint_siblings(
            &resolved.hud,
            &resolved,
            resolved.canvas.duration,
            None,
            &layout,
            None,
            false,
            base_dir,
            1.0,
            &mut seen_ids,
            &mut diagnostics,
        );
    }

    crate::geometry_check::lint_visual_geometry(&resolved, &layout, &mut diagnostics);

    let rhythm = analyze_rhythm_with_layout(&resolved, &layout);
    for v in &rhythm.wcag_flash_violations {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: "wcag_flash_risk".to_string(),
            message: format!(
                "WCAG 2.3.1 flash violation: {} large-area high-contrast flashes in [{:.2}s, {:.2}s] (limit is 3 per 1s window)",
                v.flash_count, v.window_start, v.window_end
            ),
            json_pointer: "/nodes".to_string(),
            node_id: None,
            time: Some(v.window_start),
            fix_hint: Some(
                "Reduce flash frequency to <= 3 per second, soften luminance delta, or shrink flashing area below 25% of the canvas.".to_string(),
            ),
        });
    }

    let needs_fp = include_taste || history_path.is_some();
    let fp = if needs_fp {
        Some(fingerprint_scene_with(&resolved, &layout, &rhythm))
    } else {
        None
    };

    if include_taste {
        if let Some(ref fp_ref) = fp {
            diagnostics.extend(analyze_slop_with(&resolved, &layout, &rhythm, fp_ref).findings);
        }
    }

    if let (Some(path), Some(fp_ref)) = (history_path, fp.as_ref()) {
        let history = load_history(path);
        if !history.is_empty() {
            let recent_start = history.len().saturating_sub(5);
            if let Some((best_entry, best_dist)) = history[recent_start..]
                .iter()
                .filter(|entry| !is_same_scene_lineage(&entry.scene_path, scene_path))
                .map(|entry| (entry, fingerprint_distance(fp_ref, &entry.fingerprint)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
            {
                if best_dist < 0.18 {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Info,
                        code: "similar_to_recent".to_string(),
                        message: format!(
                            "Scene fingerprint is very close to recent run `{}` (distance {:.3} < 0.18).",
                            best_entry.scene_path, best_dist
                        ),
                        json_pointer: "/".to_string(),
                        node_id: None,
                        time: None,
                        fix_hint: Some(
                            "Run `kino spark` for fresh constraints or shift polarity, composition, and rhythm.".to_string(),
                        ),
                    });
                }
            }
        }
    }

    if resolved.requires_gpu {
        diagnostics.push(Diagnostic {
            severity: Severity::Info,
            code: "gpu_required".to_string(),
            message: "Scene uses GPU-only nodes and requires the GPU backend (ultrafast).".to_string(),
            json_pointer: "/nodes".to_string(),
            node_id: None,
            time: None,
            fix_hint: Some("Replace `type: \"gpu\"` nodes with portable 2D primitives if CPU-only portability is required.".to_string()),
        });
    }

    build_report(diagnostics, resolved.requires_gpu)
}

fn build_report(diagnostics: Vec<Diagnostic>, requires_gpu: bool) -> CheckReport {
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    CheckReport {
        ok: errors == 0,
        errors,
        warnings,
        requires_gpu,
        diagnostics,
    }
}

enum SiblingBackdrop {
    Color([f64; 3]),
    DynamicGpu,
}

fn is_same_scene_lineage(entry_path: &str, current: Option<&Path>) -> bool {
    let Some(cur) = current else {
        return false;
    };
    let ep = Path::new(entry_path);
    if ep == cur {
        return true;
    }
    if let (Ok(ca), Ok(cb)) = (std::fs::canonicalize(ep), std::fs::canonicalize(cur)) {
        if ca == cb {
            return true;
        }
        if ca.parent().is_some() && ca.parent() == cb.parent() {
            return true;
        }
    }
    ep.file_name().is_some() && ep.file_name() == cur.file_name()
}

fn rect_covers(outer: RectBox, inner: RectBox) -> bool {
    let ix0 = outer.x.max(inner.x);
    let iy0 = outer.y.max(inner.y);
    let ix1 = outer.right().min(inner.right());
    let iy1 = outer.bottom().min(inner.bottom());
    let iw = (ix1 - ix0).max(0.0);
    let ih = (iy1 - iy0).max(0.0);
    let inner_area = (inner.width * inner.height).max(1.0);
    (iw * ih) / inner_area >= 0.85
}

fn lint_camera(
    cam: &ResolvedCamera,
    base_ptr: &str,
    cam_id: &str,
    base_dir: Option<&Path>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(pan) = &cam.pan {
        lint_anim_vec2(pan, &format!("{base_ptr}/pan"), cam_id, diagnostics);
    }
    if let Some(zoom) = &cam.zoom {
        lint_anim_f64(zoom, &format!("{base_ptr}/zoom"), cam_id, diagnostics);
    }
    if let Some(rot) = &cam.rotation {
        lint_anim_f64(rot, &format!("{base_ptr}/rotation"), cam_id, diagnostics);
    }
    if let Some(sh) = &cam.shake {
        lint_anim_f64(sh, &format!("{base_ptr}/shake"), cam_id, diagnostics);
    }
    if let Some(foc) = &cam.focus {
        lint_anim_f64(foc, &format!("{base_ptr}/focus"), cam_id, diagnostics);
    }
    if let Some(ap) = &cam.aperture {
        lint_anim_f64(ap, &format!("{base_ptr}/aperture"), cam_id, diagnostics);
    }
    if let Some(haze) = &cam.haze {
        if has_placeholder(haze) {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "unresolved_placeholder".to_string(),
                message: format!("`{cam_id}.haze` still contains a placeholder: `{haze}`"),
                json_pointer: format!("{base_ptr}/haze"),
                node_id: None,
                time: None,
                fix_hint: Some("Define the key in top-level `vars`.".to_string()),
            });
        }
    }
    lint_effects_anims(&cam.effects, base_ptr, cam_id, base_dir, diagnostics);
}

#[allow(clippy::too_many_arguments)]
fn lint_siblings(
    nodes: &[ResolvedNode],
    scene: &ResolvedScene,
    stage_duration: f64,
    stage_camera: Option<&ResolvedCamera>,
    layout: &LayoutMap,
    inherited_bg: Option<[f64; 3]>,
    clipped: bool,
    base_dir: Option<&Path>,
    parent_scale: f64,
    seen_ids: &mut HashSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    let mut backdrops: Vec<(RectBox, f64, f64, SiblingBackdrop)> = Vec::new();
    for node in nodes {
        if node.hidden {
            continue;
        }
        let mut effective_bg = inherited_bg;
        if let Some(r) = layout.boxes.get(&node.id).copied() {
            for (br, bt_in, bt_out, kind) in backdrops.iter().rev() {
                if *bt_in <= node.time_in + 1e-4
                    && *bt_out >= node.time_out - 1e-4
                    && rect_covers(*br, r)
                {
                    effective_bg = match kind {
                        SiblingBackdrop::Color(rgb) => Some(*rgb),
                        SiblingBackdrop::DynamicGpu => None,
                    };
                    break;
                }
            }
        }
        lint_node(
            node,
            scene,
            stage_duration,
            stage_camera,
            layout,
            effective_bg,
            clipped,
            base_dir,
            parent_scale,
            seen_ids,
            out,
        );
        if let Some(r) = layout.boxes.get(&node.id).copied() {
            let mid = (node.time_in + node.time_out) * 0.5;
            if node.opacity.eval(mid) >= 0.85 {
                match &node.content {
                    ResolvedContent::Gpu { op, .. }
                        if matches!(op.as_str(), "shader" | "raymarch" | "feedback") =>
                    {
                        let full = RectBox {
                            x: 0.0,
                            y: 0.0,
                            width: scene.canvas.width as f64,
                            height: scene.canvas.height as f64,
                        };
                        backdrops.push((full, node.time_in, node.time_out, SiblingBackdrop::DynamicGpu));
                    }
                    ResolvedContent::Image { .. }
                    | ResolvedContent::Video { .. }
                    | ResolvedContent::Svg { .. } => {
                        backdrops.push((r, node.time_in, node.time_out, SiblingBackdrop::DynamicGpu));
                    }
                    ResolvedContent::Group { glass: Some(_), .. } => {
                        backdrops.push((r, node.time_in, node.time_out, SiblingBackdrop::DynamicGpu));
                    }
                    ResolvedContent::Rect { fill: Some(f), .. }
                    | ResolvedContent::Group { fill: Some(f), .. } => {
                        if let Some(rgb) = fill_primary_rgb(f) {
                            backdrops.push((r, node.time_in, node.time_out, SiblingBackdrop::Color(rgb)));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lint_node(
    node: &ResolvedNode,
    scene: &ResolvedScene,
    stage_duration: f64,
    stage_camera: Option<&ResolvedCamera>,
    layout: &LayoutMap,
    inherited_bg: Option<[f64; 3]>,
    clipped: bool,
    base_dir: Option<&Path>,
    parent_scale: f64,
    seen_ids: &mut HashSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    if !seen_ids.insert(node.id.clone()) {
        out.push(Diagnostic {
            severity: Severity::Warning,
            code: "duplicate_id".to_string(),
            message: format!("duplicate node id `{}`", node.id),
            json_pointer: node.pointer.clone(),
            node_id: Some(node.id.clone()),
            time: None,
            fix_hint: Some("Give each node a unique `id` for stable diffs and inspect queries.".to_string()),
        });
    }

    if node.time_in >= node.time_out {
        out.push(Diagnostic {
            severity: Severity::Error,
            code: "empty_time_window".to_string(),
            message: format!(
                "node `{}` has in ({:.3}s) >= out ({:.3}s)",
                node.id, node.time_in, node.time_out
            ),
            json_pointer: format!("{}/in", node.pointer),
            node_id: Some(node.id.clone()),
            time: Some(node.time_in),
            fix_hint: Some("Ensure `in` is strictly less than `out`.".to_string()),
        });
    }

    if node.time_out <= 0.0 || node.time_in >= stage_duration {
        out.push(Diagnostic {
            severity: Severity::Warning,
            code: "outside_canvas_duration".to_string(),
            message: format!(
                "node `{}` window [{:.2}s, {:.2}s] never overlaps stage [0, {:.2}s]",
                node.id, node.time_in, node.time_out, stage_duration
            ),
            json_pointer: node.pointer.clone(),
            node_id: Some(node.id.clone()),
            time: Some(node.time_in),
            fix_hint: Some("Adjust `in`/`out` or increase duration.".to_string()),
        });
    }

    lint_anim_f64(&node.opacity, &format!("{}/opacity", node.pointer), &node.id, out);
    if let Some(tr) = &node.transform {
        if let Some(a) = &tr.scale {
            lint_anim_vec2(a, &format!("{}/transform/scale", node.pointer), &node.id, out);
        }
        if let Some(a) = &tr.rotation {
            lint_anim_f64(a, &format!("{}/transform/rotation", node.pointer), &node.id, out);
        }
        if let Some(a) = &tr.skew {
            lint_anim_f64(a, &format!("{}/transform/skew", node.pointer), &node.id, out);
        }
        if let Some(a) = &tr.translate {
            lint_anim_vec2(a, &format!("{}/transform/translate", node.pointer), &node.id, out);
        }
        if let Some(a) = &tr.rotate_x {
            lint_anim_f64(a, &format!("{}/transform/rotate_x", node.pointer), &node.id, out);
        }
        if let Some(a) = &tr.rotate_y {
            lint_anim_f64(a, &format!("{}/transform/rotate_y", node.pointer), &node.id, out);
        }
        if let Some(a) = &tr.z {
            lint_anim_f64(a, &format!("{}/transform/z", node.pointer), &node.id, out);
        }
    }
    lint_effects_anims(&node.effects, &node.pointer, &node.id, base_dir, out);
    if let Some(mask) = &node.mask {
        lint_placeholders(&mask.node, out);
    }

    lint_keyframe_windows(node, out);
    lint_placeholders(node, out);

    let rect = layout.boxes.get(&node.id).copied();
    let sample_times = sample_window_times(node.time_in, node.time_out, stage_duration);

    let is_clipped = clipped || node.mask.is_some();
    if let Some(r) = rect {
        if r.width > 0.0 && r.height > 0.0 && !is_clipped {
            let mut reported_oob = false;
            for &t in &sample_times {
                if node.opacity.eval(t) <= 0.05 {
                    continue;
                }
                let vis = apply_transform_to_box(r, node.transform.as_ref(), t);
                if vis.is_out_of_bounds(scene.canvas.width as f64, scene.canvas.height as f64)
                    && !reported_oob
                {
                    reported_oob = true;
                    let is_text = matches!(node.content, ResolvedContent::Text { .. });
                    out.push(Diagnostic {
                        severity: if is_text { Severity::Warning } else { Severity::Info },
                        code: "out_of_bounds".to_string(),
                        message: format!(
                            "node `{}` extends outside canvas {}x{} at t={:.2}s (box {:.0},{:.0}..{:.0},{:.0})",
                            node.id,
                            scene.canvas.width,
                            scene.canvas.height,
                            t,
                            vis.x,
                            vis.y,
                            vis.right(),
                            vis.bottom()
                        ),
                        json_pointer: node.pointer.clone(),
                        node_id: Some(node.id.clone()),
                        time: Some(t),
                        fix_hint: Some("Check container padding/width or animation translate offset.".to_string()),
                    });
                }
            }
        }
    }

    let next_bg = match &node.content {
        ResolvedContent::Group { glass: Some(_), .. } => None,
        ResolvedContent::Group { fill, .. } => {
            fill.as_ref().and_then(fill_primary_rgb).or(inherited_bg)
        }
        _ => inherited_bg,
    };

    match &node.content {
        ResolvedContent::Path {
            morph,
            dash_offset,
            trim_start,
            trim_end,
            ..
        } => {
            for (name, a) in [
                ("morph", morph),
                ("dash_offset", dash_offset),
                ("trim_start", trim_start),
                ("trim_end", trim_end),
            ] {
                if let Some(a) = a {
                    lint_anim_f64(a, &format!("{}/{name}", node.pointer), &node.id, out);
                }
            }
        }
        ResolvedContent::Text {
            text,
            size,
            color,
            weight,
            tracking,
            dash_offset,
            axes,
            em_draw,
            glyphs,
            reveal,
            path_offset,
            number,
            scramble,
            skim,
            ..
        } => {
            for (name, a) in [
                ("weight", weight),
                ("tracking", tracking),
                ("dash_offset", dash_offset),
                ("em_draw", em_draw),
                ("reveal", reveal),
                ("path_offset", path_offset),
                ("number", number),
                ("scramble", scramble),
            ] {
                if let Some(a) = a {
                    lint_anim_f64(a, &format!("{}/{name}", node.pointer), &node.id, out);
                }
            }
            for (tag, a) in axes {
                lint_anim_f64(a, &format!("{}/axes/{tag}", node.pointer), &node.id, out);
            }
            if let Some(g) = glyphs {
                if let Some(a) = &g.offset {
                    lint_anim_vec2(a, &format!("{}/glyphs/offset", node.pointer), &node.id, out);
                }
                if let Some(a) = &g.scale {
                    lint_anim_vec2(a, &format!("{}/glyphs/scale", node.pointer), &node.id, out);
                }
                if let Some(a) = &g.opacity {
                    lint_anim_f64(a, &format!("{}/glyphs/opacity", node.pointer), &node.id, out);
                }
                if let Some(a) = &g.rotation {
                    lint_anim_f64(a, &format!("{}/glyphs/rotation", node.pointer), &node.id, out);
                }
            }
            let short_edge = scene.canvas.width.min(scene.canvas.height) as f64;
            let min_legible = (short_edge * 0.016).max(16.0);
            if *size < min_legible {
                out.push(Diagnostic {
                    severity: Severity::Warning,
                    code: "tiny_text".to_string(),
                    message: format!(
                        "text `{}` size {:.1}px is smaller than recommended {:.0}px for {}p",
                        node.id, size, min_legible, scene.canvas.height
                    ),
                    json_pointer: format!("{}/size", node.pointer),
                    node_id: Some(node.id.clone()),
                    time: Some(node.time_in),
                    fix_hint: Some(format!("Increase `size` to at least {:.0}.", min_legible.ceil())),
                });
            }

            if !skim {
                let clean = strip_text_markup(text);
                let words = clean.split_whitespace().count();
                let visible_dur = estimate_visible_duration(node, stage_duration);
                let needed = (0.6 + words as f64 * 0.22).min(4.0);
                if words > 0 && visible_dur < needed {
                    out.push(Diagnostic {
                        severity: Severity::Warning,
                        code: "too_brief".to_string(),
                        message: format!(
                            "text `{}` ({} words) is visible for {:.2}s; recommend at least {:.2}s",
                            node.id, words, visible_dur, needed
                        ),
                        json_pointer: node.pointer.clone(),
                        node_id: Some(node.id.clone()),
                        time: Some(node.time_in),
                        fix_hint: Some(format!(
                            "Extend `out` by at least {:.2}s or mark `\"skim\": true` for ambient labels.",
                            (needed - visible_dur).max(0.1)
                        )),
                    });
                }
            }

            if let (Some(fg), Some(bg)) = (parse_hex_rgb(color), inherited_bg) {
                let ratio = contrast_ratio(fg, bg);
                if ratio < 3.0 {
                    out.push(Diagnostic {
                        severity: Severity::Warning,
                        code: "low_contrast".to_string(),
                        message: format!(
                            "text `{}` contrast ratio {:.2}:1 against parent background is below 3.0:1",
                            node.id, ratio
                        ),
                        json_pointer: format!("{}/color", node.pointer),
                        node_id: Some(node.id.clone()),
                        time: Some(node.time_in),
                        fix_hint: Some("Use a higher-contrast text color or add a darker/lighter container fill.".to_string()),
                    });
                }
            }
        }
        ResolvedContent::Image { src, fit } => {
            if let Some(dir) = base_dir {
                let img_path = resolve_asset_path(dir, src);
                if !has_placeholder(src) && !img_path.is_file() {
                    out.push(Diagnostic {
                        severity: Severity::Error,
                        code: "missing_asset".to_string(),
                        message: format!(
                            "image `{}` file not found: `{}`",
                            node.id,
                            img_path.display()
                        ),
                        json_pointer: format!("{}/src", node.pointer),
                        node_id: Some(node.id.clone()),
                        time: Some(node.time_in),
                        fix_hint: Some("Check the path relative to the scene file or generate/capture the asset first.".to_string()),
                    });
                } else if let (Some(r), Some((nat_w, nat_h))) = (rect, read_image_dimensions(&img_path)) {
                    let t0 = node.time_in.max(0.0);
                    let t1 = node.time_out.min(stage_duration);
                    let cam_z = stage_camera
                        .and_then(|c| c.zoom.as_ref())
                        .map(|z| max_anim_f64_window(z, t0, t1))
                        .unwrap_or(1.0);
                    let node_s = node
                        .transform
                        .as_ref()
                        .and_then(|t| t.scale.as_ref())
                        .map(|s| max_anim_vec2_window(s, t0, t1))
                        .unwrap_or(1.0);
                    let eff_scale = cam_z * parent_scale * node_s;
                    let req_w = r.width * eff_scale;
                    let req_h = r.height * eff_scale;
                    let ratio_w = req_w / (nat_w.max(1) as f64);
                    let ratio_h = req_h / (nat_h.max(1) as f64);
                    let upscale = match fit {
                        ImageFit::Contain => ratio_w.min(ratio_h),
                        ImageFit::Cover | ImageFit::Fill => ratio_w.max(ratio_h),
                    };
                    if upscale > 1.15 {
                        out.push(Diagnostic {
                            severity: Severity::Warning,
                            code: "image_upscale".to_string(),
                            message: format!(
                                "image `{}` ({nat_w}x{nat_h}) is upscaled {:.2}x at peak zoom ({:.0}x{:.0}px needed)",
                                node.id, upscale, req_w, req_h
                            ),
                            json_pointer: format!("{}/src", node.pointer),
                            node_id: Some(node.id.clone()),
                            time: Some(node.time_in),
                            fix_hint: Some(format!(
                                "Capture `{src}` at higher DPI (deviceScaleFactor >= {:.0}) or reduce peak zoom.",
                                upscale.ceil().max(2.0)
                            )),
                        });
                    }
                }
            }
        }
        ResolvedContent::Video { src, time, .. } => {
            if let Some(a) = time {
                lint_anim_f64(a, &format!("{}/time", node.pointer), &node.id, out);
            }
            if let Some(dir) = base_dir {
                let vid_path = resolve_asset_path(dir, src);
                if !has_placeholder(src) && !vid_path.is_file() {
                    out.push(Diagnostic {
                        severity: Severity::Error,
                        code: "missing_asset".to_string(),
                        message: format!("video `{}` file not found: `{}`", node.id, vid_path.display()),
                        json_pointer: format!("{}/src", node.pointer),
                        node_id: Some(node.id.clone()),
                        time: Some(node.time_in),
                        fix_hint: Some("Check the video path relative to the scene file.".to_string()),
                    });
                }
            }
        }
        ResolvedContent::Svg { src, .. } | ResolvedContent::Lottie { src, .. } => {
            let label = if matches!(node.content, ResolvedContent::Lottie { .. }) {
                "lottie"
            } else {
                "svg"
            };
            if let Some(dir) = base_dir {
                let asset_path = resolve_asset_path(dir, src);
                if !has_placeholder(src) && !asset_path.is_file() {
                    out.push(Diagnostic {
                        severity: Severity::Error,
                        code: "missing_asset".to_string(),
                        message: format!("{label} `{}` file not found: `{}`", node.id, asset_path.display()),
                        json_pointer: format!("{}/src", node.pointer),
                        node_id: Some(node.id.clone()),
                        time: Some(node.time_in),
                        fix_hint: Some(format!("Check the {label} path relative to the scene file.")),
                    });
                }
            }
        }
        ResolvedContent::Captions { src, words, .. } => {
            if src.is_none() && words.is_none() {
                out.push(Diagnostic {
                    severity: Severity::Error,
                    code: "invalid_captions".to_string(),
                    message: format!("captions node `{}` requires either `src` or inline `words`", node.id),
                    json_pointer: node.pointer.clone(),
                    node_id: Some(node.id.clone()),
                    time: Some(node.time_in),
                    fix_hint: Some("Set `src` to a words JSON / SRT / VTT file or provide `words`.".to_string()),
                });
            }
            if let (Some(dir), Some(s)) = (base_dir, src.as_deref()) {
                let p = resolve_asset_path(dir, s);
                if !has_placeholder(s) && !p.is_file() {
                    out.push(Diagnostic {
                        severity: Severity::Error,
                        code: "missing_asset".to_string(),
                        message: format!("captions `{}` file not found: `{}`", node.id, p.display()),
                        json_pointer: format!("{}/src", node.pointer),
                        node_id: Some(node.id.clone()),
                        time: Some(node.time_in),
                        fix_hint: Some("Provide a Whisper/word JSON, SRT, or VTT file or check the file path.".to_string()),
                    });
                }
            }
        }
        ResolvedContent::Group { children, clip, .. } => {
            let t0 = node.time_in.max(0.0);
            let t1 = node.time_out.min(stage_duration);
            let group_s = node
                .transform
                .as_ref()
                .and_then(|t| t.scale.as_ref())
                .map(|s| max_anim_vec2_window(s, t0, t1))
                .unwrap_or(1.0);
            lint_siblings(
                children,
                scene,
                stage_duration,
                stage_camera,
                layout,
                next_bg,
                is_clipped || *clip,
                base_dir,
                parent_scale * group_s,
                seen_ids,
                out,
            );
        }
        _ => {}
    }
}

fn lint_anim_f64(anim: &ResolvedAnim<f64>, pointer: &str, node_id: &str, out: &mut Vec<Diagnostic>) {
    if let ResolvedAnim::Keys(keys) = anim {
        if keys.is_empty() {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "empty_keyframes".to_string(),
                message: format!("empty keyframe array on `{node_id}`"),
                json_pointer: pointer.to_string(),
                node_id: Some(node_id.to_string()),
                time: None,
                fix_hint: Some("Provide a static value or at least one keyframe.".to_string()),
            });
            return;
        }
        for w in keys.windows(2) {
            if w[1].t < w[0].t {
                out.push(Diagnostic {
                    severity: Severity::Error,
                    code: "unsorted_keyframes".to_string(),
                    message: format!(
                        "keyframe time {:.3}s precedes previous {:.3}s on `{node_id}`",
                        w[1].t, w[0].t
                    ),
                    json_pointer: pointer.to_string(),
                    node_id: Some(node_id.to_string()),
                    time: Some(w[1].t),
                    fix_hint: Some("Sort keyframes by ascending `t`.".to_string()),
                });
            }
            lint_ease(&w[0].ease, pointer, node_id, w[0].t, out);
        }
    }
}

fn lint_anim_vec2(
    anim: &ResolvedAnim<[f64; 2]>,
    pointer: &str,
    node_id: &str,
    out: &mut Vec<Diagnostic>,
) {
    if let ResolvedAnim::Keys(keys) = anim {
        if keys.is_empty() {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "empty_keyframes".to_string(),
                message: format!("empty keyframe array on `{node_id}`"),
                json_pointer: pointer.to_string(),
                node_id: Some(node_id.to_string()),
                time: None,
                fix_hint: Some("Provide a static [x, y] value or keyframes.".to_string()),
            });
            return;
        }
        for w in keys.windows(2) {
            if w[1].t < w[0].t {
                out.push(Diagnostic {
                    severity: Severity::Error,
                    code: "unsorted_keyframes".to_string(),
                    message: format!(
                        "keyframe time {:.3}s precedes previous {:.3}s on `{node_id}`",
                        w[1].t, w[0].t
                    ),
                    json_pointer: pointer.to_string(),
                    node_id: Some(node_id.to_string()),
                    time: Some(w[1].t),
                    fix_hint: Some("Sort keyframes by ascending `t`.".to_string()),
                });
            }
            lint_ease(&w[0].ease, pointer, node_id, w[0].t, out);
        }
    }
}

fn lint_ease(ease: &Ease, pointer: &str, node_id: &str, t: f64, out: &mut Vec<Diagnostic>) {
    match ease {
        Ease::Bezier { bezier } => {
            if bezier[0] < 0.0 || bezier[0] > 1.0 || bezier[2] < 0.0 || bezier[2] > 1.0 {
                out.push(Diagnostic {
                    severity: Severity::Error,
                    code: "invalid_bezier".to_string(),
                    message: format!("cubic-bezier x1/x2 must be within [0, 1] on `{node_id}`"),
                    json_pointer: pointer.to_string(),
                    node_id: Some(node_id.to_string()),
                    time: Some(t),
                    fix_hint: Some("Keep x1 and x2 in [0.0, 1.0], e.g. [0.16, 1.0, 0.3, 1.0].".to_string()),
                });
            }
        }
        Ease::Spring { spring } => {
            if spring[0] <= 0.0 || spring[1] <= 0.0 {
                out.push(Diagnostic {
                    severity: Severity::Error,
                    code: "invalid_spring".to_string(),
                    message: format!(
                        "spring [zeta, cycles] must be positive on `{node_id}` (first parameter is damping ratio zeta, not Framer damping)"
                    ),
                    json_pointer: pointer.to_string(),
                    node_id: Some(node_id.to_string()),
                    time: Some(t),
                    fix_hint: Some(
                        "Use positive [zeta, cycles], e.g. `{\"spring\": [0.72, 2.0]}` (~3-4% editorial overshoot).".to_string(),
                    ),
                });
            } else if spring[0] * spring[1] < 0.7 {
                out.push(Diagnostic {
                    severity: Severity::Warning,
                    code: "spring_underdamped".to_string(),
                    message: format!(
                        "spring [zeta={:.2}, cycles={:.2}] on `{node_id}` has zeta*cycles={:.2} < 0.70 and will ring/bounce heavily",
                        spring[0],
                        spring[1],
                        spring[0] * spring[1]
                    ),
                    json_pointer: pointer.to_string(),
                    node_id: Some(node_id.to_string()),
                    time: Some(t),
                    fix_hint: Some(
                        "First param is damping ratio zeta (not Framer damping). Raise zeta (e.g. 0.72) or cycles so zeta*cycles >= 0.70.".to_string(),
                    ),
                });
            }
        }
        _ => {}
    }
}

fn resolve_asset_path(base_dir: &Path, src: &str) -> std::path::PathBuf {
    let p = Path::new(src);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

fn lint_effects_anims(
    effects: &[ResolvedEffect],
    base_ptr: &str,
    node_id: &str,
    base_dir: Option<&Path>,
    out: &mut Vec<Diagnostic>,
) {
    for (i, eff) in effects.iter().enumerate() {
        let eptr = format!("{base_ptr}/effects/{i}");
        match eff {
            ResolvedEffect::Blur { radius } => {
                lint_anim_f64(radius, &format!("{eptr}/radius"), node_id, out);
            }
            ResolvedEffect::Aberration { amount } => {
                lint_anim_f64(amount, &format!("{eptr}/amount"), node_id, out);
            }
            ResolvedEffect::Glitch { amount, .. } => {
                lint_anim_f64(amount, &format!("{eptr}/amount"), node_id, out);
            }
            ResolvedEffect::StrokeOutline { width, .. } => {
                lint_anim_f64(width, &format!("{eptr}/width"), node_id, out);
            }
            ResolvedEffect::Repeater {
                dx,
                dy,
                rotate,
                scale,
                ..
            } => {
                lint_anim_f64(dx, &format!("{eptr}/dx"), node_id, out);
                lint_anim_f64(dy, &format!("{eptr}/dy"), node_id, out);
                lint_anim_f64(rotate, &format!("{eptr}/rotate"), node_id, out);
                lint_anim_f64(scale, &format!("{eptr}/scale"), node_id, out);
            }
            ResolvedEffect::Invert { amount } => {
                lint_anim_f64(amount, &format!("{eptr}/amount"), node_id, out);
            }
            ResolvedEffect::Threshold { level, .. } => {
                lint_anim_f64(level, &format!("{eptr}/level"), node_id, out);
            }
            ResolvedEffect::Wave {
                amplitude,
                wavelength,
                phase,
                ..
            } => {
                lint_anim_f64(amplitude, &format!("{eptr}/amplitude"), node_id, out);
                lint_anim_f64(wavelength, &format!("{eptr}/wavelength"), node_id, out);
                lint_anim_f64(phase, &format!("{eptr}/phase"), node_id, out);
            }
            ResolvedEffect::Twirl { angle, .. } => {
                lint_anim_f64(angle, &format!("{eptr}/angle"), node_id, out);
            }
            ResolvedEffect::LensFlare { x, y, .. } => {
                lint_anim_f64(x, &format!("{eptr}/x"), node_id, out);
                lint_anim_f64(y, &format!("{eptr}/y"), node_id, out);
            }
            ResolvedEffect::Adjust {
                exposure,
                contrast,
                saturation,
                hue,
                brightness,
                gamma,
            } => {
                for (name, a) in [
                    ("exposure", exposure),
                    ("contrast", contrast),
                    ("saturation", saturation),
                    ("hue", hue),
                    ("brightness", brightness),
                    ("gamma", gamma),
                ] {
                    if let Some(a) = a {
                        lint_anim_f64(a, &format!("{eptr}/{name}"), node_id, out);
                    }
                }
            }
            ResolvedEffect::Lut { src, .. } => {
                if let Some(dir) = base_dir {
                    let p = resolve_asset_path(dir, src);
                    if !has_placeholder(src) && !p.is_file() {
                        out.push(Diagnostic {
                            severity: Severity::Error,
                            code: "missing_asset".to_string(),
                            message: format!("LUT file on `{node_id}` not found: `{}`", p.display()),
                            json_pointer: format!("{eptr}/src"),
                            node_id: Some(node_id.to_string()),
                            time: None,
                            fix_hint: Some("Check the `.cube` LUT path relative to the scene file.".to_string()),
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

fn lint_audio(
    track: &crate::scene::ResolvedAudioTrack,
    idx: usize,
    base_dir: Option<&Path>,
    out: &mut Vec<Diagnostic>,
) {
    let pointer = format!("/audio/{idx}");
    lint_anim_f64(&track.volume, &format!("{pointer}/volume"), &track.id, out);
    if let Some(g) = &track.gain_db {
        lint_anim_f64(g, &format!("{pointer}/gain_db"), &track.id, out);
    }
    if track.src.trim().is_empty() {
        out.push(Diagnostic {
            severity: Severity::Error,
            code: "invalid_audio_window".to_string(),
            message: format!("audio track `{}` has an empty `src`", track.id),
            json_pointer: format!("{pointer}/src"),
            node_id: Some(track.id.clone()),
            time: Some(track.time_in),
            fix_hint: Some("Set `src` to an audio path or `sfx` to a built-in preset name.".to_string()),
        });
    } else if has_placeholder(&track.src) {
        out.push(Diagnostic {
            severity: Severity::Error,
            code: "unresolved_placeholder".to_string(),
            message: format!(
                "audio track `{}` `src` still contains a placeholder: `{}`",
                track.id, track.src
            ),
            json_pointer: format!("{pointer}/src"),
            node_id: Some(track.id.clone()),
            time: Some(track.time_in),
            fix_hint: Some("Define the key in top-level `vars` or fix the placeholder name.".to_string()),
        });
    } else if let Some(ref params) = track.sfx_params {
        if let Err(err) = crate::sfx::validate_sfx_params(params) {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "unknown_sfx".to_string(),
                message: format!("audio track `{}` has invalid SFX spec: {err}", track.id),
                json_pointer: format!("{pointer}/sfx"),
                node_id: Some(track.id.clone()),
                time: Some(track.time_in),
                fix_hint: Some("Use `kino sfx --list` or `kino schema sfx` to see presets, sculpting params, and synth waves.".to_string()),
            });
        }
    } else if track.src.starts_with("sfx:") {
        if !crate::sfx::is_valid_sfx(&track.src) {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "unknown_sfx".to_string(),
                message: format!("audio track `{}` uses unknown SFX preset `{}`", track.id, track.src),
                json_pointer: format!("{pointer}/sfx"),
                node_id: Some(track.id.clone()),
                time: Some(track.time_in),
                fix_hint: Some("Use `kino sfx --list` or `kino schema sfx` to see built-in presets.".to_string()),
            });
        }
    } else if let Some(dir) = base_dir {
        let p = resolve_asset_path(dir, &track.src);
        if !p.is_file() {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "missing_asset".to_string(),
                message: format!("audio track `{}` file not found: `{}`", track.id, p.display()),
                json_pointer: format!("{pointer}/src"),
                node_id: Some(track.id.clone()),
                time: Some(track.time_in),
                fix_hint: Some("Check the audio file path relative to the scene file.".to_string()),
            });
        }
    }
    if let Some(d) = track.duration {
        if d <= 0.0 {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "invalid_audio_window".to_string(),
                message: format!(
                    "audio track `{}` has duration {:.3}s starting at {:.3}s",
                    track.id, d, track.time_in
                ),
                json_pointer: pointer,
                node_id: Some(track.id.clone()),
                time: Some(track.time_in),
                fix_hint: Some(
                    "Make `out` later than `in`, and keep `in` before `canvas.duration`.".to_string(),
                ),
            });
        }
    }
}

fn key_span<T>(anim: &ResolvedAnim<T>) -> Option<(f64, f64)> {
    match anim {
        ResolvedAnim::Keys(keys) if keys.len() >= 2 => {
            let first = keys.iter().map(|k| k.t).fold(f64::INFINITY, f64::min);
            let last = keys.iter().map(|k| k.t).fold(f64::NEG_INFINITY, f64::max);
            Some((first, last))
        }
        _ => None,
    }
}

fn lint_keyframe_windows(node: &ResolvedNode, out: &mut Vec<Diagnostic>) {
    if node.time_in >= node.time_out {
        return;
    }
    let mut spans: Vec<(String, Option<(f64, f64)>)> = Vec::new();
    spans.push(("opacity".to_string(), key_span(&node.opacity)));
    if let Some(tr) = &node.transform {
        if let Some(a) = &tr.translate {
            spans.push(("transform/translate".to_string(), key_span(a)));
        }
        if let Some(a) = &tr.scale {
            spans.push(("transform/scale".to_string(), key_span(a)));
        }
        if let Some(a) = &tr.rotation {
            spans.push(("transform/rotation".to_string(), key_span(a)));
        }
        if let Some(a) = &tr.skew {
            spans.push(("transform/skew".to_string(), key_span(a)));
        }
        if let Some(a) = &tr.rotate_x {
            spans.push(("transform/rotate_x".to_string(), key_span(a)));
        }
        if let Some(a) = &tr.rotate_y {
            spans.push(("transform/rotate_y".to_string(), key_span(a)));
        }
        if let Some(a) = &tr.z {
            spans.push(("transform/z".to_string(), key_span(a)));
        }
    }
    for (i, eff) in node.effects.iter().enumerate() {
        match eff {
            ResolvedEffect::Blur { radius } => {
                spans.push((format!("effects/{i}/radius"), key_span(radius)));
            }
            ResolvedEffect::Aberration { amount } | ResolvedEffect::Glitch { amount, .. } => {
                spans.push((format!("effects/{i}/amount"), key_span(amount)));
            }
            ResolvedEffect::Adjust {
                exposure,
                contrast,
                saturation,
                hue,
                brightness,
                gamma,
            } => {
                for (name, a) in [
                    ("exposure", exposure),
                    ("contrast", contrast),
                    ("saturation", saturation),
                    ("hue", hue),
                    ("brightness", brightness),
                    ("gamma", gamma),
                ] {
                    if let Some(a) = a {
                        spans.push((format!("effects/{i}/{name}"), key_span(a)));
                    }
                }
            }
            _ => {}
        }
    }
    match &node.content {
        ResolvedContent::Video { time: Some(a), .. } => {
            spans.push(("time".to_string(), key_span(a)));
        }
        ResolvedContent::Path {
            morph,
            dash_offset,
            trim_start,
            trim_end,
            ..
        } => {
            for (name, a) in [
                ("morph", morph),
                ("dash_offset", dash_offset),
                ("trim_start", trim_start),
                ("trim_end", trim_end),
            ] {
                if let Some(a) = a {
                    spans.push((name.to_string(), key_span(a)));
                }
            }
        }
        ResolvedContent::Text {
            weight,
            tracking,
            dash_offset,
            axes,
            em_draw,
            glyphs,
            reveal,
            path_offset,
            number,
            scramble,
            ..
        } => {
            for (name, a) in [
                ("weight", weight),
                ("tracking", tracking),
                ("dash_offset", dash_offset),
                ("em_draw", em_draw),
                ("reveal", reveal),
                ("path_offset", path_offset),
                ("number", number),
                ("scramble", scramble),
            ] {
                if let Some(a) = a {
                    spans.push((name.to_string(), key_span(a)));
                }
            }
            for (tag, a) in axes {
                spans.push((format!("axes/{tag}"), key_span(a)));
            }
            if let Some(g) = glyphs {
                if let Some(a) = &g.offset {
                    spans.push(("glyphs/offset".to_string(), key_span(a)));
                }
                if let Some(a) = &g.scale {
                    spans.push(("glyphs/scale".to_string(), key_span(a)));
                }
                if let Some(a) = &g.opacity {
                    spans.push(("glyphs/opacity".to_string(), key_span(a)));
                }
                if let Some(a) = &g.rotation {
                    spans.push(("glyphs/rotation".to_string(), key_span(a)));
                }
            }
        }
        _ => {}
    }

    let eps = 1e-9;
    for (prop, span) in spans {
        let Some((first, last)) = span else { continue };
        let (when, time) = if last <= node.time_in + eps {
            ("ends before", last)
        } else if first >= node.time_out - eps {
            ("starts after", first)
        } else {
            continue;
        };
        out.push(Diagnostic {
            severity: Severity::Warning,
            code: "keyframe_outside_window".to_string(),
            message: format!(
                "`{prop}` keyframes on `{}` span [{first:.3}s, {last:.3}s] and {when} the node window [{:.3}s, {:.3}s]",
                node.id, node.time_in, node.time_out
            ),
            json_pointer: format!("{}/{prop}", node.pointer),
            node_id: Some(node.id.clone()),
            time: Some(time),
            fix_hint: Some(format!(
                "Use times relative to the node, e.g. `\"t\": \"@in\"`, `\"t\": \"@in + {:.2}s\"` or `\"t\": \"@out - 0.2s\"`.",
                (last - first).abs().max(0.1)
            )),
        });
    }
}

fn has_placeholder(s: &str) -> bool {
    s.find("{{")
        .map(|i| s[i + 2..].contains("}}"))
        .unwrap_or(false)
}

fn fill_strings(fill: &FillSpec) -> Vec<&str> {
    match fill {
        FillSpec::Color(c) => vec![c.as_str()],
        FillSpec::Gradient(g) => g.stops.iter().map(|s| s.color.as_str()).collect(),
    }
}

fn lint_placeholders(node: &ResolvedNode, out: &mut Vec<Diagnostic>) {
    let mut fields: Vec<(&str, &str)> = Vec::new();
    let stroke_of = |s: &Option<StrokeSpec>| s.as_ref().map(|s| s.color.clone());
    let mut owned: Vec<(&str, String)> = Vec::new();
    match &node.content {
        ResolvedContent::Group { fill, stroke, .. }
        | ResolvedContent::Rect { fill, stroke, .. }
        | ResolvedContent::Ellipse { fill, stroke } => {
            if let Some(f) = fill {
                for c in fill_strings(f) {
                    fields.push(("fill", c));
                }
            }
            if let Some(c) = stroke_of(stroke) {
                owned.push(("stroke", c));
            }
        }
        ResolvedContent::Path {
            d,
            to,
            fill,
            stroke,
            texture_color,
            ..
        } => {
            fields.push(("d", d));
            if let Some(t) = to {
                fields.push(("to", t));
            }
            if let Some(f) = fill {
                for c in fill_strings(f) {
                    fields.push(("fill", c));
                }
            }
            if let Some(c) = stroke_of(stroke) {
                owned.push(("stroke", c));
            }
            if let Some(tc) = texture_color {
                fields.push(("texture_color", tc));
            }
        }
        ResolvedContent::Text {
            text,
            font,
            color,
            stroke,
            em_color,
            em_font,
            em_highlight,
            em_underline_color,
            on_path,
            prefix,
            suffix,
            ..
        } => {
            fields.push(("text", text));
            fields.push(("color", color));
            if let Some(c) = stroke_of(stroke) {
                owned.push(("stroke", c));
            }
            for (name, v) in [
                ("font", font),
                ("em_color", em_color),
                ("em_font", em_font),
                ("em_highlight", em_highlight),
                ("em_underline_color", em_underline_color),
                ("on_path", on_path),
                ("prefix", prefix),
                ("suffix", suffix),
            ] {
                if let Some(v) = v {
                    fields.push((name, v));
                }
            }
        }
        ResolvedContent::Image { src, .. }
        | ResolvedContent::Video { src, .. }
        | ResolvedContent::Svg { src, .. }
        | ResolvedContent::Lottie { src, .. } => {
            fields.push(("src", src));
        }
        ResolvedContent::Code {
            code,
            title,
            language,
            theme,
            font,
            ..
        } => {
            fields.push(("code", code));
            if let Some(t) = title {
                fields.push(("title", t));
            }
            if let Some(l) = language {
                fields.push(("language", l));
            }
            if let Some(th) = theme {
                fields.push(("theme", th));
            }
            if let Some(f) = font {
                fields.push(("font", f));
            }
        }
        ResolvedContent::Captions {
            src,
            font,
            color,
            highlight,
            spoken,
            highlight_background,
            background,
            ..
        } => {
            for (name, v) in [
                ("src", src),
                ("font", font),
                ("color", color),
                ("highlight", highlight),
                ("spoken", spoken),
                ("highlight_background", highlight_background),
                ("background", background),
            ] {
                if let Some(v) = v {
                    fields.push((name, v));
                }
            }
        }
        ResolvedContent::Gpu { .. } => {}
    }
    for eff in &node.effects {
        match eff {
            ResolvedEffect::DropShadow { color, .. } => fields.push(("effects", color)),
            ResolvedEffect::Vignette { inner, outer } => {
                fields.push(("effects", inner));
                fields.push(("effects", outer));
            }
            ResolvedEffect::Lut { src, .. } => fields.push(("effects", src)),
            ResolvedEffect::FilmLook {
                vignette: Some(v), ..
            } => fields.push(("effects", v)),
            ResolvedEffect::Halftone { color: Some(c), .. } => fields.push(("effects", c)),
            ResolvedEffect::Engrave { ink, paper, .. } => {
                if let Some(c) = ink {
                    fields.push(("effects", c));
                }
                if let Some(c) = paper {
                    fields.push(("effects", c));
                }
            }
            ResolvedEffect::StrokeOutline { color, .. } => fields.push(("effects", color)),
            ResolvedEffect::Tint { dark, light } => {
                fields.push(("effects", dark));
                fields.push(("effects", light));
            }
            ResolvedEffect::ChromaKey { color, .. } => fields.push(("effects", color)),
            ResolvedEffect::DotMatrix { color: Some(c), .. }
            | ResolvedEffect::LightLeak { color: Some(c), .. }
            | ResolvedEffect::LensFlare { color: Some(c), .. } => fields.push(("effects", c)),
            _ => {}
        }
    }
    let owned_refs = owned.iter().map(|(n, v)| (*n, v.as_str()));
    let mut reported = HashSet::new();
    for (name, value) in fields.into_iter().chain(owned_refs) {
        if !has_placeholder(value) || !reported.insert(name) {
            continue;
        }
        out.push(Diagnostic {
            severity: Severity::Error,
            code: "unresolved_placeholder".to_string(),
            message: format!(
                "`{name}` on `{}` still contains a placeholder after expansion: `{value}`",
                node.id
            ),
            json_pointer: format!("{}/{name}", node.pointer),
            node_id: Some(node.id.clone()),
            time: Some(node.time_in),
            fix_hint: Some(
                "Define the key in top-level `vars`, in `use.vars`, or in the `repeat` item, or fix the placeholder name.".to_string(),
            ),
        });
    }
}

pub(crate) fn sample_window_times(t_in: f64, t_out: f64, duration: f64) -> Vec<f64> {
    let start = t_in.max(0.0);
    let end = t_out.min(duration);
    if end <= start {
        return Vec::new();
    }
    let steps = 8usize;
    (0..=steps)
        .map(|i| start + (end - start) * (i as f64 / steps as f64))
        .collect()
}

fn estimate_visible_duration(node: &ResolvedNode, duration: f64) -> f64 {
    let start = node.time_in.max(0.0);
    let end = node.time_out.min(duration);
    if end <= start {
        return 0.0;
    }
    let samples = 24usize;
    let dt = (end - start) / samples as f64;
    let mut visible = 0.0;
    for i in 0..samples {
        let t = start + (i as f64 + 0.5) * dt;
        if node.opacity.eval(t) >= 0.4 {
            visible += dt;
        }
    }
    visible
}

fn fill_primary_rgb(fill: &FillSpec) -> Option<[f64; 3]> {
    match fill {
        FillSpec::Color(c) => parse_hex_rgb(c),
        FillSpec::Gradient(g) => g.stops.first().and_then(|s| parse_hex_rgb(&s.color)),
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<[f64; 3]> {
    let s = hex.trim().strip_prefix('#')?;
    match s.len() {
        6 | 8 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()? as f64 / 255.0;
            let g = u8::from_str_radix(&s[2..4], 16).ok()? as f64 / 255.0;
            let b = u8::from_str_radix(&s[4..6], 16).ok()? as f64 / 255.0;
            Some([r, g, b])
        }
        3 => {
            let r = u8::from_str_radix(&s[0..1], 16).ok()? as f64 / 15.0;
            let g = u8::from_str_radix(&s[1..2], 16).ok()? as f64 / 15.0;
            let b = u8::from_str_radix(&s[2..3], 16).ok()? as f64 / 15.0;
            Some([r, g, b])
        }
        _ => None,
    }
}

pub fn rel_luminance([r, g, b]: [f64; 3]) -> f64 {
    let lin = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast_ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn check_rect_overlap(a: RectBox, b: RectBox) -> bool {
    a.intersects(&b)
}

fn max_anim_f64_window(anim: &ResolvedAnim<f64>, t0: f64, t1: f64) -> f64 {
    match anim {
        ResolvedAnim::Static(v) => v.abs(),
        ResolvedAnim::Keys(_) => {
            let end = t1.max(t0);
            let mut m = anim.eval(t0).abs();
            for i in 1..=16 {
                let t = t0 + (end - t0) * (i as f64 / 16.0);
                m = m.max(anim.eval(t).abs());
            }
            m
        }
    }
}

fn max_anim_vec2_window(anim: &ResolvedAnim<[f64; 2]>, t0: f64, t1: f64) -> f64 {
    match anim {
        ResolvedAnim::Static([x, y]) => x.abs().max(y.abs()),
        ResolvedAnim::Keys(_) => {
            let end = t1.max(t0);
            let [x0, y0] = anim.eval(t0);
            let mut m = x0.abs().max(y0.abs());
            for i in 1..=16 {
                let t = t0 + (end - t0) * (i as f64 / 16.0);
                let [x, y] = anim.eval(t);
                m = m.max(x.abs().max(y.abs()));
            }
            m
        }
    }
}

fn read_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(4096);
    file.take(65536).read_to_end(&mut bytes).ok()?;
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let chunk = &bytes[12..16];
        if chunk == b"VP8X" {
            let w = (u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0])) + 1;
            let h = (u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0])) + 1;
            return Some((w, h));
        }
        if chunk == b"VP8 " && bytes[23..26] == [0x9d, 0x01, 0x2a] {
            let w = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff) as u32;
            let h = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff) as u32;
            return Some((w, h));
        }
        if chunk == b"VP8L" && bytes[20] == 0x2f {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3fff) + 1;
            let h = ((bits >> 14) & 0x3fff) + 1;
            return Some((w, h));
        }
    }
    if bytes.len() >= 12 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                break;
            }
            let marker = bytes[i + 1];
            i += 2;
            if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
                let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                return Some((w, h));
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 {
                break;
            }
            i += seg_len;
        }
    }
    None
}
