use crate::curve::ResolvedAnim;
use crate::scene::{
    AudioTrack, BoxSpec, CameraSpec, EffectSpec, GlyphAnimSpec, Node, NodeContent,
    ResolvedAudioTrack, ResolvedCamera, ResolvedContent, ResolvedEffect, ResolvedGlyphAnim,
    ResolvedMask, ResolvedNode, ResolvedScene, ResolvedTransform, Scene, TransformSpec,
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
        Some(c) => Some(resolve_camera(c, &markers)?),
        None => None,
    };

    let mut audio = Vec::with_capacity(scene.audio.len());
    for (idx, tr) in scene.audio.iter().enumerate() {
        audio.push(resolve_audio(tr, idx, &markers, scene.canvas.duration)?);
    }

    let mut ctx = ExpandCtx {
        scene,
        markers: &markers,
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

fn resolve_camera(cam: &CameraSpec, markers: &MarkerTable) -> Result<ResolvedCamera, ExpandError> {
    let mut effects = Vec::with_capacity(cam.effects.len());
    for (i, eff) in cam.effects.iter().enumerate() {
        effects.push(resolve_effect(
            eff,
            markers,
            0.0,
            &format!("/camera/effects/{i}"),
        )?);
    }
    Ok(ResolvedCamera {
        pan: match &cam.pan {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/pan".to_string(),
                err,
            })?),
            None => None,
        },
        zoom: match &cam.zoom {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: "/camera/zoom".to_string(),
                err,
            })?),
            None => None,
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
                self.expand_node(&merged, pointer, parent_in, parent_out, shift, def_stack, out)?;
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
                        &inst, &child_ptr, parent_in, parent_out, shift, def_stack, out,
                    )?;
                }

                if let Some(def_name) = def {
                    def_stack.remove(def_name);
                }
                return Ok(());
            }
            _ => {}
        }

        let parent_markers = self.markers.with_local_markers(parent_in, parent_out);
        let time_in = match &node.time_in {
            Some(spec) => parent_markers
                .eval_shifted(spec, time_offset)
                .map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/in"),
                    err,
                })?,
            None => parent_in,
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
            } => ResolvedContent::Video {
                src: src.clone(),
                fit: *fit,
                trim_in: *trim_in,
                speed: *speed,
                loop_video: *loop_video,
            },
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
                    let bg_child = ResolvedNode {
                        id: format!("{id}_bg"),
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
                        effects: Vec::new(),
                        content: ResolvedContent::Rect {
                            fill: Some(crate::scene::FillSpec::Color(bg_color.clone())),
                            stroke: None,
                            radius: *radius,
                        },
                    };
                    let fg_child = ResolvedNode {
                        id: format!("{id}_modules"),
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

        out.push(ResolvedNode {
            id,
            pointer: pointer.to_string(),
            time_in,
            time_out,
            box_spec: node.box_spec.clone().unwrap_or_default(),
            opacity,
            transform,
            blend: node.blend.unwrap_or_default(),
            mask,
            depth: node.depth,
            hidden: node.hidden,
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
            let mut out = s.clone();
            for (k, v) in vars {
                let needle = format!("{{{{{k}}}}}");
                if out.contains(&needle) {
                    let rep = match v {
                        Value::String(vs) => vs.clone(),
                        other => other.to_string(),
                    };
                    out = out.replace(&needle, &rep);
                }
            }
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
