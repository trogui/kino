use crate::check::{sample_window_times, Diagnostic, Severity};
use crate::layout::{
    apply_transform_to_box, estimate_text_bounds_for_font, text_measured_ink_box, LayoutMap,
    RectBox,
};
use crate::scene::{
    ResolvedCamera, ResolvedContent, ResolvedNode, ResolvedScene, ResolvedTransform, TextAlign,
    TransitionKind,
};

fn rect_overlap_dims(a: RectBox, b: RectBox) -> (f64, f64) {
    let ox = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0);
    let oy = (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
    (ox, oy)
}

fn apply_ancestor_transforms(
    mut rect: RectBox,
    ancestors: &[(&ResolvedTransform, RectBox)],
    t: f64,
) -> RectBox {
    for &(tr, parent_rect) in ancestors.iter().rev() {
        let [dx, dy] = tr.translate.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
        let [sx, sy] = tr.scale.as_ref().map(|a| a.eval(t)).unwrap_or([1.0, 1.0]);
        let rot_rad = tr.rotation.as_ref().map(|a| a.eval(t)).unwrap_or(0.0).to_radians();
        let skew_tan = tr
            .skew
            .as_ref()
            .map(|a| a.eval(t).to_radians().tan())
            .unwrap_or(0.0);
        let ax = parent_rect.x + parent_rect.width * tr.anchor[0];
        let ay = parent_rect.y + parent_rect.height * tr.anchor[1];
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
        for [cx, cy] in corners {
            let lx0 = (cx - ax) * sx;
            let ly = (cy - ay) * sy;
            let lx = lx0 + ly * skew_tan;
            let rx = lx * cos - ly * sin + ax + dx;
            let ry = lx * sin + ly * cos + ay + dy;
            min_x = min_x.min(rx);
            min_y = min_y.min(ry);
            max_x = max_x.max(rx);
            max_y = max_y.max(ry);
        }
        rect = RectBox {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
        };
    }
    rect
}

fn project_camera_screen_box(
    world_rect: RectBox,
    camera: Option<&ResolvedCamera>,
    cw: f64,
    ch: f64,
    t: f64,
) -> RectBox {
    let Some(cam) = camera else {
        return world_rect;
    };
    let z = cam.zoom.as_ref().map(|a| a.eval(t)).unwrap_or(1.0).max(0.01);
    let [px, py] = cam.pan.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
    let cx = cw * 0.5;
    let cy = ch * 0.5;
    let x = (world_rect.x - cx - px) * z + cx;
    let y = (world_rect.y - cy - py) * z + cy;
    RectBox {
        x,
        y,
        width: world_rect.width * z,
        height: world_rect.height * z,
    }
}

fn text_sample_string(node: &ResolvedNode, t: f64) -> Option<String> {
    if let ResolvedContent::Text {
        text,
        number,
        decimals,
        prefix,
        suffix,
        ..
    } = &node.content
    {
        if let Some(num) = number {
            let v = num.eval(t);
            let prec = decimals.unwrap_or(0) as usize;
            Some(format!(
                "{}{:.prec$}{}",
                prefix.as_deref().unwrap_or(""),
                v,
                suffix.as_deref().unwrap_or("")
            ))
        } else {
            Some(text.clone())
        }
    } else {
        None
    }
}

fn node_measured_box_at(
    node: &ResolvedNode,
    layout: &LayoutMap,
    ancestors: &[(&ResolvedTransform, RectBox)],
    t: f64,
) -> Option<RectBox> {
    let raw = layout.boxes.get(&node.id).copied()?;
    let base = match &node.content {
        ResolvedContent::Text {
            font,
            size,
            weight,
            line_height,
            tracking,
            align,
            ..
        } => {
            let sample = text_sample_string(node, t)?;
            let w_val = weight.as_ref().map(|a| a.eval(t)).unwrap_or(400.0);
            let tr_val = tracking.as_ref().map(|a| a.eval(t)).unwrap_or(0.0);
            text_measured_ink_box(
                raw,
                &sample,
                font.as_deref(),
                *size,
                w_val,
                *line_height,
                tr_val,
                *align,
            )
        }
        _ => raw,
    };
    let own = apply_transform_to_box(base, node.transform.as_ref(), t);
    Some(apply_ancestor_transforms(own, ancestors, t))
}

struct BackdropEntry<'a> {
    node: &'a ResolvedNode,
    radius: f64,
}

struct GlobalTextItem<'a> {
    node: &'a ResolvedNode,
    ancestors: Vec<(&'a ResolvedTransform, RectBox)>,
    stage_offset: f64,
    stage_dur: f64,
    camera: Option<&'a ResolvedCamera>,
}

struct HudBlocker<'a> {
    node: &'a ResolvedNode,
    ancestors: Vec<(&'a ResolvedTransform, RectBox)>,
}

struct StageTargetItem<'a> {
    node: &'a ResolvedNode,
    kind: &'static str,
    ancestors: Vec<(&'a ResolvedTransform, RectBox)>,
    stage_offset: f64,
    stage_dur: f64,
    camera: Option<&'a ResolvedCamera>,
}

pub(crate) fn lint_visual_geometry(
    scene: &ResolvedScene,
    layout: &LayoutMap,
    out: &mut Vec<Diagnostic>,
) {
    let cw = scene.canvas.width as f64;
    let ch = scene.canvas.height as f64;
    let canvas_area = (cw * ch).max(1.0);

    let mut all_texts: Vec<GlobalTextItem<'_>> = Vec::new();
    let mut hud_blockers: Vec<HudBlocker<'_>> = Vec::new();
    let mut stage_targets: Vec<StageTargetItem<'_>> = Vec::new();

    let empty_anc: Vec<(&ResolvedTransform, RectBox)> = Vec::new();
    audit_sibling_geometry(
        &scene.nodes,
        scene,
        layout,
        canvas_area,
        0.0,
        scene.canvas.duration,
        scene.camera.as_ref(),
        false,
        false,
        None,
        &empty_anc,
        &mut all_texts,
        &mut hud_blockers,
        &mut stage_targets,
        out,
    );

    for (sidx, shot) in scene.shots.iter().enumerate() {
        audit_sibling_geometry(
            &shot.nodes,
            scene,
            layout,
            canvas_area,
            shot.start,
            shot.duration,
            shot.camera.as_ref(),
            false,
            false,
            None,
            &empty_anc,
            &mut all_texts,
            &mut hud_blockers,
            &mut stage_targets,
            out,
        );

        if let Some(next_shot) = scene.shots.get(sidx + 1) {
            if let Some(tr) = &next_shot.transition {
                let td = tr.duration.unwrap_or(0.5);
                if tr.kind != TransitionKind::Cut && td > 0.05 {
                    for n in &shot.nodes {
                        if n.hidden {
                            continue;
                        }
                        if matches!(n.content, ResolvedContent::Text { skim: false, .. })
                            && n.time_out < shot.duration - 0.05
                            && n.time_out >= shot.duration - td - 0.35
                        {
                            out.push(Diagnostic {
                                severity: Severity::Info,
                                code: "early_exit_before_transition".to_string(),
                                message: format!(
                                    "text `{}` ends at {:.2}s before shot `{}` finishes ({:.2}s) and will vanish during the {:.2}s outgoing transition",
                                    n.id, n.time_out, shot.id, shot.duration, td
                                ),
                                json_pointer: format!("{}/out", n.pointer),
                                node_id: Some(n.id.clone()),
                                time: Some(shot.start + n.time_out),
                                fix_hint: Some(format!(
                                    "Extend `out` to at least {:.2}s (or omit `out`) so the text holds through the transition.",
                                    shot.duration
                                )),
                            });
                        }
                    }
                }
            }
        }
    }

    if !scene.hud.is_empty() {
        audit_sibling_geometry(
            &scene.hud,
            scene,
            layout,
            canvas_area,
            0.0,
            scene.canvas.duration,
            None,
            true,
            false,
            None,
            &empty_anc,
            &mut all_texts,
            &mut hud_blockers,
            &mut stage_targets,
            out,
        );
    }

    for i in 0..all_texts.len() {
        for j in (i + 1)..all_texts.len() {
            let a = &all_texts[i];
            let b = &all_texts[j];
            let a_g_in = a.stage_offset + a.node.time_in.clamp(0.0, a.stage_dur);
            let a_g_out = a.stage_offset + a.node.time_out.clamp(0.0, a.stage_dur);
            let b_g_in = b.stage_offset + b.node.time_in.clamp(0.0, b.stage_dur);
            let b_g_out = b.stage_offset + b.node.time_out.clamp(0.0, b.stage_dur);
            let ov_in = a_g_in.max(b_g_in);
            let ov_out = a_g_out.min(b_g_out);
            if ov_out - ov_in < 0.05 {
                continue;
            }
            for step in 0..5 {
                let gt = ov_in + (ov_out - ov_in) * ((step as f64 + 0.5) / 5.0);
                let ta = gt - a.stage_offset;
                let tb = gt - b.stage_offset;
                if a.node.opacity.eval(ta) <= 0.15 || b.node.opacity.eval(tb) <= 0.15 {
                    continue;
                }
                let Some(ba_world) = node_measured_box_at(a.node, layout, &a.ancestors, ta) else {
                    continue;
                };
                let Some(bb_world) = node_measured_box_at(b.node, layout, &b.ancestors, tb) else {
                    continue;
                };
                let ba = project_camera_screen_box(ba_world, a.camera, cw, ch, ta);
                let bb = project_camera_screen_box(bb_world, b.camera, cw, ch, tb);
                let (ox, oy) = rect_overlap_dims(ba, bb);
                if ox >= 2.0 && oy >= 2.0 {
                    out.push(Diagnostic {
                        severity: Severity::Warning,
                        code: "text_overlap".to_string(),
                        message: format!(
                            "text `{}` overlaps text `{}` at t={:.2}s ({:.0}x{:.0}px overlap)",
                            a.node.id, b.node.id, gt, ox, oy
                        ),
                        json_pointer: b.node.pointer.clone(),
                        node_id: Some(b.node.id.clone()),
                        time: Some(gt),
                        fix_hint: Some(format!(
                            "Separate `{}` and `{}` in y/x position or stagger their in/out windows.",
                            a.node.id, b.node.id
                        )),
                    });
                    break;
                }
            }
        }
    }

    for hb in &hud_blockers {
        for tgt in &stage_targets {
            let h_in = hb.node.time_in;
            let h_out = hb.node.time_out;
            let t_in = tgt.stage_offset + tgt.node.time_in.clamp(0.0, tgt.stage_dur);
            let t_out = tgt.stage_offset + tgt.node.time_out.clamp(0.0, tgt.stage_dur);
            let ov_in = h_in.max(t_in);
            let ov_out = h_out.min(t_out);
            if ov_out - ov_in < 0.05 {
                continue;
            }
            for step in 0..5 {
                let gt = ov_in + (ov_out - ov_in) * ((step as f64 + 0.5) / 5.0);
                let lt = gt - tgt.stage_offset;
                if hb.node.opacity.eval(gt) <= 0.15 || tgt.node.opacity.eval(lt) <= 0.15 {
                    continue;
                }
                let Some(hbox) = node_measured_box_at(hb.node, layout, &hb.ancestors, gt) else {
                    continue;
                };
                let Some(tbox_world) = node_measured_box_at(tgt.node, layout, &tgt.ancestors, lt) else {
                    continue;
                };
                let tbox = project_camera_screen_box(tbox_world, tgt.camera, cw, ch, lt);
                let (ox, oy) = rect_overlap_dims(hbox, tbox);
                let min_ov = if tgt.kind == "click" { 1.0 } else { 4.0 };
                if ox >= min_ov && oy >= min_ov {
                    out.push(Diagnostic {
                        severity: Severity::Warning,
                        code: "hud_overlaps_content".to_string(),
                        message: format!(
                            "HUD `{}` covers {} `{}` at t={:.2}s ({:.0}x{:.0}px overlap)",
                            hb.node.id, tgt.kind, tgt.node.id, gt, ox, oy
                        ),
                        json_pointer: hb.node.pointer.clone(),
                        node_id: Some(hb.node.id.clone()),
                        time: Some(gt),
                        fix_hint: Some(format!(
                            "Move HUD `{}` clear of `{}` or shift the stage content / window_frame y down.",
                            hb.node.id, tgt.node.id
                        )),
                    });
                    break;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn audit_sibling_geometry<'a>(
    nodes: &'a [ResolvedNode],
    scene: &ResolvedScene,
    layout: &LayoutMap,
    canvas_area: f64,
    stage_offset: f64,
    stage_dur: f64,
    camera: Option<&'a ResolvedCamera>,
    is_hud: bool,
    clipped: bool,
    container_box: Option<(&'a str, RectBox, bool)>,
    ancestors: &[(&'a ResolvedTransform, RectBox)],
    all_texts: &mut Vec<GlobalTextItem<'a>>,
    hud_blockers: &mut Vec<HudBlocker<'a>>,
    stage_targets: &mut Vec<StageTargetItem<'a>>,
    out: &mut Vec<Diagnostic>,
) {
    let cw = scene.canvas.width as f64;
    let ch = scene.canvas.height as f64;
    let margin_x = (cw * 0.015).max(16.0);
    let margin_y = (ch * 0.015).max(12.0);
    let mut sibling_backdrops: Vec<BackdropEntry<'a>> = Vec::new();

    for node in nodes {
        if node.hidden {
            continue;
        }
        let rect = layout.boxes.get(&node.id).copied();
        let t_mid = ((node.time_in.max(0.0) + node.time_out.min(stage_dur)) * 0.5).clamp(0.0, stage_dur);

        if let Some((cid, cbox, cclip)) = container_box {
            if !cclip {
                if let Some(m) = node_measured_box_at(node, layout, ancestors, t_mid) {
                    if m.width > 1.0 && m.height > 1.0 && node.opacity.eval(t_mid) > 0.15 {
                        let left_over = cbox.x - m.x;
                        let right_over = m.right() - cbox.right();
                        let top_over = cbox.y - m.y;
                        let bot_over = m.bottom() - cbox.bottom();
                        let max_over = left_over.max(right_over).max(top_over).max(bot_over);
                        if max_over > 4.0 {
                            out.push(Diagnostic {
                                severity: Severity::Warning,
                                code: "child_overflows_container".to_string(),
                                message: format!(
                                    "node `{}` overflows parent container `{}` by {:.0}px at t={:.2}s",
                                    node.id, cid, max_over, stage_offset + t_mid
                                ),
                                json_pointer: node.pointer.clone(),
                                node_id: Some(node.id.clone()),
                                time: Some(stage_offset + t_mid),
                                fix_hint: Some(format!(
                                    "Widen/enlarge `{cid}`, add padding/flex layout, or reduce `{}` size.",
                                    node.id
                                )),
                            });
                        }
                    }
                }
            }
        }

        if is_hud {
            let is_pill_or_box = match &node.content {
                ResolvedContent::Rect { fill, stroke, .. }
                | ResolvedContent::Group { fill, stroke, .. } => fill.is_some() || stroke.is_some(),
                _ => false,
            };
            if is_pill_or_box {
                if let Some(r) = rect {
                    if r.width * r.height < canvas_area * 0.65 && r.width > 10.0 && r.height > 10.0 {
                        hud_blockers.push(HudBlocker {
                            node,
                            ancestors: ancestors.to_vec(),
                        });
                    }
                }
            }
        } else {
            if node.pointer.ends_with("/bar_color") {
                stage_targets.push(StageTargetItem {
                    node,
                    kind: "window bar",
                    ancestors: ancestors.to_vec(),
                    stage_offset,
                    stage_dur,
                    camera,
                });
            } else if node.id.contains("_ring_") && matches!(node.content, ResolvedContent::Ellipse { .. }) {
                stage_targets.push(StageTargetItem {
                    node,
                    kind: "click",
                    ancestors: ancestors.to_vec(),
                    stage_offset,
                    stage_dur,
                    camera,
                });
            }
        }

        match &node.content {
            ResolvedContent::Text {
                font,
                size,
                weight,
                line_height,
                tracking,
                align,
                skim,
                ..
            } => {
                all_texts.push(GlobalTextItem {
                    node,
                    ancestors: ancestors.to_vec(),
                    stage_offset,
                    stage_dur,
                    camera,
                });
                if !is_hud && !*skim && !node.pointer.ends_with("/title") {
                    stage_targets.push(StageTargetItem {
                        node,
                        kind: "text",
                        ancestors: ancestors.to_vec(),
                        stage_offset,
                        stage_dur,
                        camera,
                    });
                }

                if let (Some(r), Some(sample)) = (rect, text_sample_string(node, t_mid)) {
                    let w_val = weight.as_ref().map(|a| a.eval(t_mid)).unwrap_or(400.0);
                    let tr_val = tracking.as_ref().map(|a| a.eval(t_mid)).unwrap_or(0.0);
                    if let Some(exp_h) = node.box_spec.height {
                        let (_, est_h) = estimate_text_bounds_for_font(
                            &sample,
                            font.as_deref(),
                            *size,
                            *line_height,
                            r.width.max(1.0),
                            tr_val,
                            w_val,
                        );
                        if est_h > exp_h + size * 0.25 {
                            out.push(Diagnostic {
                                severity: Severity::Warning,
                                code: "text_height_overflow".to_string(),
                                message: format!(
                                    "text `{}` needs ~{:.0}px height to wrap inside {:.0}px width, exceeding explicit box.height {:.0}px",
                                    node.id, est_h, r.width, exp_h
                                ),
                                json_pointer: format!("{}/box/height", node.pointer),
                                node_id: Some(node.id.clone()),
                                time: Some(stage_offset + node.time_in),
                                fix_hint: Some(format!(
                                    "Increase `box.height` to at least {:.0}, widen `box.width`, or omit `box.height`.",
                                    est_h.ceil()
                                )),
                            });
                        }
                    }

                    if let Some(ink) = node_measured_box_at(node, layout, ancestors, t_mid) {
                        if node.opacity.eval(t_mid) > 0.15 {
                            for bg_entry in sibling_backdrops.iter().rev() {
                                let ov_in = node.time_in.max(bg_entry.node.time_in).max(0.0);
                                let ov_out = node.time_out.min(bg_entry.node.time_out).min(stage_dur);
                                if ov_out - ov_in < 0.05 {
                                    continue;
                                }
                                let ts = (ov_in + ov_out) * 0.5;
                                if node.opacity.eval(ts) <= 0.15 || bg_entry.node.opacity.eval(ts) <= 0.15 {
                                    continue;
                                }
                                let Some(t_ink) = node_measured_box_at(node, layout, ancestors, ts) else {
                                    continue;
                                };
                                let Some(bg_box) = node_measured_box_at(bg_entry.node, layout, ancestors, ts) else {
                                    continue;
                                };
                                let (ox, oy) = rect_overlap_dims(t_ink, bg_box);
                                let y_match = oy >= t_ink.height * 0.5;
                                let x_center_in = t_ink.center()[0] >= bg_box.x && t_ink.center()[0] <= bg_box.right();
                                let area_match = (ox * oy) >= (t_ink.width * t_ink.height).max(1.0) * 0.45;
                                if !(y_match && (x_center_in || area_match)) {
                                    continue;
                                }
                                let corner_inset = if bg_entry.radius >= 16.0
                                    && bg_box.height <= bg_entry.radius * 2.6
                                {
                                    (bg_entry.radius * 0.22).min(14.0)
                                } else {
                                    2.0
                                };
                                let left_over = (bg_box.x + corner_inset) - t_ink.x;
                                let right_over = t_ink.right() - (bg_box.right() - corner_inset);
                                let top_over = (bg_box.y + 1.0) - t_ink.y;
                                let bot_over = t_ink.bottom() - (bg_box.bottom() - 1.0);
                                let max_over = left_over.max(right_over).max(top_over).max(bot_over);
                                if max_over > 1.0 {
                                    let needed_w = (t_ink.width + corner_inset * 2.0 + 48.0).ceil();
                                    out.push(Diagnostic {
                                        severity: Severity::Warning,
                                        code: "text_overflows_backdrop".to_string(),
                                        message: format!(
                                            "text `{}` (~{:.0}x{:.0}px) overflows backdrop `{}` ({:.0}x{:.0}px) by {:.0}px at t={:.2}s",
                                            node.id,
                                            t_ink.width,
                                            t_ink.height,
                                            bg_entry.node.id,
                                            bg_box.width,
                                            bg_box.height,
                                            max_over,
                                            stage_offset + ts
                                        ),
                                        json_pointer: node.pointer.clone(),
                                        node_id: Some(node.id.clone()),
                                        time: Some(stage_offset + ts),
                                        fix_hint: Some(format!(
                                            "Wrap `{}` inside a flex `group` with `padding` so the pill auto-sizes, or widen `{}` to >= {:.0}px.",
                                            node.id, bg_entry.node.id, needed_w
                                        )),
                                    });
                                } else if bg_box.height < t_ink.height * 2.8 {
                                    let dy = (t_ink.center()[1] - bg_box.center()[1]).abs();
                                    let dx = if matches!(align, TextAlign::Center) {
                                        (t_ink.center()[0] - bg_box.center()[0]).abs()
                                    } else {
                                        0.0
                                    };
                                    if dy > 12.0 || dx > 16.0 {
                                        out.push(Diagnostic {
                                            severity: Severity::Warning,
                                            code: "misaligned_text_in_box".to_string(),
                                            message: format!(
                                                "text `{}` is off-center inside backdrop `{}` (dx={:.0}px, dy={:.0}px) at t={:.2}s",
                                                node.id, bg_entry.node.id, dx, dy, stage_offset + ts
                                            ),
                                            json_pointer: node.pointer.clone(),
                                            node_id: Some(node.id.clone()),
                                            time: Some(stage_offset + ts),
                                            fix_hint: Some(format!(
                                                "Center `{}` inside `{}` using a flex `group` (`align: \"center\", justify: \"center\"`).",
                                                node.id, bg_entry.node.id
                                            )),
                                        });
                                    }
                                }
                                break;
                            }

                            if !*skim && !clipped && node.mask.is_none() {
                                let in_canvas = !ink.is_out_of_bounds(cw, ch);
                                let near_edge = ink.x < margin_x
                                    || ink.right() > cw - margin_x
                                    || ink.y < margin_y
                                    || ink.bottom() > ch - margin_y;
                                if in_canvas && near_edge {
                                    out.push(Diagnostic {
                                        severity: Severity::Warning,
                                        code: "text_near_edge".to_string(),
                                        message: format!(
                                            "text `{}` sits too close to the canvas edge at t={:.2}s (ink {:.0},{:.0}..{:.0},{:.0})",
                                            node.id, stage_offset + t_mid, ink.x, ink.y, ink.right(), ink.bottom()
                                        ),
                                        json_pointer: node.pointer.clone(),
                                        node_id: Some(node.id.clone()),
                                        time: Some(stage_offset + t_mid),
                                        fix_hint: Some("Keep non-ambient text inside a >=2% title-safe margin.".to_string()),
                                    });
                                }
                            }
                        }
                    }

                    if !*skim && !is_hud {
                        if let Some(cam) = camera {
                            let samples = sample_window_times(node.time_in, node.time_out, stage_dur);
                            for &st in &samples {
                                if node.opacity.eval(st) <= 0.2 {
                                    continue;
                                }
                                let z = cam.zoom.as_ref().map(|a| a.eval(st)).unwrap_or(1.0).max(0.01);
                                let [px, py] = cam.pan.as_ref().map(|a| a.eval(st)).unwrap_or([0.0, 0.0]);
                                if (z - 1.0).abs() < 0.01 && px.abs() < 1.0 && py.abs() < 1.0 {
                                    continue;
                                }
                                let Some(ink_w) = node_measured_box_at(node, layout, ancestors, st) else {
                                    continue;
                                };
                                let screen = project_camera_screen_box(ink_w, Some(cam), cw, ch, st);
                                if screen.x < -4.0
                                    || screen.y < -4.0
                                    || screen.right() > cw + 4.0
                                    || screen.bottom() > ch + 4.0
                                {
                                    out.push(Diagnostic {
                                        severity: Severity::Warning,
                                        code: "camera_crops_text".to_string(),
                                        message: format!(
                                            "camera zoom/pan crops text `{}` outside screen at t={:.2}s (screen box {:.0},{:.0}..{:.0},{:.0})",
                                            node.id,
                                            stage_offset + st,
                                            screen.x,
                                            screen.y,
                                            screen.right(),
                                            screen.bottom()
                                        ),
                                        json_pointer: node.pointer.clone(),
                                        node_id: Some(node.id.clone()),
                                        time: Some(stage_offset + st),
                                        fix_hint: Some(
                                            "Move persistent headlines to top-level `hud`, or lower camera zoom while this text is visible.".to_string(),
                                        ),
                                    });
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            ResolvedContent::Rect { fill, stroke, radius } => {
                if (fill.is_some() || stroke.is_some()) && rect.is_some() {
                    let r = rect.unwrap();
                    if r.width * r.height < canvas_area * 0.78 && r.width > 12.0 && r.height > 12.0 {
                        sibling_backdrops.push(BackdropEntry {
                            node,
                            radius: radius.unwrap_or(0.0),
                        });
                    }
                }
            }
            ResolvedContent::Group {
                fill,
                stroke,
                radius,
                clip,
                children,
                ..
            } => {
                let mut next_anc = ancestors.to_vec();
                if let (Some(tr), Some(r)) = (&node.transform, rect) {
                    next_anc.push((tr, r));
                }
                let next_container = if (fill.is_some() || stroke.is_some())
                    && !node.id.ends_with("_body")
                    && rect.map(|r| r.width > 1.0 && r.height > 1.0).unwrap_or(false)
                {
                    let cbox = node_measured_box_at(node, layout, ancestors, t_mid).unwrap_or(rect.unwrap());
                    Some((node.id.as_str(), cbox, *clip))
                } else {
                    None
                };
                if (fill.is_some() || stroke.is_some()) && rect.is_some() {
                    let r = rect.unwrap();
                    if r.width * r.height < canvas_area * 0.78 && r.width > 12.0 && r.height > 12.0 {
                        sibling_backdrops.push(BackdropEntry {
                            node,
                            radius: radius.unwrap_or(0.0),
                        });
                    }
                }
                audit_sibling_geometry(
                    children,
                    scene,
                    layout,
                    canvas_area,
                    stage_offset,
                    stage_dur,
                    camera,
                    is_hud,
                    clipped || *clip || node.mask.is_some(),
                    next_container,
                    &next_anc,
                    all_texts,
                    hud_blockers,
                    stage_targets,
                    out,
                );
            }
            _ => {}
        }
    }
}
