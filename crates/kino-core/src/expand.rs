use crate::curve::{Ease, NamedEase, ResolvedAnim, ResolvedKeyframe};
use crate::scene::{
    AudioTrack, BoxSpec, CameraSpec, EffectSpec, GlyphAnimSpec, Node, NodeContent,
    ResolvedAudioTrack, ResolvedCamera, ResolvedContent, ResolvedEffect, ResolvedGlyphAnim,
    ResolvedMask, ResolvedNode, ResolvedScene, ResolvedTransform, Scene, TargetRect, TransformSpec,
};
use crate::time::{MarkerTable, TimeError, TimeSpec};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum ExpandError {
    #[error("marker `{marker}` error: {err}")]
    Marker { marker: String, err: TimeError },
    #[error("unknown def `{def}` at {pointer}")]
    UnknownDef { def: String, pointer: String },
    #[error("cyclic def reference `{def}` at {pointer}")]
    CyclicDef { def: String, pointer: String },
    #[error("repeat node at {pointer} needs either `def` or `template`")]
    RepeatMissingTemplate { pointer: String },
    #[error("repeat node at {pointer} needs either `count` or non-empty `items`")]
    RepeatMissingItems { pointer: String },
    #[error("template substitution error at {pointer}: {message}")]
    TemplateError { pointer: String, message: String },
    #[error("time error at {pointer}: {err}")]
    Time { pointer: String, err: TimeError },
}

pub fn resolve_scene(scene: &Scene) -> Result<ResolvedScene, ExpandError> {
    let markers = MarkerTable::resolve_all(&scene.markers)
        .map_err(|(marker, err)| ExpandError::Marker { marker, err })?;

    let camera = match &scene.camera {
        Some(c) => Some(resolve_camera(c, scene, &markers)?),
        None => None,
    };

    let mut audio = Vec::with_capacity(scene.audio.len());
    for (idx, tr) in scene.audio.iter().enumerate() {
        audio.push(resolve_audio(tr, idx, &markers, scene.canvas.duration)?);
    }

    let mut ctx = ExpandCtx {
        scene,
        markers: &markers,
        camera_zoom: camera.as_ref().and_then(|c| c.zoom.clone()),
        auto_counter: 0,
        used_ids: HashSet::new(),
        requires_gpu: false,
    };

    let mut nodes = Vec::new();
    for (idx, node) in scene.nodes.iter().enumerate() {
        let ptr = format!("/nodes/{idx}");
        let mut def_stack = HashSet::new();
        ctx.expand_node(
            node,
            &ptr,
            0.0,
            scene.canvas.duration,
            0.0,
            0.0,
            &mut def_stack,
            &mut nodes,
        )?;
    }

    Ok(ResolvedScene {
        version: scene.version.clone(),
        meta: scene.meta.clone(),
        canvas: scene.canvas.clone(),
        markers: markers.values().clone(),
        camera,
        audio,
        nodes,
        requires_gpu: ctx.requires_gpu,
    })
}

fn resolve_target_rect(
    target: &TargetRect,
    scene: &Scene,
    pointer: &str,
) -> Result<[f64; 4], ExpandError> {
    match target {
        TargetRect::Box(b) => Ok(*b),
        TargetRect::Named(name) => {
            if matches!(name.as_str(), "full" | "canvas") {
                return Ok([0.0, 0.0, scene.canvas.width as f64, scene.canvas.height as f64]);
            }
            scene.targets.get(name).copied().ok_or_else(|| {
                ExpandError::TemplateError {
                    pointer: pointer.to_string(),
                    message: format!("unknown target `{name}`; define it in `targets` or `targets_file`"),
                }
            })
        }
    }
}

fn resolve_camera(
    cam: &CameraSpec,
    scene: &Scene,
    markers: &MarkerTable,
) -> Result<ResolvedCamera, ExpandError> {
    let mut effects = Vec::with_capacity(cam.effects.len());
    for (i, eff) in cam.effects.iter().enumerate() {
        effects.push(resolve_effect(
            eff,
            markers,
            0.0,
            &format!("/camera/effects/{i}"),
        )?);
    }

    let (frame_pan, frame_zoom) = if let Some(frames) = &cam.frame {
        if !frames.is_empty() {
            let cw = scene.canvas.width.max(1) as f64;
            let ch = scene.canvas.height.max(1) as f64;
            let mut pan_keys = Vec::with_capacity(frames.len());
            let mut zoom_keys = Vec::with_capacity(frames.len());
            for (idx, fk) in frames.iter().enumerate() {
                let ptr = format!("/camera/frame/{idx}");
                let t = markers.eval(&fk.t).map_err(|err| ExpandError::Time {
                    pointer: format!("{ptr}/t"),
                    err,
                })?;
                let [x, y, w, h] = resolve_target_rect(&fk.target, scene, &format!("{ptr}/target"))?;
                let pad = fk.padding.unwrap_or(80.0);
                let [it, ir, ib, il] = fk.inset.unwrap_or([0.0, 0.0, 0.0, 0.0]);
                let avail_w = (cw - il - ir).max(64.0);
                let avail_h = (ch - it - ib).max(64.0);
                let max_z = fk.max_zoom.unwrap_or(6.0);
                let zx = avail_w / (w.max(1.0) + 2.0 * pad);
                let zy = avail_h / (h.max(1.0) + 2.0 * pad);
                let z = zx.min(zy).clamp(0.2, max_z);
                let view_cx = il + avail_w * 0.5;
                let view_cy = it + avail_h * 0.5;
                let px = (x + w * 0.5) - cw * 0.5 - (view_cx - cw * 0.5) / z;
                let py = (y + h * 0.5) - ch * 0.5 - (view_cy - ch * 0.5) / z;
                let ease = fk
                    .ease
                    .clone()
                    .unwrap_or(Ease::Named(NamedEase::HeavySettle));
                pan_keys.push(ResolvedKeyframe {
                    t,
                    v: [px, py],
                    ease: ease.clone(),
                });
                zoom_keys.push(ResolvedKeyframe { t, v: z, ease });
            }
            let pan = if pan_keys.len() == 1 {
                ResolvedAnim::Static(pan_keys[0].v)
            } else {
                ResolvedAnim::Keys(pan_keys)
            };
            let zoom = if zoom_keys.len() == 1 {
                ResolvedAnim::Static(zoom_keys[0].v)
            } else {
                ResolvedAnim::Keys(zoom_keys)
            };
            (Some(pan), Some(zoom))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    Ok(ResolvedCamera {
        pan: match &cam.pan {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/pan".to_string(),
                err,
            })?),
            None => frame_pan,
        },
        zoom: match &cam.zoom {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/zoom".to_string(),
                err,
            })?),
            None => frame_zoom,
        },
        rotation: match &cam.rotation {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/rotation".to_string(),
                err,
            })?),
            None => None,
        },
        drift: cam.drift,
        shake: match &cam.shake {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/shake".to_string(),
                err,
            })?),
            None => None,
        },
        seed: cam.seed,
        haze: cam.haze.clone(),
        haze_amount: cam.haze_amount,
        focus: match &cam.focus {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/focus".to_string(),
                err,
            })?),
            None => None,
        },
        aperture: match &cam.aperture {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/aperture".to_string(),
                err,
            })?),
            None => None,
        },
        effects,
    })
}

fn resolve_audio(
    tr: &AudioTrack,
    idx: usize,
    markers: &MarkerTable,
    canvas_dur: f64,
) -> Result<ResolvedAudioTrack, ExpandError> {
    let ptr = format!("/audio/{idx}");
    let time_in = match &tr.time_in {
        Some(spec) => markers.eval(spec).map_err(|err| ExpandError::Time {
            pointer: format!("{ptr}/in"),
            err,
        })?,
        None => 0.0,
    };
    let duration = match &tr.time_out {
        Some(spec) => {
            let t_out = markers.eval(spec).map_err(|err| ExpandError::Time {
                pointer: format!("{ptr}/out"),
                err,
            })?;
            Some((t_out - time_in).max(0.0))
        }
        None => Some((canvas_dur - time_in).max(0.0)),
    };
    let volume = match &tr.volume {
        Some(a) => a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
            pointer: format!("{ptr}/volume"),
            err,
        })?,
        None => ResolvedAnim::Static(1.0),
    };
    Ok(ResolvedAudioTrack {
        id: tr.id.clone().unwrap_or_else(|| format!("audio_{idx}")),
        src: tr.src.clone(),
        time_in,
        duration,
        trim_in: tr.trim_in,
        volume,
        fade_in: tr.fade_in,
        fade_out: tr.fade_out,
        rate: tr.rate,
    })
}

struct ExpandCtx<'a> {
    scene: &'a Scene,
    markers: &'a MarkerTable,
    camera_zoom: Option<ResolvedAnim<f64>>,
    auto_counter: usize,
    used_ids: HashSet<String>,
    requires_gpu: bool,
}

impl<'a> ExpandCtx<'a> {
    fn next_id(&mut self, requested: Option<&str>, prefix: &str) -> String {
        if let Some(id) = requested {
            if self.used_ids.insert(id.to_string()) {
                return id.to_string();
            }
            let mut n = 2;
            loop {
                let candidate = format!("{id}_{n}");
                if self.used_ids.insert(candidate.clone()) {
                    return candidate;
                }
                n += 1;
            }
        }
        loop {
            self.auto_counter += 1;
            let candidate = format!("{prefix}_{}", self.auto_counter);
            if self.used_ids.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_node(
        &mut self,
        node: &Node,
        pointer: &str,
        parent_in: f64,
        parent_out: f64,
        parent_offset: f64,
        time_offset: f64,
        def_stack: &mut HashSet<String>,
        out: &mut Vec<ResolvedNode>,
    ) -> Result<(), ExpandError> {
        match &node.content {
            NodeContent::Use {
                def,
                vars,
                time_offset: extra_offset,
            } => {
                if !def_stack.insert(def.clone()) {
                    return Err(ExpandError::CyclicDef {
                        def: def.clone(),
                        pointer: pointer.to_string(),
                    });
                }
                let template = self
                    .scene
                    .defs
                    .get(def)
                    .ok_or_else(|| ExpandError::UnknownDef {
                        def: def.clone(),
                        pointer: pointer.to_string(),
                    })?;
                let substituted = substitute_node(template, vars, pointer)?;
                let merged = merge_use_overrides(substituted, node);
                let shift = time_offset + extra_offset.unwrap_or(0.0);
                self.expand_node(
                    &merged,
                    pointer,
                    parent_in,
                    parent_out,
                    parent_offset,
                    shift,
                    def_stack,
                    out,
                )?;
                def_stack.remove(def);
                return Ok(());
            }
            NodeContent::Repeat {
                def,
                template,
                count,
                items,
                stagger,
            } => {
                let base_template = if let Some(def_name) = def {
                    if !def_stack.insert(def_name.clone()) {
                        return Err(ExpandError::CyclicDef {
                            def: def_name.clone(),
                            pointer: pointer.to_string(),
                        });
                    }
                    self.scene
                        .defs
                        .get(def_name)
                        .ok_or_else(|| ExpandError::UnknownDef {
                            def: def_name.clone(),
                            pointer: pointer.to_string(),
                        })?
                        .clone()
                } else if let Some(t) = template {
                    t.clone()
                } else {
                    return Err(ExpandError::RepeatMissingTemplate {
                        pointer: pointer.to_string(),
                    });
                };

                let total = if !items.is_empty() {
                    items.len()
                } else if let Some(c) = count {
                    *c
                } else {
                    return Err(ExpandError::RepeatMissingItems {
                        pointer: pointer.to_string(),
                    });
                };

                for idx in 0..total {
                    let mut vars = BTreeMap::new();
                    vars.insert("i".to_string(), Value::from(idx));
                    vars.insert("index".to_string(), Value::from(idx));
                    vars.insert("count".to_string(), Value::from(total));
                    if let Some(item) = items.get(idx) {
                        vars.insert("item".to_string(), item.clone());
                        if let Some(obj) = item.as_object() {
                            for (k, v) in obj {
                                vars.insert(format!("item.{k}"), v.clone());
                            }
                        }
                    }
                    let mut inst = substitute_node(&base_template, &vars, pointer)?;
                    if let Some(base_id) = &node.id {
                        inst.id = Some(format!("{base_id}_{idx}"));
                    } else if let Some(tpl_id) = &inst.id {
                        inst.id = Some(format!("{tpl_id}_{idx}"));
                    }
                    if inst.time_in.is_none() {
                        inst.time_in = Some(
                            node.time_in
                                .clone()
                                .unwrap_or_else(|| TimeSpec::Expr("@in".to_string())),
                        );
                    }
                    if inst.time_out.is_none() {
                        inst.time_out = node.time_out.clone();
                    }
                    let shift = time_offset + (*stagger) * (idx as f64);
                    let child_ptr = format!("{pointer}[{idx}]");
                    self.expand_node(
                        &inst,
                        &child_ptr,
                        parent_in,
                        parent_out,
                        parent_offset,
                        shift,
                        def_stack,
                        out,
                    )?;
                }

                if let Some(def_name) = def {
                    def_stack.remove(def_name);
                }
                return Ok(());
            }
            _ => {}
        }

        let parent_markers = self
            .markers
            .with_local_markers(parent_in - parent_offset, parent_out - parent_offset);
        let time_in = match &node.time_in {
            Some(spec) => parent_markers
                .eval_shifted(spec, time_offset)
                .map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/in"),
                    err,
                })?,
            None => parent_in + (time_offset - parent_offset),
        };
        let time_out = match &node.time_out {
            Some(spec) => parent_markers
                .eval_shifted(spec, time_offset)
                .map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/out"),
                    err,
                })?,
            None => parent_out,
        };
        let local = self
            .markers
            .with_local_markers(time_in - time_offset, time_out - time_offset);
        let local = &local;

        let opacity = match &node.opacity {
            Some(anim) => anim
                .resolve(local, time_offset)
                .map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/opacity"),
                    err,
                })?,
            None => ResolvedAnim::Static(1.0),
        };

        let transform = match &node.transform {
            Some(t) => Some(resolve_transform(t, local, time_offset, pointer)?),
            None => None,
        };

        let mut effects = Vec::with_capacity(node.effects.len());
        for (i, eff) in node.effects.iter().enumerate() {
            effects.push(resolve_effect(
                eff,
                local,
                time_offset,
                &format!("{pointer}/effects/{i}"),
            )?);
        }

        let mask = match &node.mask {
            Some(m) => {
                let mut mask_nodes = Vec::new();
                self.expand_node(
                    &m.node,
                    &format!("{pointer}/mask/node"),
                    time_in,
                    time_out,
                    time_offset,
                    time_offset,
                    def_stack,
                    &mut mask_nodes,
                )?;
                mask_nodes.into_iter().next().map(|resolved_matte| ResolvedMask {
                    mode: m.mode,
                    node: Box::new(resolved_matte),
                })
            }
            None => None,
        };

        let prefix = match &node.content {
            NodeContent::Group { .. } => "group",
            NodeContent::Rect { .. } => "rect",
            NodeContent::Ellipse { .. } => "ellipse",
            NodeContent::Path { .. } => "path",
            NodeContent::Text { .. } => "text",
            NodeContent::Image { .. } => "image",
            NodeContent::Video { .. } => "video",
            NodeContent::Pointer { .. } => "pointer",
            NodeContent::Spotlight { .. } => "spotlight",
            NodeContent::UiStates { .. } => "ui_states",
            NodeContent::Svg { .. } => "svg",
            NodeContent::Code { .. } => "code",
            NodeContent::Qr { .. } => "qr",
            NodeContent::Gpu { .. } => "gpu",
            NodeContent::Use { .. } | NodeContent::Repeat { .. } => unreachable!(),
        };
        let id = self.next_id(node.id.as_deref(), prefix);

        let content = match &node.content {
            NodeContent::Group {
                layout,
                fill,
                stroke,
                radius,
                glass,
                clip,
                children,
            } => {
                if glass.is_some() {
                    self.requires_gpu = true;
                }
                let mut resolved_children = Vec::new();
                for (i, child) in children.iter().enumerate() {
                    let cptr = format!("{pointer}/children/{i}");
                    self.expand_node(
                        child,
                        &cptr,
                        time_in,
                        time_out,
                        time_offset,
                        time_offset,
                        def_stack,
                        &mut resolved_children,
                    )?;
                }
                ResolvedContent::Group {
                    layout: layout.clone(),
                    fill: fill.clone(),
                    stroke: stroke.clone(),
                    radius: *radius,
                    glass: glass.clone(),
                    clip: *clip,
                    children: resolved_children,
                }
            }
            NodeContent::Rect {
                fill,
                stroke,
                radius,
            } => ResolvedContent::Rect {
                fill: fill.clone(),
                stroke: stroke.clone(),
                radius: *radius,
            },
            NodeContent::Ellipse { fill, stroke } => ResolvedContent::Ellipse {
                fill: fill.clone(),
                stroke: stroke.clone(),
            },
            NodeContent::Path {
                d,
                fill,
                stroke,
                trim_start,
                trim_end,
                cap,
                join,
            } => ResolvedContent::Path {
                d: d.clone(),
                fill: fill.clone(),
                stroke: stroke.clone(),
                trim_start: match trim_start {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/trim_start"),
                            err,
                        }
                    })?),
                    None => None,
                },
                trim_end: match trim_end {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/trim_end"),
                            err,
                        }
                    })?),
                    None => None,
                },
                cap: cap.clone(),
                join: join.clone(),
            },
            NodeContent::Text {
                text,
                font,
                size,
                weight,
                color,
                align,
                line_height,
                tracking,
                em_color,
                em_font,
                glyphs,
                reveal,
                on_path,
                path_offset,
                number,
                decimals,
                prefix,
                suffix,
                scramble,
                skim,
            } => ResolvedContent::Text {
                text: text.clone(),
                font: font.clone(),
                size: *size,
                weight: match weight {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/weight"),
                            err,
                        }
                    })?),
                    None => None,
                },
                color: color.clone(),
                align: *align,
                line_height: line_height.unwrap_or(1.2),
                tracking: match tracking {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/tracking"),
                            err,
                        }
                    })?),
                    None => None,
                },
                em_color: em_color.clone(),
                em_font: em_font.clone(),
                glyphs: match glyphs {
                    Some(g) => Some(resolve_glyphs(g, local, time_offset, pointer)?),
                    None => None,
                },
                reveal: match reveal {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/reveal"),
                            err,
                        }
                    })?),
                    None => None,
                },
                on_path: on_path.clone(),
                path_offset: match path_offset {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/path_offset"),
                            err,
                        }
                    })?),
                    None => None,
                },
                number: match number {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/number"),
                            err,
                        }
                    })?),
                    None => None,
                },
                decimals: *decimals,
                prefix: prefix.clone(),
                suffix: suffix.clone(),
                scramble: match scramble {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/scramble"),
                            err,
                        }
                    })?),
                    None => None,
                },
                skim: *skim,
            },
            NodeContent::Image { src, fit } => ResolvedContent::Image {
                src: src.clone(),
                fit: *fit,
            },
            NodeContent::Video {
                src,
                fit,
                trim_in,
                speed,
                loop_video,
                time,
            } => ResolvedContent::Video {
                src: src.clone(),
                fit: *fit,
                trim_in: *trim_in,
                speed: *speed,
                loop_video: *loop_video,
                time: match time {
                    Some(a) => Some(a.resolve(local, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/time"),
                            err,
                        }
                    })?),
                    None => None,
                },
            },
            NodeContent::Pointer {
                style,
                size,
                fill,
                stroke,
                position,
                waypoints,
                clicks,
                drags,
                constant_screen_size,
            } => {
                let pos_anim: ResolvedAnim<[f64; 2]> = if !waypoints.is_empty() {
                    let mut ks = Vec::with_capacity(waypoints.len());
                    for (wi, wp) in waypoints.iter().enumerate() {
                        let wptr = format!("{pointer}/waypoints/{wi}");
                        let t = local.eval_shifted(&wp.t, time_offset).map_err(|err| {
                            ExpandError::Time {
                                pointer: format!("{wptr}/t"),
                                err,
                            }
                        })?;
                        let base_xy = if let Some(tname) = &wp.target {
                            let [x, y, w, h] = resolve_target_rect(
                                &TargetRect::Named(tname.clone()),
                                self.scene,
                                &format!("{wptr}/target"),
                            )?;
                            [x + w * 0.5, y + h * 0.5]
                        } else {
                            wp.pos.unwrap_or([0.0, 0.0])
                        };
                        let off = wp.offset.unwrap_or([0.0, 0.0]);
                        ks.push(ResolvedKeyframe {
                            t,
                            v: [base_xy[0] + off[0], base_xy[1] + off[1]],
                            ease: wp.ease.clone().unwrap_or(Ease::Named(NamedEase::Snappy)),
                        });
                    }
                    if ks.len() == 1 {
                        ResolvedAnim::Static(ks[0].v)
                    } else {
                        ResolvedAnim::Keys(ks)
                    }
                } else if let Some(p) = position {
                    p.resolve(local, time_offset).map_err(|err| ExpandError::Time {
                        pointer: format!("{pointer}/position"),
                        err,
                    })?
                } else {
                    ResolvedAnim::Static([0.0, 0.0])
                };

                let mut click_times: Vec<(f64, String, f64, f64)> = Vec::new();
                for (ci, cl) in clicks.iter().enumerate() {
                    let ct = local.eval_shifted(&cl.t, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/clicks/{ci}/t"),
                            err,
                        }
                    })?;
                    click_times.push((
                        ct,
                        cl.ring_color
                            .clone()
                            .unwrap_or_else(|| "#2F6FE0".to_string()),
                        cl.ring_radius.unwrap_or(size * 1.4),
                        cl.duration.unwrap_or(0.42),
                    ));
                }

                let mut drag_ranges: Vec<(f64, f64)> = Vec::new();
                for (di, dr) in drags.iter().enumerate() {
                    let t0 = local.eval_shifted(&dr.from, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/drags/{di}/from"),
                            err,
                        }
                    })?;
                    let t1 = local.eval_shifted(&dr.to, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/drags/{di}/to"),
                            err,
                        }
                    })?;
                    if t1 > t0 {
                        drag_ranges.push((t0, t1));
                    }
                }

                let mut scale_keys: Vec<ResolvedKeyframe<[f64; 2]>> = Vec::new();
                let mut sample_ts: Vec<f64> = vec![time_in, time_out];
                if *constant_screen_size {
                    if let Some(ResolvedAnim::Keys(zks)) = &self.camera_zoom {
                        let step = 1.0 / self.scene.canvas.fps.clamp(1.0, 120.0);
                        for pair in zks.windows(2) {
                            let t0 = pair[0].t.clamp(time_in, time_out);
                            let t1 = pair[1].t.clamp(time_in, time_out);
                            if t1 <= t0 {
                                continue;
                            }
                            sample_ts.push(t0);
                            if matches!(pair[0].ease, Ease::Named(NamedEase::Hold)) {
                                if t1 - t0 > 0.002 {
                                    sample_ts.push((t1 - 0.001).max(t0));
                                }
                            } else if (pair[1].v - pair[0].v).abs() > 1e-4 {
                                let n = ((t1 - t0) / step).ceil().max(2.0) as usize;
                                for i in 1..n {
                                    sample_ts.push(t0 + (t1 - t0) * (i as f64 / n as f64));
                                }
                            }
                            sample_ts.push(t1);
                        }
                    }
                }
                for &(ct, _, _, _) in &click_times {
                    sample_ts.push((ct - 0.04).max(time_in));
                    sample_ts.push(ct);
                    sample_ts.push((ct + 0.09).min(time_out));
                    sample_ts.push((ct + 0.18).min(time_out));
                }
                for &(dt0, dt1) in &drag_ranges {
                    sample_ts.push((dt0 - 0.04).max(time_in));
                    sample_ts.push(dt0.clamp(time_in, time_out));
                    sample_ts.push(dt1.clamp(time_in, time_out));
                    sample_ts.push((dt1 + 0.08).min(time_out));
                }
                sample_ts.sort_by(|a, b| a.total_cmp(b));
                sample_ts.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
                for t in sample_ts {
                    let inv_z = if *constant_screen_size {
                        self.camera_zoom
                            .as_ref()
                            .map(|z| 1.0 / z.eval(t).max(0.2))
                            .unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    let mut press = 1.0;
                    for &(ct, _, _, _) in &click_times {
                        let dt = t - ct;
                        if (-0.01..=0.07).contains(&dt) {
                            press = 0.84;
                        }
                    }
                    for &(dt0, dt1) in &drag_ranges {
                        if t >= dt0 - 1e-4 && t <= dt1 + 1e-4 {
                            press = 0.84;
                        }
                    }
                    let s = inv_z * press;
                    scale_keys.push(ResolvedKeyframe {
                        t,
                        v: [s, s],
                        ease: Ease::Named(NamedEase::Linear),
                    });
                }

                let mut children: Vec<ResolvedNode> = Vec::new();
                for (ci, (ct, rcol, rrad, rdur)) in click_times.into_iter().enumerate() {
                    let [cx, cy] = pos_anim.eval(ct);
                    let inv_z = if *constant_screen_size {
                        self.camera_zoom
                            .as_ref()
                            .map(|z| 1.0 / z.eval(ct).max(0.2))
                            .unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    let diam = rrad * 2.0 * inv_z;
                    let ring_id = self.next_id(Some(&format!("{id}_ring_{ci}")), "ring");
                    children.push(ResolvedNode {
                        id: ring_id,
                        pointer: format!("{pointer}/clicks/{ci}"),
                        time_in: ct,
                        time_out: (ct + rdur).min(time_out),
                        box_spec: BoxSpec {
                            x: Some(cx - diam * 0.5),
                            y: Some(cy - diam * 0.5),
                            width: Some(diam),
                            height: Some(diam),
                            flex_grow: None,
                            align_self: None,
                        },
                        opacity: ResolvedAnim::Keys(vec![
                            ResolvedKeyframe {
                                t: ct,
                                v: 0.9,
                                ease: Ease::Named(NamedEase::OutCubic),
                            },
                            ResolvedKeyframe {
                                t: ct + rdur,
                                v: 0.0,
                                ease: Ease::Named(NamedEase::Linear),
                            },
                        ]),
                        transform: Some(ResolvedTransform {
                            translate: None,
                            scale: Some(ResolvedAnim::Keys(vec![
                                ResolvedKeyframe {
                                    t: ct,
                                    v: [0.18, 0.18],
                                    ease: Ease::Named(NamedEase::OutCubic),
                                },
                                ResolvedKeyframe {
                                    t: ct + rdur,
                                    v: [1.0, 1.0],
                                    ease: Ease::Named(NamedEase::Linear),
                                },
                            ])),
                            rotation: None,
                            skew: None,
                            rotate_x: None,
                            rotate_y: None,
                            z: None,
                            perspective: None,
                            anchor: [0.5, 0.5],
                        }),
                        blend: crate::scene::BlendMode::Normal,
                        mask: None,
                        depth: None,
                        hidden: false,
                        synthetic_scale: false,
                        fill_parent: false,
                        effects: Vec::new(),
                        content: ResolvedContent::Ellipse {
                            fill: None,
                            stroke: Some(crate::scene::StrokeSpec {
                                color: rcol,
                                width: (3.0 * inv_z).max(1.5),
                            }),
                        },
                    });
                }

                let s = *size;
                let cursor_content = if style == "dot" {
                    ResolvedContent::Ellipse {
                        fill: Some(crate::scene::FillSpec::Color(fill.clone())),
                        stroke: Some(crate::scene::StrokeSpec {
                            color: stroke.clone(),
                            width: 2.5,
                        }),
                    }
                } else {
                    let k = s / 28.0;
                    let d = format!(
                        "M0 0 L0 {:.2} L{:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} Z",
                        24.0 * k,
                        6.0 * k,
                        18.5 * k,
                        10.2 * k,
                        27.0 * k,
                        13.8 * k,
                        25.2 * k,
                        9.8 * k,
                        16.8 * k,
                        17.5 * k,
                        16.8 * k
                    );
                    ResolvedContent::Path {
                        d,
                        fill: Some(fill.clone()),
                        stroke: Some(crate::scene::StrokeSpec {
                            color: stroke.clone(),
                            width: (2.2 * k).max(1.5),
                        }),
                        trim_start: None,
                        trim_end: None,
                        cap: Some("round".to_string()),
                        join: Some("round".to_string()),
                    }
                };
                let anchor = if style == "dot" { [0.5, 0.5] } else { [0.0, 0.0] };
                let bx = if style == "dot" { -s * 0.5 } else { 0.0 };
                let by = if style == "dot" { -s * 0.5 } else { 0.0 };

                let glyph_id = self.next_id(Some(&format!("{id}_glyph")), "glyph");
                children.push(ResolvedNode {
                    id: glyph_id,
                    pointer: format!("{pointer}/style"),
                    time_in,
                    time_out,
                    box_spec: BoxSpec {
                        x: Some(bx),
                        y: Some(by),
                        width: Some(s),
                        height: Some(s),
                        flex_grow: None,
                        align_self: None,
                    },
                    opacity: ResolvedAnim::Static(1.0),
                    transform: Some(ResolvedTransform {
                        translate: Some(pos_anim),
                        scale: if scale_keys.len() >= 2 {
                            Some(ResolvedAnim::Keys(scale_keys))
                        } else {
                            None
                        },
                        rotation: None,
                        skew: None,
                        rotate_x: None,
                        rotate_y: None,
                        z: None,
                        perspective: None,
                        anchor,
                    }),
                    blend: crate::scene::BlendMode::Normal,
                    mask: None,
                    depth: None,
                    hidden: false,
                    synthetic_scale: true,
                    fill_parent: false,
                    effects: vec![ResolvedEffect::DropShadow {
                        color: "#000000".to_string(),
                        offset: [0.0, 3.0],
                        opacity: 0.38,
                        radius: 6.0,
                    }],
                    content: cursor_content,
                });

                ResolvedContent::Group {
                    layout: None,
                    fill: None,
                    stroke: None,
                    radius: None,
                    glass: None,
                    clip: false,
                    children,
                }
            }
            NodeContent::Spotlight {
                target,
                frames,
                dim,
                radius,
                feather,
                padding,
            } => {
                self.requires_gpu = true;
                let (r, g, b, alpha) = parse_hex_rgba(dim);
                let rad = radius.max(0.0);
                let feath = feather.max(0.5);
                let mut params: BTreeMap<String, Value> = BTreeMap::new();
                params.insert("motion_blur".to_string(), Value::Bool(false));
                let code = format!(
                    "float4 shade(float2 pos, float2 px) {{ float2 b0 = float2(param(0), param(1)); float2 bs = max(float2(param(2), param(3)), float2(1.0, 1.0)); float2 q = abs(pos - (b0 + bs * 0.5)) - bs * 0.5 + float2({rad:.3}, {rad:.3}); float sd = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - {rad:.3}; float a = smoothstep(0.0, {feath:.3}, sd) * {alpha:.4}; return float4(srgb({r:.6}, {g:.6}, {b:.6}), a); }}"
                );
                params.insert("code".to_string(), Value::String(code));

                if !frames.is_empty() {
                    let mut u0 = Vec::new();
                    let mut u1 = Vec::new();
                    let mut u2 = Vec::new();
                    let mut u3 = Vec::new();
                    for (fi, fk) in frames.iter().enumerate() {
                        let fptr = format!("{pointer}/frames/{fi}");
                        let t = local.eval_shifted(&fk.t, time_offset).map_err(|err| {
                            ExpandError::Time {
                                pointer: format!("{fptr}/t"),
                                err,
                            }
                        })?;
                        let [x, y, w, h] = resolve_target_rect(
                            &fk.target,
                            self.scene,
                            &format!("{fptr}/target"),
                        )?;
                        let pad = fk.padding.unwrap_or(*padding);
                        let ease_v = ease_to_json(
                            fk.ease.as_ref().unwrap_or(&Ease::Named(NamedEase::HeavySettle)),
                        );
                        u0.push(serde_json::json!({ "t": t, "v": [x - pad], "ease": ease_v }));
                        u1.push(serde_json::json!({ "t": t, "v": [y - pad], "ease": ease_v }));
                        u2.push(serde_json::json!({ "t": t, "v": [w + 2.0 * pad], "ease": ease_v }));
                        u3.push(serde_json::json!({ "t": t, "v": [h + 2.0 * pad], "ease": ease_v }));
                    }
                    params.insert("u0".to_string(), serde_json::json!({ "keys": u0 }));
                    params.insert("u1".to_string(), serde_json::json!({ "keys": u1 }));
                    params.insert("u2".to_string(), serde_json::json!({ "keys": u2 }));
                    params.insert("u3".to_string(), serde_json::json!({ "keys": u3 }));
                } else if let Some(tgt) = target {
                    let [x, y, w, h] =
                        resolve_target_rect(tgt, self.scene, &format!("{pointer}/target"))?;
                    params.insert("u0".to_string(), serde_json::json!(x - *padding));
                    params.insert("u1".to_string(), serde_json::json!(y - *padding));
                    params.insert("u2".to_string(), serde_json::json!(w + 2.0 * *padding));
                    params.insert("u3".to_string(), serde_json::json!(h + 2.0 * *padding));
                } else {
                    params.insert("u0".to_string(), serde_json::json!(0.0));
                    params.insert("u1".to_string(), serde_json::json!(0.0));
                    params.insert(
                        "u2".to_string(),
                        serde_json::json!(self.scene.canvas.width as f64),
                    );
                    params.insert(
                        "u3".to_string(),
                        serde_json::json!(self.scene.canvas.height as f64),
                    );
                }

                ResolvedContent::Gpu {
                    op: "shader".to_string(),
                    params,
                    inputs: BTreeMap::new(),
                }
            }
            NodeContent::UiStates {
                states,
                fit,
                radius,
            } => {
                let mut resolved_states: Vec<(f64, String, f64)> = Vec::with_capacity(states.len());
                for (si, st) in states.iter().enumerate() {
                    let t = local.eval_shifted(&st.at, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/states/{si}/at"),
                            err,
                        }
                    })?;
                    resolved_states.push((t, st.src.clone(), st.transition.unwrap_or(0.0)));
                }
                resolved_states.sort_by(|a, b| a.0.total_cmp(&b.0));

                let bspec = node.box_spec.clone().unwrap_or_default();
                let explicit_dims = bspec.width.is_some() || bspec.height.is_some();
                let w = bspec.width.unwrap_or(self.scene.canvas.width as f64);
                let h = bspec.height.unwrap_or(self.scene.canvas.height as f64);

                let mut children = Vec::with_capacity(resolved_states.len());
                for (si, (t_start, src, tr)) in resolved_states.iter().enumerate() {
                    let next_t = resolved_states
                        .get(si + 1)
                        .map(|n| n.0 + n.2)
                        .unwrap_or(time_out);
                    let child_in = t_start.max(time_in);
                    let child_out = next_t.min(time_out).max(child_in + 0.001);
                    let opacity = if si > 0 && *tr > 1e-4 {
                        ResolvedAnim::Keys(vec![
                            ResolvedKeyframe {
                                t: child_in,
                                v: 0.0,
                                ease: Ease::Named(NamedEase::OutQuad),
                            },
                            ResolvedKeyframe {
                                t: (child_in + *tr).min(child_out),
                                v: 1.0,
                                ease: Ease::Named(NamedEase::Linear),
                            },
                        ])
                    } else {
                        ResolvedAnim::Static(1.0)
                    };
                    let state_id = self.next_id(Some(&format!("{id}_state_{si}")), "ui_state");
                    children.push(ResolvedNode {
                        id: state_id,
                        pointer: format!("{pointer}/states/{si}"),
                        time_in: child_in,
                        time_out: child_out,
                        box_spec: BoxSpec {
                            x: Some(0.0),
                            y: Some(0.0),
                            width: if explicit_dims { Some(w) } else { None },
                            height: if explicit_dims { Some(h) } else { None },
                            flex_grow: None,
                            align_self: None,
                        },
                        opacity,
                        transform: None,
                        blend: crate::scene::BlendMode::Normal,
                        mask: None,
                        depth: None,
                        hidden: false,
                        synthetic_scale: false,
                        fill_parent: !explicit_dims,
                        effects: Vec::new(),
                        content: ResolvedContent::Image {
                            src: src.clone(),
                            fit: *fit,
                        },
                    });
                }

                ResolvedContent::Group {
                    layout: None,
                    fill: None,
                    stroke: None,
                    radius: *radius,
                    glass: None,
                    clip: radius.is_some(),
                    children,
                }
            }
            NodeContent::Svg { src, fit } => ResolvedContent::Svg {
                src: src.clone(),
                fit: *fit,
            },
            NodeContent::Code {
                code,
                language,
                theme,
                title,
                window,
                background,
                line_numbers,
                highlight,
                highlight_at,
                type_speed,
                at,
                caret,
                font,
                size,
                line_height,
                padding,
                radius,
            } => {
                let res_hl = match highlight_at {
                    Some(ts) => Some(local.eval_shifted(ts, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/highlight_at"),
                            err,
                        }
                    })?),
                    None => None,
                };
                let res_at = match at {
                    Some(ts) => Some(local.eval_shifted(ts, time_offset).map_err(|err| {
                        ExpandError::Time {
                            pointer: format!("{pointer}/at"),
                            err,
                        }
                    })?),
                    None => None,
                };
                ResolvedContent::Code {
                    code: code.clone(),
                    language: language.clone(),
                    theme: theme.clone(),
                    title: title.clone(),
                    window: *window,
                    background: *background,
                    line_numbers: *line_numbers,
                    highlight: highlight.clone(),
                    highlight_at: res_hl,
                    type_speed: *type_speed,
                    at: res_at,
                    caret: *caret,
                    font: font.clone(),
                    size: *size,
                    line_height: *line_height,
                    padding: *padding,
                    radius: *radius,
                }
            }
            NodeContent::Qr {
                value,
                fg,
                bg,
                quiet_zone,
                ecc,
                radius,
            } => {
                let bspec = node.box_spec.clone().unwrap_or_default();
                let w = bspec.width.unwrap_or(240.0);
                let h = bspec.height.unwrap_or(240.0);
                let d = crate::qr::qr_to_svg_path(value, ecc, *quiet_zone, w, h).map_err(|msg| {
                    ExpandError::TemplateError {
                        pointer: pointer.to_string(),
                        message: msg,
                    }
                })?;
                if let Some(bg_color) = bg {
                    let bg_id = self.next_id(Some(&format!("{id}_bg")), "qr_bg");
                    let fg_id = self.next_id(Some(&format!("{id}_modules")), "qr_modules");
                    let bg_child = ResolvedNode {
                        id: bg_id,
                        pointer: format!("{pointer}/bg"),
                        time_in,
                        time_out,
                        box_spec: BoxSpec {
                            x: Some(0.0),
                            y: Some(0.0),
                            width: Some(w),
                            height: Some(h),
                            flex_grow: None,
                            align_self: None,
                        },
                        opacity: ResolvedAnim::Static(1.0),
                        transform: None,
                        blend: crate::scene::BlendMode::Normal,
                        mask: None,
                        depth: None,
                        hidden: false,
                        synthetic_scale: false,
                        fill_parent: bspec.width.is_none() && bspec.height.is_none(),
                        effects: Vec::new(),
                        content: ResolvedContent::Rect {
                            fill: Some(crate::scene::FillSpec::Color(bg_color.clone())),
                            stroke: None,
                            radius: *radius,
                        },
                    };
                    let fg_child = ResolvedNode {
                        id: fg_id,
                        pointer: format!("{pointer}/value"),
                        time_in,
                        time_out,
                        box_spec: BoxSpec {
                            x: Some(0.0),
                            y: Some(0.0),
                            width: Some(w),
                            height: Some(h),
                            flex_grow: None,
                            align_self: None,
                        },
                        opacity: ResolvedAnim::Static(1.0),
                        transform: None,
                        blend: crate::scene::BlendMode::Normal,
                        mask: None,
                        depth: None,
                        hidden: false,
                        synthetic_scale: false,
                        fill_parent: bspec.width.is_none() && bspec.height.is_none(),
                        effects: Vec::new(),
                        content: ResolvedContent::Path {
                            d,
                            fill: Some(fg.clone()),
                            stroke: None,
                            trim_start: None,
                            trim_end: None,
                            cap: None,
                            join: None,
                        },
                    };
                    ResolvedContent::Group {
                        layout: None,
                        fill: None,
                        stroke: None,
                        radius: *radius,
                        glass: None,
                        clip: false,
                        children: vec![bg_child, fg_child],
                    }
                } else {
                    ResolvedContent::Path {
                        d,
                        fill: Some(fg.clone()),
                        stroke: None,
                        trim_start: None,
                        trim_end: None,
                        cap: None,
                        join: None,
                    }
                }
            }
            NodeContent::Gpu { op, params, inputs } => {
                self.requires_gpu = true;
                ResolvedContent::Gpu {
                    op: op.clone(),
                    params: params.clone(),
                    inputs: inputs.clone(),
                }
            }
            NodeContent::Use { .. } | NodeContent::Repeat { .. } => unreachable!(),
        };

        let mut resolved_box = node.box_spec.clone().unwrap_or_default();
        if matches!(node.content, NodeContent::UiStates { .. })
            && resolved_box.width.is_none()
            && resolved_box.height.is_none()
            && resolved_box.flex_grow.is_none()
        {
            resolved_box.width = Some(self.scene.canvas.width as f64);
            resolved_box.height = Some(self.scene.canvas.height as f64);
        } else if matches!(node.content, NodeContent::Qr { .. })
            && resolved_box.width.is_none()
            && resolved_box.height.is_none()
            && resolved_box.flex_grow.is_none()
        {
            resolved_box.width = Some(240.0);
            resolved_box.height = Some(240.0);
        }

        out.push(ResolvedNode {
            id,
            pointer: pointer.to_string(),
            time_in,
            time_out,
            box_spec: resolved_box,
            opacity,
            transform,
            blend: node.blend.unwrap_or_default(),
            mask,
            depth: node.depth,
            hidden: node.hidden,
            synthetic_scale: false,
            fill_parent: false,
            effects,
            content,
        });
        Ok(())
    }
}

fn resolve_transform(
    t: &TransformSpec,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
) -> Result<ResolvedTransform, ExpandError> {
    Ok(ResolvedTransform {
        translate: match &t.translate {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/transform/translate"),
                    err,
                }
            })?),
            None => None,
        },
        scale: match &t.scale {
            Some(a) => {
                let resolved = a.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/transform/scale"),
                    err,
                })?;
                Some(match resolved {
                    ResolvedAnim::Static(s) => ResolvedAnim::Static(s.to_xy()),
                    ResolvedAnim::Keys(ks) => ResolvedAnim::Keys(
                        ks.into_iter()
                            .map(|k| crate::curve::ResolvedKeyframe {
                                t: k.t,
                                v: k.v.to_xy(),
                                ease: k.ease,
                            })
                            .collect(),
                    ),
                })
            }
            None => None,
        },
        rotation: match &t.rotation {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/transform/rotation"),
                    err,
                }
            })?),
            None => None,
        },
        skew: match &t.skew {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/transform/skew"),
                    err,
                }
            })?),
            None => None,
        },
        rotate_x: match &t.rotate_x {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/transform/rotate_x"),
                    err,
                }
            })?),
            None => None,
        },
        rotate_y: match &t.rotate_y {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/transform/rotate_y"),
                    err,
                }
            })?),
            None => None,
        },
        z: match &t.z {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/transform/z"),
                    err,
                }
            })?),
            None => None,
        },
        perspective: t.perspective,
        anchor: t.anchor.unwrap_or([0.5, 0.5]),
    })
}

fn resolve_effect(
    eff: &EffectSpec,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
) -> Result<ResolvedEffect, ExpandError> {
    match eff {
        EffectSpec::Blur { radius } => Ok(ResolvedEffect::Blur {
            radius: radius.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/radius"),
                    err,
                }
            })?,
        }),
        EffectSpec::DropShadow {
            color,
            offset,
            opacity,
            radius,
        } => Ok(ResolvedEffect::DropShadow {
            color: color.clone(),
            offset: *offset,
            opacity: *opacity,
            radius: *radius,
        }),
        EffectSpec::Grain { amount } => Ok(ResolvedEffect::Grain { amount: *amount }),
        EffectSpec::Bloom {
            threshold,
            intensity,
            radius,
        } => Ok(ResolvedEffect::Bloom {
            threshold: *threshold,
            intensity: *intensity,
            radius: *radius,
        }),
        EffectSpec::Vignette { inner, outer } => Ok(ResolvedEffect::Vignette {
            inner: inner.clone(),
            outer: outer.clone(),
        }),
        EffectSpec::Aberration { amount } => Ok(ResolvedEffect::Aberration {
            amount: amount.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/amount"),
                    err,
                }
            })?,
        }),
        EffectSpec::Glow { intensity, radius } => Ok(ResolvedEffect::Glow {
            intensity: *intensity,
            radius: *radius,
        }),
        EffectSpec::FilmLook {
            halation,
            grain,
            grit,
            aberration,
            lift,
            saturation,
            softness,
            vignette,
        } => Ok(ResolvedEffect::FilmLook {
            halation: *halation,
            grain: *grain,
            grit: *grit,
            aberration: *aberration,
            lift: *lift,
            saturation: *saturation,
            softness: *softness,
            vignette: vignette.clone(),
        }),
        EffectSpec::Adjust {
            exposure,
            contrast,
            saturation,
            hue,
            brightness,
            gamma,
        } => Ok(ResolvedEffect::Adjust {
            exposure: resolve_opt_f64(exposure, markers, time_offset, &format!("{pointer}/exposure"))?,
            contrast: resolve_opt_f64(contrast, markers, time_offset, &format!("{pointer}/contrast"))?,
            saturation: resolve_opt_f64(saturation, markers, time_offset, &format!("{pointer}/saturation"))?,
            hue: resolve_opt_f64(hue, markers, time_offset, &format!("{pointer}/hue"))?,
            brightness: resolve_opt_f64(brightness, markers, time_offset, &format!("{pointer}/brightness"))?,
            gamma: resolve_opt_f64(gamma, markers, time_offset, &format!("{pointer}/gamma"))?,
        }),
        EffectSpec::Lut { src, amount, space } => Ok(ResolvedEffect::Lut {
            src: src.clone(),
            amount: *amount,
            space: space.clone(),
        }),
        EffectSpec::Halftone {
            cell,
            angle,
            color,
            tone,
        } => Ok(ResolvedEffect::Halftone {
            cell: *cell,
            angle: *angle,
            color: color.clone(),
            tone: *tone,
        }),
        EffectSpec::Engrave {
            spacing,
            backdrop,
            ink,
            paper,
        } => Ok(ResolvedEffect::Engrave {
            spacing: *spacing,
            backdrop: *backdrop,
            ink: ink.clone(),
            paper: paper.clone(),
        }),
        EffectSpec::Crt { phosphor } => Ok(ResolvedEffect::Crt {
            phosphor: *phosphor,
        }),
        EffectSpec::Glitch {
            amount,
            roll,
            tracking,
        } => Ok(ResolvedEffect::Glitch {
            amount: amount.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/amount"),
                    err,
                }
            })?,
            roll: *roll,
            tracking: *tracking,
        }),
    }
}

fn resolve_opt_f64(
    a: &Option<crate::curve::Anim<f64>>,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
) -> Result<Option<ResolvedAnim<f64>>, ExpandError> {
    match a {
        Some(v) => Ok(Some(v.resolve(markers, time_offset).map_err(|err| {
            ExpandError::Time {
                pointer: pointer.to_string(),
                err,
            }
        })?)),
        None => Ok(None),
    }
}

fn resolve_glyphs(
    g: &GlyphAnimSpec,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
) -> Result<ResolvedGlyphAnim, ExpandError> {
    Ok(ResolvedGlyphAnim {
        stagger: g.stagger,
        order: g.order.clone().unwrap_or_else(|| "forward".to_string()),
        offset: match &g.offset {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/glyphs/offset"),
                    err,
                }
            })?),
            None => None,
        },
        opacity: match &g.opacity {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/glyphs/opacity"),
                    err,
                }
            })?),
            None => None,
        },
        rotation: match &g.rotation {
            Some(a) => Some(a.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/glyphs/rotation"),
                    err,
                }
            })?),
            None => None,
        },
    })
}

fn merge_use_overrides(mut base: Node, use_node: &Node) -> Node {
    if use_node.id.is_some() {
        base.id = use_node.id.clone();
    }
    if use_node.time_in.is_some() {
        base.time_in = use_node.time_in.clone();
    }
    if use_node.time_out.is_some() {
        base.time_out = use_node.time_out.clone();
    }
    if let Some(override_box) = &use_node.box_spec {
        let mut b = base.box_spec.unwrap_or_default();
        b = merge_box(b, override_box);
        base.box_spec = Some(b);
    }
    if use_node.opacity.is_some() {
        base.opacity = use_node.opacity.clone();
    }
    if use_node.transform.is_some() {
        base.transform = use_node.transform.clone();
    }
    if use_node.blend.is_some() {
        base.blend = use_node.blend;
    }
    if use_node.mask.is_some() {
        base.mask = use_node.mask.clone();
    }
    if use_node.depth.is_some() {
        base.depth = use_node.depth;
    }
    if use_node.hidden {
        base.hidden = true;
    }
    if !use_node.effects.is_empty() {
        base.effects.extend(use_node.effects.clone());
    }
    base
}

fn merge_box(mut base: BoxSpec, over: &BoxSpec) -> BoxSpec {
    if over.x.is_some() {
        base.x = over.x;
    }
    if over.y.is_some() {
        base.y = over.y;
    }
    if over.width.is_some() {
        base.width = over.width;
    }
    if over.height.is_some() {
        base.height = over.height;
    }
    if over.flex_grow.is_some() {
        base.flex_grow = over.flex_grow;
    }
    if over.align_self.is_some() {
        base.align_self = over.align_self;
    }
    base
}

fn substitute_node(
    template: &Value,
    vars: &BTreeMap<String, Value>,
    pointer: &str,
) -> Result<Node, ExpandError> {
    let mut val = template.clone();
    if !vars.is_empty() {
        substitute_value(&mut val, vars);
    }
    serde_json::from_value(val).map_err(|e| ExpandError::TemplateError {
        pointer: pointer.to_string(),
        message: e.to_string(),
    })
}

pub(crate) fn substitute_value(val: &mut Value, vars: &BTreeMap<String, Value>) {
    match val {
        Value::String(s) => {
            let trimmed = s.trim();
            if let Some(key) = trimmed
                .strip_prefix("{{")
                .and_then(|rest| rest.strip_suffix("}}"))
            {
                let key = key.trim();
                if let Some(rep) = vars.get(key) {
                    *val = rep.clone();
                    return;
                }
            }
            if !s.contains("{{") {
                return;
            }
            let mut out = String::with_capacity(s.len());
            let mut rest = s.as_str();
            while let Some(open) = rest.find("{{") {
                out.push_str(&rest[..open]);
                let after_open = &rest[open + 2..];
                if let Some(close) = after_open.find("}}") {
                    let key = after_open[..close].trim();
                    if let Some(v) = vars.get(key) {
                        match v {
                            Value::String(vs) => out.push_str(vs),
                            other => out.push_str(&other.to_string()),
                        }
                    } else {
                        out.push_str(&rest[open..open + 2 + close + 2]);
                    }
                    rest = &after_open[close + 2..];
                } else {
                    out.push_str(&rest[open..]);
                    rest = "";
                    break;
                }
            }
            out.push_str(rest);
            *s = out;
        }
        Value::Array(arr) => {
            for item in arr {
                substitute_value(item, vars);
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                substitute_value(v, vars);
            }
        }
        _ => {}
    }
}

fn parse_hex_rgba(hex: &str) -> (f64, f64, f64, f64) {
    let s = hex.trim().strip_prefix('#').unwrap_or("");
    match s.len() {
        8 => {
            let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0) as f64 / 255.0;
            let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0) as f64 / 255.0;
            let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0) as f64 / 255.0;
            let a = u8::from_str_radix(&s[6..8], 16).unwrap_or(184) as f64 / 255.0;
            (r, g, b, a)
        }
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0) as f64 / 255.0;
            let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0) as f64 / 255.0;
            let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0) as f64 / 255.0;
            (r, g, b, 0.72)
        }
        _ => (0.043, 0.071, 0.098, 0.72),
    }
}

fn ease_to_json(ease: &Ease) -> Value {
    match ease {
        Ease::Named(n) => match n {
            NamedEase::Whip => serde_json::json!({ "bezier": [0.85, 0.0, 0.15, 1.0] }),
            NamedEase::WhipIn => serde_json::json!({ "bezier": [0.7, 0.0, 0.84, 0.0] }),
            NamedEase::Snappy => serde_json::json!({ "bezier": [0.16, 1.0, 0.3, 1.0] }),
            NamedEase::SnapOvershoot => serde_json::json!({ "bezier": [0.2, 0.8, 0.2, 1.15] }),
            NamedEase::HeavySettle => serde_json::json!({ "bezier": [0.45, 0.0, 0.0, 1.0] }),
            NamedEase::Spring => serde_json::json!({ "spring": [0.72, 2.0] }),
            NamedEase::Hold | NamedEase::OnTwos | NamedEase::OnThrees => serde_json::json!("hold"),
            NamedEase::Linear => serde_json::json!("linear"),
            NamedEase::InQuad => serde_json::json!("in_quad"),
            NamedEase::OutQuad => serde_json::json!("out_quad"),
            NamedEase::InOutQuad => serde_json::json!("in_out_quad"),
            NamedEase::InCubic => serde_json::json!("in_cubic"),
            NamedEase::OutCubic => serde_json::json!("out_cubic"),
            NamedEase::InOutCubic => serde_json::json!("in_out_cubic"),
            NamedEase::InSine => serde_json::json!("in_sine"),
            NamedEase::OutSine => serde_json::json!("out_sine"),
            NamedEase::InOutSine => serde_json::json!("in_out_sine"),
            NamedEase::InExpo => serde_json::json!("in_expo"),
            NamedEase::OutExpo => serde_json::json!("out_expo"),
            NamedEase::InOutExpo => serde_json::json!("in_out_expo"),
            NamedEase::InBack => serde_json::json!("in_back"),
            NamedEase::OutBack => serde_json::json!("out_back"),
            NamedEase::InOutBack => serde_json::json!("in_out_back"),
            NamedEase::OutElastic => serde_json::json!("out_elastic"),
            NamedEase::OutBounce => serde_json::json!("out_bounce"),
        },
        Ease::Bezier { bezier } => serde_json::json!({ "bezier": bezier }),
        Ease::Spring { spring } => serde_json::json!({ "spring": spring }),
        Ease::Steps { .. } => serde_json::json!("hold"),
    }
}
