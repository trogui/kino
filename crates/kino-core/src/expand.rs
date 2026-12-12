use crate::curve::{Ease, NamedEase, ResolvedAnim, ResolvedKeyframe};
use crate::scene::{
    AudioTrack, BoxSpec, CameraFollowSpec, CameraSpec, CuesSpec, EffectSpec, GlyphAnimSpec,
    ImageFilter, Node, NodeContent, ResolvedAudioTrack, ResolvedCamera, ResolvedContent,
    ResolvedCues, ResolvedEffect, ResolvedGlyphAnim, ResolvedMask, ResolvedNode, ResolvedScene,
    ResolvedShot, ResolvedTransform, Scene, TargetRect, TextAlign, TransformSpec,
};
use crate::sfx::{
    canonical_sfx_name, fnv1a_64, is_atmosphere_preset, mix64,
    sfx_params_duration_and_peak, validate_sfx_params, SfxParams, SfxSpec,
};
use crate::time::{MarkerTable, TimeError, TimeSpec};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    #[error("{message} (at {pointer})")]
    TemplateError { pointer: String, message: String },
    #[error("{err} (at {pointer})")]
    Time { pointer: String, err: TimeError },
}

impl ExpandError {
    pub fn pointer(&self) -> String {
        match self {
            Self::Marker { marker, .. } => format!("/markers/{marker}"),
            Self::UnknownDef { pointer, .. }
            | Self::CyclicDef { pointer, .. }
            | Self::RepeatMissingTemplate { pointer }
            | Self::RepeatMissingItems { pointer }
            | Self::TemplateError { pointer, .. }
            | Self::Time { pointer, .. } => pointer.clone(),
        }
    }

    pub fn fix_hint(&self, scene: &Scene) -> Option<String> {
        let list = |label: &str, names: Vec<&String>| {
            if names.is_empty() {
                format!("the scene defines no {label}")
            } else {
                let names: Vec<&str> = names.into_iter().map(String::as_str).collect();
                format!("defined {label}: {}", names.join(", "))
            }
        };
        match self {
            Self::Marker { err: TimeError::InvalidExpr(_), .. }
            | Self::Time { err: TimeError::InvalidExpr(_), .. } => Some(
                "Use seconds (`1.5`, `\"1.5s\"`) or a marker plus an offset (`\"@intro + 0.2s\"`).".to_string(),
            ),
            Self::Marker { err: TimeError::CyclicMarker(_), .. }
            | Self::Time { err: TimeError::CyclicMarker(_), .. } => {
                Some("Anchor one marker in the cycle to a plain time.".to_string())
            }
            Self::Marker { .. } | Self::Time { .. } => Some(list("markers", scene.markers.keys().collect())),
            Self::UnknownDef { .. } => Some(list("defs", scene.defs.keys().collect())),
            Self::TemplateError { message, .. } if message.contains("events clip") => {
                Some(list("events clips", scene.events.keys().collect()))
            }
            Self::TemplateError { message, .. } if message.contains("unknown target") => {
                Some(list("targets", scene.targets.keys().collect()))
            }
            _ => None,
        }
    }
}

pub fn resolve_scene(scene: &Scene) -> Result<ResolvedScene, ExpandError> {
    let markers = MarkerTable::resolve_all(&scene.markers)
        .map_err(|(marker, err)| ExpandError::Marker { marker, err })?;

    let cues = match &scene.cues {
        Some(c) => Some(resolve_cues(c, &markers)?),
        None => None,
    };

    let camera = match &scene.camera {
        Some(c) => Some(resolve_camera(
            c,
            scene,
            &markers,
            &scene.nodes,
            scene.canvas.duration,
            "/camera",
        )?),
        None => None,
    };

    let scene_seed = compute_scene_sound_seed(scene);
    let mut audio = Vec::with_capacity(scene.audio.len());
    let mut sfx_counts: HashMap<String, u64> = HashMap::new();
    for (idx, tr) in scene.audio.iter().enumerate() {
        audio.push(resolve_audio(
            tr,
            idx,
            &markers,
            0.0,
            scene.canvas.duration,
            &format!("/audio/{idx}"),
            scene_seed,
            &mut sfx_counts,
        )?);
    }

    let mut ctx = ExpandCtx {
        scene,
        stage_nodes: &scene.nodes,
        markers: &markers,
        camera_zoom: camera.as_ref().and_then(|c| c.zoom.clone()),
        auto_counter: 0,
        used_ids: HashSet::new(),
        requires_gpu: false,
        click_times: Vec::new(),
        extra_audio: Vec::new(),
        stage_start: 0.0,
        scene_seed,
        sfx_counts: std::mem::take(&mut sfx_counts),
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

    let mut shots = Vec::with_capacity(scene.shots.len());
    if !scene.shots.is_empty() {
        let mut cursor = 0.0_f64;
        for (sidx, shot) in scene.shots.iter().enumerate() {
            let sptr = format!("/shots/{sidx}");
            let shot_start = match &shot.start {
                Some(ts) => markers.eval(ts).map_err(|err| ExpandError::Time {
                    pointer: format!("{sptr}/start"),
                    err,
                })?,
                None => cursor,
            };
            let shot_dur = if let Some(d) = shot.duration {
                d.max(0.0)
            } else if let Some(end_ts) = &shot.end {
                let end_t = markers.eval(end_ts).map_err(|err| ExpandError::Time {
                    pointer: format!("{sptr}/end"),
                    err,
                })?;
                (end_t - shot_start).max(0.0)
            } else if let Some(next_start) = scene
                .shots
                .get(sidx + 1)
                .and_then(|ns| ns.start.as_ref())
                .and_then(|ts| markers.eval(ts).ok())
            {
                (next_start - shot_start).max(0.0)
            } else {
                (scene.canvas.duration - shot_start).max(0.1)
            };

            let shot_markers = merge_shot_markers(&scene.markers, &shot.markers)?;
            let shot_camera = match &shot.camera {
                Some(c) => Some(resolve_camera(
                    c,
                    scene,
                    &shot_markers,
                    &shot.nodes,
                    shot_dur,
                    &format!("{sptr}/camera"),
                )?),
                None => None,
            };

            for (aidx, tr) in shot.audio.iter().enumerate() {
                audio.push(resolve_audio(
                    tr,
                    audio.len(),
                    &shot_markers,
                    shot_start,
                    shot_dur,
                    &format!("{sptr}/audio/{aidx}"),
                    scene_seed,
                    &mut ctx.sfx_counts,
                )?);
            }

            if let Some(tr) = &shot.transition {
                if let Some(sfx_spec) = &tr.sfx {
                    let (src_label, params) = resolve_sfx_spec(
                        sfx_spec,
                        &format!("{sptr}/transition/sfx"),
                        scene_seed,
                        &mut ctx.sfx_counts,
                        None,
                    )?;
                    let (_, peak_s) = sfx_params_duration_and_peak(&params);
                    let offset = tr.sfx_offset.unwrap_or_else(|| {
                        if peak_s > 0.04 {
                            -peak_s
                        } else {
                            -0.04
                        }
                    });
                    audio.push(ResolvedAudioTrack {
                        id: format!("shot_{sidx}_transition_sfx"),
                        src: src_label,
                        sfx_params: Some(params),
                        bus: Some("sfx".to_string()),
                        time_in: (shot_start + offset).max(0.0),
                        duration: None,
                        trim_in: 0.0,
                        volume: ResolvedAnim::Static(tr.sfx_volume.unwrap_or(0.85)),
                        gain_db: None,
                        fade_in: 0.0,
                        fade_out: 0.0,
                        rate: 1.0,
                        pointer_event: false,
                    });
                }
            }

            let mut shot_ctx = ExpandCtx {
                scene,
                stage_nodes: &shot.nodes,
                markers: &shot_markers,
                camera_zoom: shot_camera.as_ref().and_then(|c| c.zoom.clone()),
                auto_counter: ctx.auto_counter,
                used_ids: std::mem::take(&mut ctx.used_ids),
                requires_gpu: ctx.requires_gpu,
                click_times: Vec::new(),
                extra_audio: Vec::new(),
                stage_start: shot_start,
                scene_seed,
                sfx_counts: std::mem::take(&mut ctx.sfx_counts),
            };
            let outgoing_pad = scene
                .shots
                .get(sidx + 1)
                .and_then(|next| next.transition.as_ref())
                .filter(|tr| tr.kind != crate::scene::TransitionKind::Cut)
                .map(|tr| tr.duration.unwrap_or(0.5).max(0.0))
                .unwrap_or(0.0);
            let node_default_out = shot_dur + outgoing_pad;
            let mut shot_nodes = Vec::new();
            for (nidx, node) in shot.nodes.iter().enumerate() {
                let nptr = format!("{sptr}/nodes/{nidx}");
                let mut def_stack = HashSet::new();
                shot_ctx.expand_node(
                    node,
                    &nptr,
                    0.0,
                    node_default_out,
                    0.0,
                    0.0,
                    &mut def_stack,
                    &mut shot_nodes,
                )?;
            }
            ctx.auto_counter = shot_ctx.auto_counter;
            ctx.used_ids = shot_ctx.used_ids;
            ctx.requires_gpu = shot_ctx.requires_gpu;
            ctx.sfx_counts = shot_ctx.sfx_counts;
            ctx.click_times.extend(shot_ctx.click_times);
            audio.extend(shot_ctx.extra_audio);

            let shot_id = ctx.next_id(shot.id.as_deref(), "shot");
            shots.push(ResolvedShot {
                id: shot_id,
                start: shot_start,
                duration: shot_dur,
                background: shot.background.clone(),
                camera: shot_camera,
                transition: shot.transition.clone(),
                over: shot.over,
                nodes: shot_nodes,
            });
            if !shot.over {
                cursor = shot_start + shot_dur;
            }
        }
    }

    ctx.stage_nodes = &scene.hud;
    ctx.camera_zoom = None;
    ctx.stage_start = 0.0;
    let mut hud = Vec::new();
    for (idx, node) in scene.hud.iter().enumerate() {
        let ptr = format!("/hud/{idx}");
        let mut def_stack = HashSet::new();
        ctx.expand_node(
            node,
            &ptr,
            0.0,
            scene.canvas.duration,
            0.0,
            0.0,
            &mut def_stack,
            &mut hud,
        )?;
    }

    audio.extend(ctx.extra_audio);

    Ok(ResolvedScene {
        version: scene.version.clone(),
        meta: scene.meta.clone(),
        canvas: scene.canvas.clone(),
        markers: markers.values().clone(),
        cues,
        camera,
        mix: scene.mix.clone(),
        audio,
        shots,
        nodes,
        hud,
        requires_gpu: ctx.requires_gpu,
        click_times: ctx.click_times,
        caption_sources: scene.caption_sources.clone(),
        media_dimensions: scene.media_dimensions.clone(),
    })
}

fn resolve_cues(cues: &CuesSpec, markers: &MarkerTable) -> Result<ResolvedCues, ExpandError> {
    let mut names = BTreeMap::new();
    for (k, v) in &cues.names {
        let t = markers.eval(v).map_err(|err| ExpandError::Time {
            pointer: format!("/cues/names/{k}"),
            err,
        })?;
        names.insert(k.clone(), t);
    }
    Ok(ResolvedCues {
        src: cues.src.clone(),
        names,
    })
}

fn merge_shot_markers(
    global: &BTreeMap<String, TimeSpec>,
    local: &BTreeMap<String, TimeSpec>,
) -> Result<MarkerTable, ExpandError> {
    if local.is_empty() {
        return MarkerTable::resolve_all(global)
            .map_err(|(marker, err)| ExpandError::Marker { marker, err });
    }
    let mut merged = global.clone();
    for (k, v) in local {
        merged.insert(k.clone(), v.clone());
    }
    MarkerTable::resolve_all(&merged)
        .map_err(|(marker, err)| ExpandError::Marker { marker, err })
}

fn captured_target(name: &str, scene: &Scene, stage_nodes: &[Node]) -> Option<[f64; 4]> {
    let raw = scene.targets.get(name).copied();
    scene.events.values().find_map(|clip| {
        let boxed = *clip.boxes.get(name)?;
        if raw.is_some_and(|r| r != boxed) {
            return None;
        }
        let (Some((rect, fit)), _, _) = resolve_event_mapper(stage_nodes, scene, clip, None) else {
            return None;
        };
        let viewport = clip.viewport?;
        let [x, y, w, h] = boxed;
        let [x0, y0] = map_event_pos_to_rect([x, y], viewport, rect, fit);
        let [x1, y1] = map_event_pos_to_rect([x + w, y + h], viewport, rect, fit);
        Some([x0, y0, x1 - x0, y1 - y0])
    })
}

fn container_origin(nodes: &[Node], scene: &Scene, is_match: &dyn Fn(&Node) -> bool) -> Option<[f64; 2]> {
    for n in nodes {
        if is_match(n) {
            return Some([0.0, 0.0]);
        }
        let bx = n.box_spec.as_ref();
        let (children, origin) = match &n.content {
            NodeContent::WindowFrame {
                chrome,
                bar_height,
                children,
                ..
            } => {
                let w = bx.and_then(|b| b.width).unwrap_or(scene.canvas.width as f64 * 0.86);
                let h = bx.and_then(|b| b.height).unwrap_or(scene.canvas.height as f64 * 0.82);
                let x = bx
                    .and_then(|b| b.x)
                    .unwrap_or((scene.canvas.width as f64 - w) * 0.5);
                let y = bx
                    .and_then(|b| b.y)
                    .unwrap_or((scene.canvas.height as f64 - h) * 0.5);
                let bar = if chrome.as_deref() == Some("none") {
                    0.0
                } else {
                    bar_height.unwrap_or(38.0).max(0.0)
                };
                (children, [x, y + bar])
            }
            NodeContent::Group { children, .. } => (
                children,
                [
                    bx.and_then(|b| b.x).unwrap_or(0.0),
                    bx.and_then(|b| b.y).unwrap_or(0.0),
                ],
            ),
            _ => continue,
        };
        if let Some([x, y]) = container_origin(children, scene, is_match) {
            return Some([origin[0] + x, origin[1] + y]);
        }
    }
    None
}

fn resolve_target_rect(
    target: &TargetRect,
    scene: &Scene,
    stage_nodes: &[Node],
    pointer: &str,
) -> Result<[f64; 4], ExpandError> {
    match target {
        TargetRect::Box(b) => Ok(*b),
        TargetRect::Named(name) => {
            if matches!(name.as_str(), "full" | "canvas") {
                return Ok([0.0, 0.0, scene.canvas.width as f64, scene.canvas.height as f64]);
            }
            let found = captured_target(name, scene, stage_nodes).or_else(|| scene.targets.get(name).copied());
            found.ok_or_else(|| {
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
    scope_nodes: &[Node],
    scope_duration: f64,
    cam_ptr: &str,
) -> Result<ResolvedCamera, ExpandError> {
    let mut effects = Vec::with_capacity(cam.effects.len());
    for (i, eff) in cam.effects.iter().enumerate() {
        effects.push(resolve_effect(
            eff,
            markers,
            0.0,
            &format!("{cam_ptr}/effects/{i}"),
        )?);
    }

    let (frame_pan, frame_zoom) = if let Some(frames) = &cam.frame {
        if !frames.is_empty() {
            let cw = scene.canvas.width.max(1) as f64;
            let ch = scene.canvas.height.max(1) as f64;
            let mut pan_keys = Vec::with_capacity(frames.len());
            let mut zoom_keys = Vec::with_capacity(frames.len());
            for (idx, fk) in frames.iter().enumerate() {
                let ptr = format!("{cam_ptr}/frame/{idx}");
                let t = markers.eval(&fk.t).map_err(|err| ExpandError::Time {
                    pointer: format!("{ptr}/t"),
                    err,
                })?;
                let [x, y, w, h] = resolve_target_rect(&fk.target, scene, scope_nodes, &format!("{ptr}/target"))?;
                let is_full_canvas = w >= cw - 1.0 && h >= ch - 1.0;
                let pad = fk.padding.unwrap_or(if is_full_canvas { 0.0 } else { 80.0 });
                let [it, ir, ib, il] = fk.inset.unwrap_or([0.0, 0.0, 0.0, 0.0]);
                let avail_w = (cw - il - ir).max(64.0);
                let avail_h = (ch - it - ib).max(64.0);
                let max_z = fk.max_zoom.unwrap_or(6.0);
                let zx = avail_w / (w.max(1.0) + 2.0 * pad);
                let zy = avail_h / (h.max(1.0) + 2.0 * pad);
                let z = zx.min(zy).clamp(0.2, max_z);
                let view_cx = il + avail_w * 0.5;
                let view_cy = it + avail_h * 0.5;
                let mut px = (x + w * 0.5) - cw * 0.5 - (view_cx - cw * 0.5) / z;
                let mut py = (y + h * 0.5) - ch * 0.5 - (view_cy - ch * 0.5) / z;
                if fk.clamp_to_canvas.unwrap_or(false) && z >= 1.0 {
                    let max_px = (cw * 0.5 - cw / (2.0 * z)).max(0.0);
                    let max_py = (ch * 0.5 - ch / (2.0 * z)).max(0.0);
                    px = px.clamp(-max_px, max_px);
                    py = py.clamp(-max_py, max_py);
                }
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

    let (follow_pan, follow_zoom, synthetic_motion) = if frame_pan.is_none()
        && cam.pan.is_none()
        && cam.zoom.is_none()
    {
        if let Some(fl) = &cam.follow {
            let (pos_anim, click_ts) = resolve_follow_source(
                fl,
                scene,
                markers,
                scope_nodes,
                scope_duration,
                &format!("{cam_ptr}/follow"),
            )?;
            let zoom_anim = match &fl.zoom {
                Some(z) => Some(z.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                    pointer: format!("{cam_ptr}/follow/zoom"),
                    err,
                })?),
                None => None,
            };
            let (p, z) = simulate_follow_camera(
                fl,
                zoom_anim.as_ref(),
                &pos_anim,
                &click_ts,
                scene.canvas.width.max(1) as f64,
                scene.canvas.height.max(1) as f64,
                scope_duration,
                scene.canvas.fps,
            );
            (Some(p), Some(z), true)
        } else {
            (None, None, false)
        }
    } else {
        (None, None, false)
    };

    Ok(ResolvedCamera {
        pan: match &cam.pan {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: format!("{cam_ptr}/pan"),
                err,
            })?),
            None => frame_pan.or(follow_pan),
        },
        zoom: match &cam.zoom {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: format!("{cam_ptr}/zoom"),
                err,
            })?),
            None => frame_zoom.or(follow_zoom),
        },
        rotation: match &cam.rotation {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: format!("{cam_ptr}/rotation"),
                err,
            })?),
            None => None,
        },
        drift: cam.drift,
        shake: match &cam.shake {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: format!("{cam_ptr}/shake"),
                err,
            })?),
            None => None,
        },
        seed: cam.seed,
        haze: cam.haze.clone(),
        haze_amount: cam.haze_amount,
        focus: match &cam.focus {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: format!("{cam_ptr}/focus"),
                err,
            })?),
            None => None,
        },
        aperture: match &cam.aperture {
            Some(a) => Some(a.resolve(markers, 0.0).map_err(|err| ExpandError::Time {
                pointer: format!("{cam_ptr}/aperture"),
                err,
            })?),
            None => None,
        },
        synthetic_motion,
        effects,
    })
}

fn map_event_pos_to_rect(
    pos: [f64; 2],
    viewport: [u32; 2],
    rect: [f64; 4],
    fit: crate::scene::ImageFit,
) -> [f64; 2] {
    let vw = viewport[0].max(1) as f64;
    let vh = viewport[1].max(1) as f64;
    let [rx, ry, rw, rh] = rect;
    match fit {
        crate::scene::ImageFit::Fill => [rx + pos[0] * (rw / vw), ry + pos[1] * (rh / vh)],
        crate::scene::ImageFit::Contain => {
            let s = (rw / vw).min(rh / vh);
            let ox = rx + (rw - vw * s) * 0.5;
            let oy = ry + (rh - vh * s) * 0.5;
            [ox + pos[0] * s, oy + pos[1] * s]
        }
        crate::scene::ImageFit::Cover => {
            let s = (rw / vw).max(rh / vh);
            let ox = rx + (rw - vw * s) * 0.5;
            let oy = ry + (rh - vh * s) * 0.5;
            [ox + pos[0] * s, oy + pos[1] * s]
        }
    }
}

struct ClipVideoInfo {
    rect: [f64; 4],
    fit: crate::scene::ImageFit,
    trim_in: f64,
    speed: f64,
}

fn find_clip_video_info(
    nodes: &[Node],
    scene: &Scene,
    clip: &crate::scene::ClipEvents,
    offset_x: f64,
    offset_y: f64,
    parent_w: f64,
    parent_h: f64,
) -> Option<ClipVideoInfo> {
    let want_name = clip
        .video
        .as_deref()
        .and_then(|s| std::path::Path::new(s).file_name())
        .and_then(|n| n.to_str());
    for n in nodes {
        let bx = n.box_spec.as_ref();
        let x = offset_x + bx.and_then(|b| b.x).unwrap_or(0.0);
        let y = offset_y + bx.and_then(|b| b.y).unwrap_or(0.0);
        match &n.content {
            NodeContent::Video {
                src,
                fit,
                trim_in,
                speed,
                ..
            } => {
                let src_name = std::path::Path::new(src)
                    .file_name()
                    .and_then(|s| s.to_str());
                if want_name.is_none() || want_name == src_name {
                    let w = bx.and_then(|b| b.width).unwrap_or(parent_w);
                    let h = bx.and_then(|b| b.height).unwrap_or(parent_h);
                    return Some(ClipVideoInfo {
                        rect: [x, y, w, h],
                        fit: *fit,
                        trim_in: (*trim_in).max(0.0),
                        speed: if *speed > 1e-4 { *speed } else { 1.0 },
                    });
                }
            }
            NodeContent::WindowFrame {
                chrome,
                bar_height,
                children,
                ..
            } => {
                let w = bx
                    .and_then(|b| b.width)
                    .unwrap_or(scene.canvas.width as f64 * 0.86);
                let h = bx
                    .and_then(|b| b.height)
                    .unwrap_or(scene.canvas.height as f64 * 0.82);
                let wx = bx
                    .and_then(|b| b.x)
                    .map(|v| offset_x + v)
                    .unwrap_or(offset_x + (scene.canvas.width as f64 - w) * 0.5);
                let wy = bx
                    .and_then(|b| b.y)
                    .map(|v| offset_y + v)
                    .unwrap_or(offset_y + (scene.canvas.height as f64 - h) * 0.5);
                let has_bar = chrome.as_deref().unwrap_or("macos") != "none";
                let bh = if has_bar {
                    bar_height.unwrap_or(38.0).max(0.0)
                } else {
                    0.0
                };
                if let Some(found) = find_clip_video_info(
                    children,
                    scene,
                    clip,
                    wx,
                    wy + bh,
                    w,
                    (h - bh).max(1.0),
                ) {
                    return Some(found);
                }
            }
            NodeContent::Group { children, .. } => {
                let w = bx.and_then(|b| b.width).unwrap_or(parent_w);
                let h = bx.and_then(|b| b.height).unwrap_or(parent_h);
                if let Some(found) = find_clip_video_info(children, scene, clip, x, y, w, h) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn resolve_event_mapper(
    stage_nodes: &[Node],
    scene: &Scene,
    clip: &crate::scene::ClipEvents,
    explicit_box: Option<&BoxSpec>,
) -> (Option<([f64; 4], crate::scene::ImageFit)>, f64, f64) {
    let vid = find_clip_video_info(
        stage_nodes,
        scene,
        clip,
        0.0,
        0.0,
        scene.canvas.width as f64,
        scene.canvas.height as f64,
    );
    let (trim_in, speed) = vid
        .as_ref()
        .map(|v| (v.trim_in, v.speed))
        .unwrap_or((0.0, 1.0));
    if let Some(b) = explicit_box {
        if let (Some(w), Some(h)) = (b.width, b.height) {
            if w > 1.0 && h > 1.0 {
                return (
                    Some((
                        [b.x.unwrap_or(0.0), b.y.unwrap_or(0.0), w, h],
                        crate::scene::ImageFit::Contain,
                    )),
                    trim_in,
                    speed,
                );
            }
        }
    }
    (vid.map(|v| (v.rect, v.fit)), trim_in, speed)
}

fn resolve_clip_waypoints(
    waypoints: &[crate::scene::EventWaypoint],
    time_in: f64,
    trim_in: f64,
    speed: f64,
    fallback: [f64; 2],
    map_pt: impl Fn([f64; 2]) -> [f64; 2],
) -> ResolvedAnim<[f64; 2]> {
    if waypoints.is_empty() {
        return ResolvedAnim::Static(fallback);
    }
    let inv_speed = 1.0 / speed.max(1e-4);
    if waypoints.len() == 1 {
        return ResolvedAnim::Static(map_pt(waypoints[0].pos));
    }
    let mut keys = Vec::with_capacity(waypoints.len());
    for (i, w) in waypoints.iter().enumerate() {
        let p = map_pt(w.pos);
        let ease = match &w.ease {
            Some(e) => e.clone(),
            None => {
                if let Some(next) = waypoints.get(i + 1) {
                    let np = map_pt(next.pos);
                    if (np[0] - p[0]).abs() < 0.25 && (np[1] - p[1]).abs() < 0.25 {
                        Ease::Named(NamedEase::Hold)
                    } else {
                        Ease::Named(NamedEase::InOutCubic)
                    }
                } else {
                    Ease::Named(NamedEase::Linear)
                }
            }
        };
        let t = time_in + (w.t - trim_in) * inv_speed;
        keys.push(ResolvedKeyframe { t, v: p, ease });
    }
    if trim_in > 1e-6 {
        let eval_anim = ResolvedAnim::Keys(keys.clone());
        let mut trimmed: Vec<ResolvedKeyframe<[f64; 2]>> = Vec::with_capacity(keys.len());
        let first_after = keys.iter().position(|k| k.t > time_in + 1e-5);
        if let Some(idx) = first_after {
            let start_ease = if idx > 0 {
                keys[idx - 1].ease.clone()
            } else {
                Ease::Named(NamedEase::Linear)
            };
            trimmed.push(ResolvedKeyframe {
                t: time_in,
                v: eval_anim.eval(time_in),
                ease: start_ease,
            });
            trimmed.extend(keys.into_iter().skip(idx));
            if trimmed.len() == 1 {
                return ResolvedAnim::Static(trimmed[0].v);
            }
            return ResolvedAnim::Keys(trimmed);
        }
        return ResolvedAnim::Static(eval_anim.eval(time_in));
    }
    ResolvedAnim::Keys(keys)
}

fn find_pointer_node<'a>(nodes: &'a [Node], target_id: &str) -> Option<&'a Node> {
    for n in nodes {
        if n.id.as_deref() == Some(target_id) && matches!(n.content, NodeContent::Pointer { .. }) {
            return Some(n);
        }
        match &n.content {
            NodeContent::Group { children, .. } | NodeContent::WindowFrame { children, .. } => {
                if let Some(found) = find_pointer_node(children, target_id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn pointer_node_path(nodes: &[Node], target_id: &str, base: &str) -> Option<String> {
    nodes.iter().enumerate().find_map(|(i, n)| {
        let here = format!("{base}/{i}");
        if n.id.as_deref() == Some(target_id) && matches!(n.content, NodeContent::Pointer { .. }) {
            return Some(here);
        }
        match &n.content {
            NodeContent::Group { children, .. } | NodeContent::WindowFrame { children, .. } => {
                pointer_node_path(children, target_id, &format!("{here}/children"))
            }
            _ => None,
        }
    })
}

fn resolve_follow_source(
    fl: &CameraFollowSpec,
    scene: &Scene,
    markers: &MarkerTable,
    scope_nodes: &[Node],
    scope_duration: f64,
    pointer: &str,
) -> Result<(ResolvedAnim<[f64; 2]>, Vec<f64>), ExpandError> {
    if let Some(pnode) = find_pointer_node(scope_nodes, &fl.pointer) {
        let local_markers = markers.with_local_markers(0.0, scope_duration);
        let p_in = match &pnode.time_in {
            Some(ts) => local_markers.eval(ts).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/pointer"),
                err,
            })?,
            None => 0.0,
        };
        let p_out = match &pnode.time_out {
            Some(ts) => local_markers.eval(ts).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/pointer"),
                err,
            })?,
            None => scope_duration,
        };
        let node_local = markers.with_local_markers(p_in, p_out);
        if let NodeContent::Pointer {
            position,
            waypoints,
            clicks,
            events,
            ..
        } = &pnode.content
        {
            if let Some(ev_name) = events {
                let clip = scene.events.get(ev_name).ok_or_else(|| {
                    let nodes_ptr = format!("{}/nodes", pointer.trim_end_matches("/camera/follow"));
                    let node_ptr = pointer_node_path(scope_nodes, &fl.pointer, &nodes_ptr)
                        .unwrap_or_else(|| pointer.to_string());
                    ExpandError::TemplateError {
                        pointer: format!("{node_ptr}/events"),
                        message: format!("unknown events clip `{ev_name}` on pointer `{}`", fl.pointer),
                    }
                })?;
                let (mapper, trim_in, speed) =
                    resolve_event_mapper(scope_nodes, scene, clip, pnode.box_spec.as_ref());
                let vp = clip.viewport.unwrap_or([scene.canvas.width, scene.canvas.height]);
                let has_box = pnode
                    .box_spec
                    .as_ref()
                    .is_some_and(|b| b.width.is_some() && b.height.is_some());
                let origin = if has_box {
                    container_origin(scope_nodes, scene, &|n| std::ptr::eq(n, pnode)).unwrap_or([0.0, 0.0])
                } else {
                    [0.0, 0.0]
                };
                let map_pt = |pt: [f64; 2]| match mapper {
                    Some((rect, fit)) => {
                        let [x, y] = map_event_pos_to_rect(pt, vp, rect, fit);
                        [x + origin[0], y + origin[1]]
                    }
                    None => pt,
                };
                let pos_anim = resolve_clip_waypoints(
                    &clip.waypoints,
                    p_in,
                    trim_in,
                    speed,
                    [scene.canvas.width as f64 * 0.5, scene.canvas.height as f64 * 0.5],
                    map_pt,
                );
                let ctimes: Vec<f64> = clip
                    .clicks
                    .iter()
                    .filter(|c| c.t >= trim_in - 1e-4)
                    .map(|c| p_in + (c.t - trim_in) / speed)
                    .collect();
                return Ok((pos_anim, ctimes));
            }
            let pos_anim = if !waypoints.is_empty() {
                let mut ks = Vec::with_capacity(waypoints.len());
                for (wi, wp) in waypoints.iter().enumerate() {
                    let t = node_local.eval(&wp.t).map_err(|err| ExpandError::Time {
                        pointer: format!("{pointer}/waypoints/{wi}/t"),
                        err,
                    })?;
                    let base_xy = if let Some(tname) = &wp.target {
                        let [x, y, w, h] = resolve_target_rect(
                            &TargetRect::Named(tname.clone()),
                            scene,
                            scope_nodes,
                            &format!("{pointer}/waypoints/{wi}/target"),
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
                p.resolve(&node_local, 0.0).map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/position"),
                    err,
                })?
            } else {
                ResolvedAnim::Static([
                    scene.canvas.width as f64 * 0.5,
                    scene.canvas.height as f64 * 0.5,
                ])
            };
            let mut ctimes = Vec::with_capacity(clicks.len());
            for (ci, c) in clicks.iter().enumerate() {
                ctimes.push(node_local.eval(&c.t).map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/clicks/{ci}/t"),
                    err,
                })?);
            }
            return Ok((pos_anim, ctimes));
        }
    }
    if let Some(clip) = scene.events.get(&fl.pointer) {
        let (mapper, trim_in, speed) = resolve_event_mapper(scope_nodes, scene, clip, None);
        let vp = clip.viewport.unwrap_or([scene.canvas.width, scene.canvas.height]);
        let map_pt = |pt: [f64; 2]| match mapper {
            Some((rect, fit)) => map_event_pos_to_rect(pt, vp, rect, fit),
            None => pt,
        };
        let pos_anim = resolve_clip_waypoints(
            &clip.waypoints,
            0.0,
            trim_in,
            speed,
            [scene.canvas.width as f64 * 0.5, scene.canvas.height as f64 * 0.5],
            map_pt,
        );
        let ctimes: Vec<f64> = clip
            .clicks
            .iter()
            .filter(|c| c.t >= trim_in - 1e-4)
            .map(|c| (c.t - trim_in) / speed)
            .collect();
        return Ok((pos_anim, ctimes));
    }
    Err(ExpandError::TemplateError {
        pointer: pointer.to_string(),
        message: format!(
            "camera.follow pointer `{}` not found as a pointer node id or events clip name",
            fl.pointer
        ),
    })
}

fn simulate_follow_camera(
    fl: &CameraFollowSpec,
    zoom_anim: Option<&ResolvedAnim<f64>>,
    pos_anim: &ResolvedAnim<[f64; 2]>,
    click_times: &[f64],
    cw: f64,
    ch: f64,
    duration: f64,
    fps: f64,
) -> (ResolvedAnim<[f64; 2]>, ResolvedAnim<f64>) {
    let dur = duration.max(0.1);
    let step_fps = fps.clamp(15.0, 120.0);
    let dt = 1.0 / step_fps;
    let total_steps = ((dur * step_fps).ceil() as usize).max(1);

    let zoom_at = |t: f64| zoom_anim.map(|a| a.eval(t)).unwrap_or(1.0).clamp(1.0, 6.0);
    let base_zoom = zoom_at(0.0);
    let click_hold = fl.click_hold.unwrap_or(1.1).max(0.15);
    let dead_zone = fl.dead_zone.unwrap_or(110.0).max(0.0);
    let tau = fl.smoothing.unwrap_or(0.32).max(0.05);
    let [it, ir, ib, il] = fl.inset.unwrap_or([0.0, 0.0, 0.0, 0.0]);
    let avail_w = (cw - il - ir).max(64.0);
    let avail_h = (ch - it - ib).max(64.0);
    let view_cx = il + avail_w * 0.5;
    let view_cy = it + avail_h * 0.5;
    let clamp_to_canvas = fl.clamp_to_canvas.unwrap_or(true);

    let start_pos = pos_anim.eval(0.0);
    let clamp_world = |pt: [f64; 2], zoom_v: f64| -> [f64; 2] {
        let mut cx_w = pt[0] - (view_cx - cw * 0.5) / zoom_v;
        let mut cy_w = pt[1] - (view_cy - ch * 0.5) / zoom_v;
        if clamp_to_canvas && zoom_v >= 1.0 {
            let half_w = (cw * 0.5) / zoom_v;
            let half_h = (ch * 0.5) / zoom_v;
            cx_w = cx_w.clamp(half_w, (cw - half_w).max(half_w));
            cy_w = cy_w.clamp(half_h, (ch - half_h).max(half_h));
        }
        [cx_w, cy_w]
    };

    let mut focus_target = start_pos;
    let mut cam_world = clamp_world(start_pos, base_zoom);
    let mut cam_vel = [0.0_f64, 0.0_f64];
    let mut z = base_zoom;
    let mut z_vel = 0.0_f64;

    let omega_p = 2.4 / tau;
    let omega_z = 2.6 / tau;

    let mut pan_samples: Vec<(f64, [f64; 2])> = Vec::with_capacity(total_steps + 1);
    let mut zoom_samples: Vec<(f64, f64)> = Vec::with_capacity(total_steps + 1);

    for step in 0..=total_steps {
        let t = (step as f64 * dt).min(dur);
        let ptr = pos_anim.eval(t);
        let in_click = click_times
            .iter()
            .any(|&ct| t >= ct - 0.18 && t <= ct + click_hold);
        let rest_zoom = zoom_at(t);
        let z_target = if in_click {
            fl.click_zoom.unwrap_or((rest_zoom * 1.65).max(1.8)).clamp(rest_zoom, 6.0)
        } else {
            rest_zoom
        };

        let eff_dead = if in_click { 0.0 } else { dead_zone };
        let dx = ptr[0] - focus_target[0];
        let dy = ptr[1] - focus_target[1];
        let dist = dx.hypot(dy);
        if dist > eff_dead && dist > 1e-6 {
            let pull = (dist - eff_dead) / dist;
            focus_target[0] += dx * pull;
            focus_target[1] += dy * pull;
        }

        if step > 0 {
            let f_z = omega_z * omega_z * (z_target - z) - 2.0 * omega_z * z_vel;
            z_vel += f_z * dt;
            z = (z + z_vel * dt).clamp(1.0, 6.0);

            let desired_world = clamp_world(focus_target, z);
            for axis in 0..2 {
                let f = omega_p * omega_p * (desired_world[axis] - cam_world[axis])
                    - 2.0 * omega_p * cam_vel[axis];
                cam_vel[axis] += f * dt;
                cam_world[axis] += cam_vel[axis] * dt;
            }
        }

        let mut cx_world = cam_world[0];
        let mut cy_world = cam_world[1];
        if clamp_to_canvas && z >= 1.0 {
            let half_w = (cw * 0.5) / z;
            let half_h = (ch * 0.5) / z;
            cx_world = cx_world.clamp(half_w, (cw - half_w).max(half_w));
            cy_world = cy_world.clamp(half_h, (ch - half_h).max(half_h));
        }

        pan_samples.push((t, [cx_world - cw * 0.5, cy_world - ch * 0.5]));
        zoom_samples.push((t, z));
    }

    let mut pan_keys: Vec<ResolvedKeyframe<[f64; 2]>> = Vec::with_capacity(pan_samples.len());
    let mut skipped_pan: Option<(f64, [f64; 2])> = None;
    for (idx, &(t, pan)) in pan_samples.iter().enumerate() {
        let is_edge = idx == 0 || idx + 1 == pan_samples.len();
        let moved = pan_keys
            .last()
            .map(|k| (k.v[0] - pan[0]).abs() > 0.02 || (k.v[1] - pan[1]).abs() > 0.02)
            .unwrap_or(true);
        if is_edge || moved {
            if let Some((pt, pv)) = skipped_pan.take() {
                pan_keys.push(ResolvedKeyframe {
                    t: pt,
                    v: pv,
                    ease: Ease::Named(NamedEase::Linear),
                });
            }
            pan_keys.push(ResolvedKeyframe {
                t,
                v: pan,
                ease: Ease::Named(NamedEase::Linear),
            });
        } else {
            skipped_pan = Some((t, pan));
        }
    }

    let mut zoom_keys: Vec<ResolvedKeyframe<f64>> = Vec::with_capacity(zoom_samples.len());
    let mut skipped_zoom: Option<(f64, f64)> = None;
    for (idx, &(t, zv)) in zoom_samples.iter().enumerate() {
        let is_edge = idx == 0 || idx + 1 == zoom_samples.len();
        let moved = zoom_keys
            .last()
            .map(|k| (k.v - zv).abs() > 0.0002)
            .unwrap_or(true);
        if is_edge || moved {
            if let Some((zt, zval)) = skipped_zoom.take() {
                zoom_keys.push(ResolvedKeyframe {
                    t: zt,
                    v: zval,
                    ease: Ease::Named(NamedEase::Linear),
                });
            }
            zoom_keys.push(ResolvedKeyframe {
                t,
                v: zv,
                ease: Ease::Named(NamedEase::Linear),
            });
        } else {
            skipped_zoom = Some((t, zv));
        }
    }

    let pan_anim = if pan_keys.len() <= 1 {
        ResolvedAnim::Static(pan_keys.first().map(|k| k.v).unwrap_or([0.0, 0.0]))
    } else {
        ResolvedAnim::Keys(pan_keys)
    };
    let zoom_anim = if zoom_keys.len() <= 1 {
        ResolvedAnim::Static(zoom_keys.first().map(|k| k.v).unwrap_or(base_zoom))
    } else {
        ResolvedAnim::Keys(zoom_keys)
    };
    (pan_anim, zoom_anim)
}

pub fn compute_scene_sound_seed(scene: &Scene) -> u64 {
    if let Some(ref pinned) = scene.sound_seed {
        return pinned.to_u64();
    }
    let mut acc = String::new();
    if let Some(ref meta) = scene.meta {
        if let Some(ref tr) = meta.treatment {
            for part in [&tr.subject, &tr.sound, &tr.material, &tr.brief] {
                if let Some(s) = part {
                    acc.push_str("T:");
                    acc.push_str(s.trim());
                    acc.push('\n');
                }
            }
        }
        if let Some(ref sp) = meta.spark {
            if let Some(sd) = sp.seed {
                acc.push_str(&format!("SP:{sd}\n"));
            }
        }
    }
    acc.push_str(&format!("C:{}x{}\n", scene.canvas.width, scene.canvas.height));
    for k in scene.defs.keys() {
        acc.push_str("D:");
        acc.push_str(k);
        acc.push('\n');
    }
    for k in scene.events.keys() {
        acc.push_str("E:");
        acc.push_str(k);
        acc.push('\n');
    }
    if let Some(ref ef) = scene.events_file {
        for p in ef.paths() {
            acc.push_str("EF:");
            acc.push_str(p);
            acc.push('\n');
        }
    }
    if let Some(ref tf) = scene.targets_file {
        for p in tf.paths() {
            acc.push_str("TF:");
            acc.push_str(p);
            acc.push('\n');
        }
    }
    for shot in &scene.shots {
        acc.push_str("S:");
        if let Some(ref id) = shot.id {
            acc.push_str(id);
        }
        acc.push('\n');
        append_nodes_skeleton(&shot.nodes, &mut acc);
    }
    append_nodes_skeleton(&scene.nodes, &mut acc);
    append_nodes_skeleton(&scene.hud, &mut acc);
    mix64(fnv1a_64(acc.as_bytes()))
}

fn append_nodes_skeleton(nodes: &[Node], acc: &mut String) {
    for node in nodes {
        acc.push_str("N:");
        if let Some(ref id) = node.id {
            acc.push_str(id);
        }
        acc.push(':');
        match &node.content {
            NodeContent::Group { children, .. } => {
                acc.push_str("group\n");
                append_nodes_skeleton(children, acc);
            }
            NodeContent::WindowFrame { children, .. } => {
                acc.push_str("window_frame\n");
                append_nodes_skeleton(children, acc);
            }
            NodeContent::Rect { .. } => acc.push_str("rect\n"),
            NodeContent::Ellipse { .. } => acc.push_str("ellipse\n"),
            NodeContent::Path { .. } => acc.push_str("path\n"),
            NodeContent::Text { .. } => acc.push_str("text\n"),
            NodeContent::Image { src, .. } => {
                acc.push_str("image:");
                acc.push_str(src);
                acc.push('\n');
            }
            NodeContent::Video { src, .. } => {
                acc.push_str("video:");
                acc.push_str(src);
                acc.push('\n');
            }
            NodeContent::Pointer { events, .. } => {
                acc.push_str("pointer:");
                if let Some(e) = events {
                    acc.push_str(e);
                }
                acc.push('\n');
            }
            NodeContent::Spotlight { .. } => acc.push_str("spotlight\n"),
            NodeContent::UiStates { states, .. } => {
                acc.push_str(&format!("ui_states:{}\n", states.len()));
            }
            NodeContent::Use { def, .. } => {
                acc.push_str("use:");
                acc.push_str(def);
                acc.push('\n');
            }
            NodeContent::Repeat { def, .. } => {
                acc.push_str("repeat:");
                if let Some(d) = def {
                    acc.push_str(d);
                }
                acc.push('\n');
            }
            NodeContent::Svg { src, .. } => {
                acc.push_str("svg:");
                acc.push_str(src);
                acc.push('\n');
            }
            NodeContent::Lottie { src, .. } => {
                acc.push_str("lottie:");
                acc.push_str(src);
                acc.push('\n');
            }
            NodeContent::Code { language, .. } => {
                acc.push_str("code:");
                if let Some(l) = language {
                    acc.push_str(l);
                }
                acc.push('\n');
            }
            NodeContent::Qr { .. } => acc.push_str("qr\n"),
            NodeContent::Captions { src, .. } => {
                acc.push_str("captions:");
                if let Some(s) = src {
                    acc.push_str(s);
                }
                acc.push('\n');
            }
            NodeContent::Gpu { op, .. } => {
                acc.push_str("gpu:");
                acc.push_str(op);
                acc.push('\n');
            }
        }
    }
}

fn resolve_sfx_spec(
    spec: &SfxSpec,
    ptr: &str,
    scene_seed: u64,
    sfx_counts: &mut HashMap<String, u64>,
    auto_vary_default: Option<f64>,
) -> Result<(String, SfxParams), ExpandError> {
    let mut params = spec.to_params();
    finalize_sfx_params(&mut params, ptr, scene_seed, sfx_counts, auto_vary_default)
}

fn finalize_sfx_params(
    params: &mut SfxParams,
    ptr: &str,
    scene_seed: u64,
    sfx_counts: &mut HashMap<String, u64>,
    auto_vary_default: Option<f64>,
) -> Result<(String, SfxParams), ExpandError> {
    if let Some(ref raw) = params.preset.clone() {
        let canonical = canonical_sfx_name(raw).ok_or_else(|| ExpandError::TemplateError {
            pointer: ptr.to_string(),
            message: format!(
                "unknown sfx preset `{raw}`; run `kino sfx --list` or `kino schema sfx`"
            ),
        })?;
        params.preset = Some(canonical.to_string());
    }
    validate_sfx_params(params).map_err(|e| ExpandError::TemplateError {
        pointer: ptr.to_string(),
        message: e.to_string(),
    })?;

    let src_label = if let Some(ref p) = params.preset {
        format!("sfx:{p}")
    } else if let Some(ref syn) = params.synth {
        format!("sfx:synth:{}", syn.wave.to_ascii_lowercase())
    } else {
        "sfx:layered".to_string()
    };

    let is_atmo = params
        .preset
        .as_deref()
        .map(is_atmosphere_preset)
        .unwrap_or(false);

    let locked = params.seed.is_some() || params.vary.is_some_and(|v| v <= 0.0);
    if !locked {
        let video_preset_seed = mix64(scene_seed ^ fnv1a_64(src_label.as_bytes()));
        params.video_seed = Some(video_preset_seed);

        let count = sfx_counts.entry(src_label.clone()).or_insert(0);
        let occ = *count;
        *count += 1;

        if occ == 0 {
            params.seed = Some(video_preset_seed);
        } else {
            params.seed = Some(mix64(
                video_preset_seed ^ occ.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            ));
            if params.vary.is_none() {
                let hit_vary = auto_vary_default.unwrap_or(if is_atmo { 0.30 } else { 0.45 });
                params.vary = Some(hit_vary);
            }
        }
    }

    Ok((src_label, params.clone()))
}

fn resolve_audio(
    tr: &AudioTrack,
    idx: usize,
    markers: &MarkerTable,
    time_base: f64,
    scope_dur: f64,
    ptr: &str,
    scene_seed: u64,
    sfx_counts: &mut HashMap<String, u64>,
) -> Result<ResolvedAudioTrack, ExpandError> {
    let mut params_opt = tr.sfx_params();
    let is_procedural = params_opt.is_some();

    let resolved_out = match &tr.time_out {
        Some(spec) => Some(
            time_base
                + markers.eval(spec).map_err(|err| ExpandError::Time {
                    pointer: format!("{ptr}/out"),
                    err,
                })?,
        ),
        None => None,
    };

    let mut time_in = match &tr.time_in {
        Some(spec) => {
            time_base
                + markers.eval(spec).map_err(|err| ExpandError::Time {
                    pointer: format!("{ptr}/in"),
                    err,
                })?
        }
        None => time_base,
    };

    if let Some(ref mut p) = params_opt {
        if let Some(t_out) = resolved_out {
            let is_atmo = p
                .preset
                .as_deref()
                .map(is_atmosphere_preset)
                .unwrap_or(false);
            if p.duration.is_none() && is_atmo && t_out > time_in {
                p.duration = Some((t_out - time_in).clamp(0.1, 60.0));
            }
        }
    }

    let (src, sfx_params) = if let Some(mut p) = params_opt {
        let (label, finalized) =
            finalize_sfx_params(&mut p, &format!("{ptr}/sfx"), scene_seed, sfx_counts, None)?;
        if tr.time_in.is_none() {
            if let Some(peak_spec) = &tr.peak_at {
                let peak_t = time_base
                    + markers.eval(peak_spec).map_err(|err| ExpandError::Time {
                        pointer: format!("{ptr}/peak_at"),
                        err,
                    })?;
                let (_, peak_s) = sfx_params_duration_and_peak(&finalized);
                time_in = (peak_t - peak_s).max(0.0);
            }
        }
        (label, Some(finalized))
    } else {
        (tr.src.clone().unwrap_or_default(), None)
    };

    let duration = match resolved_out {
        Some(t_out) => Some((t_out - time_in).max(0.0)),
        None => {
            if is_procedural {
                None
            } else {
                Some(((time_base + scope_dur) - time_in).max(0.0))
            }
        }
    };
    let volume = match &tr.volume {
        Some(a) => a.resolve(markers, time_base).map_err(|err| ExpandError::Time {
            pointer: format!("{ptr}/volume"),
            err,
        })?,
        None => ResolvedAnim::Static(1.0),
    };
    let gain_db = match &tr.gain_db {
        Some(a) => Some(a.resolve(markers, time_base).map_err(|err| ExpandError::Time {
            pointer: format!("{ptr}/gain_db"),
            err,
        })?),
        None => None,
    };
    let bus = tr.bus.clone().or_else(|| {
        if is_procedural {
            Some("sfx".to_string())
        } else {
            None
        }
    });
    Ok(ResolvedAudioTrack {
        id: tr.id.clone().unwrap_or_else(|| format!("audio_{idx}")),
        src,
        sfx_params,
        bus,
        time_in,
        duration,
        trim_in: tr.trim_in,
        volume,
        gain_db,
        fade_in: tr.fade_in,
        fade_out: tr.fade_out,
        rate: tr.rate,
        pointer_event: false,
    })
}

struct ExpandCtx<'a> {
    scene: &'a Scene,
    stage_nodes: &'a [Node],
    markers: &'a MarkerTable,
    camera_zoom: Option<ResolvedAnim<f64>>,
    auto_counter: usize,
    used_ids: HashSet<String>,
    requires_gpu: bool,
    click_times: Vec<f64>,
    extra_audio: Vec<ResolvedAudioTrack>,
    stage_start: f64,
    scene_seed: u64,
    sfx_counts: HashMap<String, u64>,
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
            NodeContent::Lottie { .. } => "lottie",
            NodeContent::Code { .. } => "code",
            NodeContent::Qr { .. } => "qr",
            NodeContent::Captions { .. } => "captions",
            NodeContent::WindowFrame { .. } => "window",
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
                to,
                morph,
                kind,
                sides,
                radius,
                inner_radius,
                points,
                fill,
                fill_rule,
                stroke,
                dash,
                dash_offset,
                trim_start,
                trim_end,
                cap,
                join,
                rough,
                boil,
                feather,
                texture,
                texture_amount,
                texture_scale,
                texture_angle,
                texture_color,
            } => ResolvedContent::Path {
                d: d.clone(),
                to: to.clone(),
                morph: resolve_opt_f64(morph, local, time_offset, &format!("{pointer}/morph"))?,
                kind: kind.clone(),
                sides: *sides,
                radius: *radius,
                inner_radius: *inner_radius,
                points: points.clone(),
                fill: fill.clone(),
                fill_rule: fill_rule.clone(),
                stroke: stroke.clone(),
                dash: dash.clone(),
                dash_offset: resolve_opt_f64(
                    dash_offset,
                    local,
                    time_offset,
                    &format!("{pointer}/dash_offset"),
                )?,
                trim_start: resolve_opt_f64(
                    trim_start,
                    local,
                    time_offset,
                    &format!("{pointer}/trim_start"),
                )?,
                trim_end: resolve_opt_f64(
                    trim_end,
                    local,
                    time_offset,
                    &format!("{pointer}/trim_end"),
                )?,
                cap: cap.clone(),
                join: join.clone(),
                rough: *rough,
                boil: *boil,
                feather: *feather,
                texture: texture.clone(),
                texture_amount: *texture_amount,
                texture_scale: *texture_scale,
                texture_angle: *texture_angle,
                texture_color: texture_color.clone(),
            },
            NodeContent::Text {
                text,
                font,
                size,
                weight,
                style,
                color,
                stroke,
                dash,
                dash_offset,
                align,
                line_height,
                tracking,
                features,
                variations,
                axes,
                markup,
                em_color,
                em_font,
                em_weight,
                em_style,
                em_size,
                em_highlight,
                em_underline,
                em_underline_color,
                em_rise,
                em_draw,
                glyphs,
                reveal,
                reveal_softness,
                reveal_offset,
                on_path,
                path_offset,
                number,
                decimals,
                thousands,
                prefix,
                suffix,
                scramble,
                scramble_chars,
                skim,
            } => {
                let mut resolved_axes = BTreeMap::new();
                for (tag, anim) in axes {
                    resolved_axes.insert(
                        tag.clone(),
                        anim.resolve(local, time_offset).map_err(|err| ExpandError::Time {
                            pointer: format!("{pointer}/axes/{tag}"),
                            err,
                        })?,
                    );
                }
                ResolvedContent::Text {
                    text: text.clone(),
                    font: font.clone(),
                    size: *size,
                    weight: resolve_opt_f64(weight, local, time_offset, &format!("{pointer}/weight"))?,
                    style: style.clone(),
                    color: color.clone(),
                    stroke: stroke.clone(),
                    dash: dash.clone(),
                    dash_offset: resolve_opt_f64(
                        dash_offset,
                        local,
                        time_offset,
                        &format!("{pointer}/dash_offset"),
                    )?,
                    align: *align,
                    line_height: line_height.unwrap_or(1.2),
                    tracking: resolve_opt_f64(
                        tracking,
                        local,
                        time_offset,
                        &format!("{pointer}/tracking"),
                    )?,
                    features: features.clone(),
                    variations: variations.clone(),
                    axes: resolved_axes,
                    markup: *markup,
                    em_color: em_color.clone(),
                    em_font: em_font.clone(),
                    em_weight: *em_weight,
                    em_style: em_style.clone(),
                    em_size: *em_size,
                    em_highlight: em_highlight.clone(),
                    em_underline: *em_underline,
                    em_underline_color: em_underline_color.clone(),
                    em_rise: *em_rise,
                    em_draw: resolve_opt_f64(
                        em_draw,
                        local,
                        time_offset,
                        &format!("{pointer}/em_draw"),
                    )?,
                    glyphs: match glyphs {
                        Some(g) => Some(resolve_glyphs(g, local, time_offset, pointer)?),
                        None => None,
                    },
                    reveal: resolve_opt_f64(
                        reveal,
                        local,
                        time_offset,
                        &format!("{pointer}/reveal"),
                    )?,
                    reveal_softness: *reveal_softness,
                    reveal_offset: *reveal_offset,
                    on_path: on_path.clone(),
                    path_offset: resolve_opt_f64(
                        path_offset,
                        local,
                        time_offset,
                        &format!("{pointer}/path_offset"),
                    )?,
                    number: resolve_opt_f64(
                        number,
                        local,
                        time_offset,
                        &format!("{pointer}/number"),
                    )?,
                    decimals: *decimals,
                    thousands: thousands.clone(),
                    prefix: prefix.clone(),
                    suffix: suffix.clone(),
                    scramble: resolve_opt_f64(
                        scramble,
                        local,
                        time_offset,
                        &format!("{pointer}/scramble"),
                    )?,
                    scramble_chars: scramble_chars.clone(),
                    skim: *skim,
                }
            }
            NodeContent::Image { src, fit, filter } => {
                let resolved_filter = filter.unwrap_or_default();
                if resolved_filter == ImageFilter::Nearest {
                    self.requires_gpu = true;
                }
                ResolvedContent::Image {
                    src: src.clone(),
                    fit: *fit,
                    filter: resolved_filter,
                }
            }
            NodeContent::Video {
                src,
                fit,
                filter,
                trim_in,
                speed,
                loop_video,
                time,
            } => {
                let resolved_filter = filter.unwrap_or_default();
                if resolved_filter == ImageFilter::Nearest {
                    self.requires_gpu = true;
                }
                ResolvedContent::Video {
                    src: src.clone(),
                    fit: *fit,
                    filter: resolved_filter,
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
                }
            }
            NodeContent::Pointer {
                style,
                size,
                fill,
                stroke,
                position,
                waypoints,
                clicks,
                drags,
                events,
                click_sfx,
                key_sfx,
                click_ring_color,
                click_ring_radius,
                click_ring_duration,
                shadow,
                constant_screen_size,
            } => {
                let clip_events = if let Some(ev_name) = events {
                    Some(self.scene.events.get(ev_name).ok_or_else(|| {
                        ExpandError::TemplateError {
                            pointer: format!("{pointer}/events"),
                            message: format!(
                                "unknown events clip `{ev_name}`; define it in `events` or `events_file`"
                            ),
                        }
                    })?)
                } else {
                    None
                };

                let (event_trim_in, event_speed) = if let Some(ev) = clip_events {
                    let (_, ti, sp) =
                        resolve_event_mapper(self.stage_nodes, self.scene, ev, node.box_spec.as_ref());
                    (ti, sp)
                } else {
                    (0.0, 1.0)
                };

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
                            self.stage_nodes,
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
                } else if let Some(ev) = clip_events {
                    let (mapper, trim_in, speed) =
                        resolve_event_mapper(self.stage_nodes, self.scene, ev, node.box_spec.as_ref());
                    let vp = ev
                        .viewport
                        .unwrap_or([self.scene.canvas.width, self.scene.canvas.height]);
                    let has_box = node
                        .box_spec
                        .as_ref()
                        .is_some_and(|b| b.width.is_some() && b.height.is_some());
                    let origin = if has_box {
                        [0.0, 0.0]
                    } else {
                        container_origin(self.stage_nodes, self.scene, &|n| {
                            n.id == node.id
                                && matches!(&n.content, NodeContent::Pointer { events: e, .. } if e == events)
                        })
                        .unwrap_or([0.0, 0.0])
                    };
                    let map_pt = |pt: [f64; 2]| match mapper {
                        Some((rect, fit)) => {
                            let [x, y] = map_event_pos_to_rect(pt, vp, rect, fit);
                            [x - origin[0], y - origin[1]]
                        }
                        None => pt,
                    };
                    resolve_clip_waypoints(&ev.waypoints, time_in, trim_in, speed, [0.0, 0.0], map_pt)
                } else if let Some(p) = position {
                    p.resolve(local, time_offset).map_err(|err| ExpandError::Time {
                        pointer: format!("{pointer}/position"),
                        err,
                    })?
                } else {
                    ResolvedAnim::Static([0.0, 0.0])
                };

                let default_ring_color = click_ring_color
                    .clone()
                    .unwrap_or_else(|| "#2F6FE0".to_string());
                let default_ring_radius = click_ring_radius.unwrap_or(size * 1.4);
                let default_ring_dur = click_ring_duration.unwrap_or(0.42);
                let mut click_times: Vec<(f64, String, f64, f64, Option<SfxSpec>)> = Vec::new();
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
                            .unwrap_or_else(|| default_ring_color.clone()),
                        cl.ring_radius.unwrap_or(default_ring_radius),
                        cl.duration.unwrap_or(default_ring_dur),
                        cl.sfx.clone().or_else(|| click_sfx.clone()),
                    ));
                }
                if clicks.is_empty() {
                    if let Some(ev) = clip_events {
                        for ec in &ev.clicks {
                            if ec.t < event_trim_in - 1e-4 {
                                continue;
                            }
                            click_times.push((
                                time_in + (ec.t - event_trim_in) / event_speed,
                                default_ring_color.clone(),
                                default_ring_radius,
                                default_ring_dur,
                                click_sfx.clone(),
                            ));
                        }
                    }
                }

                for (ci, &(ct, _, _, _, ref sfx_opt)) in click_times.iter().enumerate() {
                    if ct >= time_in && ct < time_out && !node.hidden {
                        self.click_times.push(self.stage_start + ct);
                    }
                    if let Some(sfx_spec) = sfx_opt {
                        let (src_label, params) = resolve_sfx_spec(
                            sfx_spec,
                            &format!("{pointer}/click_sfx"),
                            self.scene_seed,
                            &mut self.sfx_counts,
                            Some(0.48),
                        )?;
                        self.extra_audio.push(ResolvedAudioTrack {
                            id: format!("{id}_click_sfx_{ci}"),
                            src: src_label,
                            sfx_params: Some(params),
                            bus: Some("sfx".to_string()),
                            time_in: (self.stage_start + ct - 0.015).max(0.0),
                            duration: None,
                            trim_in: 0.0,
                            volume: ResolvedAnim::Static(0.72),
                            gain_db: None,
                            fade_in: 0.0,
                            fade_out: 0.0,
                            rate: 1.0,
                            pointer_event: true,
                        });
                    }
                }

                if let (Some(ksfx), Some(ev)) = (key_sfx, clip_events) {
                    for (ki, ek) in ev.keys.iter().enumerate() {
                        if ek.t < event_trim_in - 1e-4 {
                            continue;
                        }
                        let (src_label, params) = resolve_sfx_spec(
                            ksfx,
                            &format!("{pointer}/key_sfx"),
                            self.scene_seed,
                            &mut self.sfx_counts,
                            Some(0.58),
                        )?;
                        self.extra_audio.push(ResolvedAudioTrack {
                            id: format!("{id}_key_sfx_{ki}"),
                            src: src_label,
                            sfx_params: Some(params),
                            bus: Some("sfx".to_string()),
                            time_in: (self.stage_start
                                + time_in
                                + (ek.t - event_trim_in) / event_speed
                                - 0.01)
                                .max(0.0),
                            duration: None,
                            trim_in: 0.0,
                            volume: ResolvedAnim::Static(0.45),
                            gain_db: None,
                            fade_in: 0.0,
                            fade_out: 0.0,
                            rate: 1.0,
                            pointer_event: true,
                        });
                    }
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
                if drags.is_empty() {
                    if let Some(ev) = clip_events {
                        for ed in &ev.drags {
                            if ed.to > ed.from && ed.to > event_trim_in {
                                let t0 = time_in + ((ed.from - event_trim_in).max(0.0)) / event_speed;
                                let t1 = time_in + (ed.to - event_trim_in) / event_speed;
                                if t1 > t0 {
                                    drag_ranges.push((t0, t1));
                                }
                            }
                        }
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
                for &(ct, _, _, _, _) in &click_times {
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
                    for &(ct, _, _, _, _) in &click_times {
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
                for (ci, (ct, rcol, rrad, rdur, _)) in click_times.into_iter().enumerate() {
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
                let style_key = style.trim().to_ascii_lowercase();
                if style_key != "none" {
                    let k = s / 28.0;
                    let (cursor_content, anchor, bx, by) = match style_key.as_str() {
                        "dot" => (
                            ResolvedContent::Ellipse {
                                fill: Some(crate::scene::FillSpec::Color(fill.clone())),
                                stroke: Some(crate::scene::StrokeSpec {
                                    color: stroke.clone(),
                                    width: 2.5,
                                }),
                            },
                            [0.5, 0.5],
                            -s * 0.5,
                            -s * 0.5,
                        ),
                        "ring" => (
                            ResolvedContent::Ellipse {
                                fill: None,
                                stroke: Some(crate::scene::StrokeSpec {
                                    color: fill.clone(),
                                    width: (3.0 * k).max(2.0),
                                }),
                            },
                            [0.5, 0.5],
                            -s * 0.5,
                            -s * 0.5,
                        ),
                        "crosshair" => {
                            let h = s * 0.5;
                            let d = format!(
                                "M{:.2} 0 L{:.2} {:.2} M0 {:.2} L{:.2} {:.2}",
                                h, h, s, h, s, h
                            );
                            (
                                default_path_content(
                                    d,
                                    None,
                                    Some(crate::scene::StrokeSpec {
                                        color: fill.clone(),
                                        width: (2.2 * k).max(1.5),
                                    }),
                                    Some("round".to_string()),
                                    Some("round".to_string()),
                                ),
                                [0.5, 0.5],
                                -h,
                                -h,
                            )
                        }
                        "hand" => {
                            let d = format!(
                                "M{:.2} {:.2} L{:.2} {:.2} C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} L{:.2} {:.2} C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} L{:.2} {:.2} C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} Z",
                                9.5 * k, 1.5 * k,
                                9.5 * k, 13.5 * k,
                                9.5 * k, 13.5 * k, 6.2 * k, 11.2 * k, 4.4 * k, 12.6 * k,
                                2.8 * k, 14.2 * k,
                                9.2 * k, 23.0 * k,
                                10.6 * k, 25.4 * k, 13.4 * k, 26.5 * k, 16.5 * k, 26.5 * k,
                                20.5 * k, 26.5 * k,
                                23.5 * k, 26.5 * k, 25.0 * k, 23.8 * k, 25.0 * k, 20.4 * k,
                                25.0 * k, 12.5 * k,
                                25.0 * k, 10.2 * k, 22.0 * k, 9.8 * k, 20.8 * k, 11.4 * k,
                                19.6 * k, 9.4 * k,
                                16.8 * k, 10.2 * k,
                                15.6 * k, 8.6 * k, 13.5 * k, 8.8 * k, 13.5 * k, 11.0 * k,
                            );
                            (
                                default_path_content(
                                    d,
                                    Some(crate::scene::FillSpec::Color(fill.clone())),
                                    Some(crate::scene::StrokeSpec {
                                        color: stroke.clone(),
                                        width: (2.0 * k).max(1.5),
                                    }),
                                    Some("round".to_string()),
                                    Some("round".to_string()),
                                ),
                                [0.34, 0.05],
                                -9.5 * k,
                                -1.5 * k,
                            )
                        }
                        _ => {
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
                            (
                                default_path_content(
                                    d,
                                    Some(crate::scene::FillSpec::Color(fill.clone())),
                                    Some(crate::scene::StrokeSpec {
                                        color: stroke.clone(),
                                        width: (2.2 * k).max(1.5),
                                    }),
                                    Some("round".to_string()),
                                    Some("round".to_string()),
                                ),
                                [0.0, 0.0],
                                0.0,
                                0.0,
                            )
                        }
                    };

                    let glyph_id = self.next_id(Some(&format!("{id}_glyph")), "glyph");
                    let glyph_effects = if shadow.unwrap_or(true) {
                        vec![ResolvedEffect::DropShadow {
                            color: "#000000".to_string(),
                            offset: [0.0, 3.0],
                            opacity: 0.38,
                            radius: 6.0,
                        }]
                    } else {
                        Vec::new()
                    };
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
                        effects: glyph_effects,
                        content: cursor_content,
                    });
                }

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
                            self.stage_nodes,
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
                        resolve_target_rect(tgt, self.scene, self.stage_nodes, &format!("{pointer}/target"))?;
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
                            filter: ImageFilter::Linear,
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
            NodeContent::Lottie { src, loop_anim } => ResolvedContent::Lottie {
                src: src.clone(),
                loop_anim: *loop_anim,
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
                        content: default_path_content(
                            d,
                            Some(crate::scene::FillSpec::Color(fg.clone())),
                            None,
                            None,
                            None,
                        ),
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
                    default_path_content(
                        d,
                        Some(crate::scene::FillSpec::Color(fg.clone())),
                        None,
                        None,
                        None,
                    )
                }
            }
            NodeContent::Captions {
                src,
                words,
                style,
                font,
                size,
                weight,
                color,
                highlight,
                spoken,
                highlight_background,
                background,
                uppercase,
                tracking,
                max_lines,
                line_height,
                align,
                safe,
                linger,
            } => ResolvedContent::Captions {
                src: src.clone(),
                words: words.clone(),
                style: style.clone(),
                font: font.clone(),
                size: *size,
                weight: *weight,
                color: color.clone(),
                highlight: highlight.clone(),
                spoken: spoken.clone(),
                highlight_background: highlight_background.clone(),
                background: background.clone(),
                uppercase: *uppercase,
                tracking: *tracking,
                max_lines: *max_lines,
                line_height: *line_height,
                align: *align,
                safe: safe.clone(),
                linger: *linger,
            },
            NodeContent::WindowFrame {
                title,
                title_font,
                chrome,
                bar_height,
                bar_color,
                title_color,
                separator_color,
                dot_colors,
                border_color,
                border_width,
                radius,
                shadow,
                children,
            } => {
                let bspec = node.box_spec.clone().unwrap_or_default();
                let w = bspec.width.unwrap_or(self.scene.canvas.width as f64 * 0.86);
                let h = bspec.height.unwrap_or(self.scene.canvas.height as f64 * 0.82);
                let chrome_mode = chrome.as_deref().unwrap_or("macos");
                let has_bar = chrome_mode != "none";
                let bh = if has_bar {
                    bar_height.unwrap_or(38.0).max(0.0)
                } else {
                    0.0
                };
                let rad = radius.unwrap_or(16.0);
                let content_h = (h - bh).max(1.0);

                let mut inner_children = Vec::new();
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
                        &mut inner_children,
                    )?;
                }
                for ch in &mut inner_children {
                    if ch.box_spec.width.is_none()
                        && ch.box_spec.height.is_none()
                        && matches!(
                            ch.content,
                            ResolvedContent::Video { .. }
                                | ResolvedContent::Image { .. }
                                | ResolvedContent::Group { .. }
                        )
                    {
                        ch.box_spec.x = Some(0.0);
                        ch.box_spec.y = Some(0.0);
                        ch.box_spec.width = Some(w);
                        ch.box_spec.height = Some(content_h);
                    }
                }

                let mut frame_children: Vec<ResolvedNode> = Vec::new();
                let body_id = self.next_id(Some(&format!("{id}_body")), "window_body");
                frame_children.push(ResolvedNode {
                    id: body_id,
                    pointer: format!("{pointer}/children"),
                    time_in,
                    time_out,
                    box_spec: BoxSpec {
                        x: Some(0.0),
                        y: Some(bh),
                        width: Some(w),
                        height: Some(content_h),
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
                    fill_parent: false,
                    effects: Vec::new(),
                    content: ResolvedContent::Group {
                        layout: None,
                        fill: None,
                        stroke: None,
                        radius: None,
                        glass: None,
                        clip: true,
                        children: inner_children,
                    },
                });

                if has_bar {
                    let bar_id = self.next_id(Some(&format!("{id}_bar")), "window_bar");
                    frame_children.push(ResolvedNode {
                        id: bar_id,
                        pointer: format!("{pointer}/bar_color"),
                        time_in,
                        time_out,
                        box_spec: BoxSpec {
                            x: Some(0.0),
                            y: Some(0.0),
                            width: Some(w),
                            height: Some(bh),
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
                        fill_parent: false,
                        effects: Vec::new(),
                        content: ResolvedContent::Rect {
                            fill: Some(crate::scene::FillSpec::Color(
                                bar_color
                                    .clone()
                                    .unwrap_or_else(|| "#161A22".to_string()),
                            )),
                            stroke: None,
                            radius: None,
                        },
                    });
                    let sep_id = self.next_id(Some(&format!("{id}_sep")), "window_sep");
                    frame_children.push(ResolvedNode {
                        id: sep_id,
                        pointer: format!("{pointer}/bar_height"),
                        time_in,
                        time_out,
                        box_spec: BoxSpec {
                            x: Some(0.0),
                            y: Some((bh - 1.0).max(0.0)),
                            width: Some(w),
                            height: Some(1.0),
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
                        fill_parent: false,
                        effects: Vec::new(),
                        content: ResolvedContent::Rect {
                            fill: Some(crate::scene::FillSpec::Color(
                                separator_color
                                    .clone()
                                    .unwrap_or_else(|| "#FFFFFF16".to_string()),
                            )),
                            stroke: None,
                            radius: None,
                        },
                    });

                    if chrome_mode == "macos" || chrome_mode == "macos_mono" {
                        let dot_d = (bh * 0.32).clamp(9.0, 14.0);
                        let dot_y = (bh - dot_d) * 0.5;
                        let cols: [String; 3] = if let Some(custom) = dot_colors {
                            custom.clone()
                        } else if chrome_mode == "macos_mono" {
                            [
                                "#94A3B855".to_string(),
                                "#94A3B855".to_string(),
                                "#94A3B855".to_string(),
                            ]
                        } else {
                            [
                                "#FF5F56".to_string(),
                                "#FFBD2E".to_string(),
                                "#27C93F".to_string(),
                            ]
                        };
                        for (di, col) in cols.iter().enumerate() {
                            let dot_id = self.next_id(Some(&format!("{id}_dot_{di}")), "window_dot");
                            frame_children.push(ResolvedNode {
                                id: dot_id,
                                pointer: format!("{pointer}/chrome"),
                                time_in,
                                time_out,
                                box_spec: BoxSpec {
                                    x: Some(16.0 + di as f64 * (dot_d + 8.0)),
                                    y: Some(dot_y),
                                    width: Some(dot_d),
                                    height: Some(dot_d),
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
                                fill_parent: false,
                                effects: Vec::new(),
                                content: ResolvedContent::Ellipse {
                                    fill: Some(crate::scene::FillSpec::Color(col.clone())),
                                    stroke: None,
                                },
                            });
                        }
                    } else if chrome_mode == "windows" {
                        let ctrl_col = title_color
                            .clone()
                            .unwrap_or_else(|| "#94A3B8".to_string());
                        let ctrl_y = (bh - 10.0) * 0.5;
                        for (wi, offset_r) in [78.0_f64, 48.0, 20.0].iter().enumerate() {
                            let ctrl_id = self.next_id(Some(&format!("{id}_win_ctrl_{wi}")), "window_ctrl");
                            let content = if wi == 0 {
                                ResolvedContent::Rect {
                                    fill: Some(crate::scene::FillSpec::Color(ctrl_col.clone())),
                                    stroke: None,
                                    radius: None,
                                }
                            } else {
                                ResolvedContent::Rect {
                                    fill: None,
                                    stroke: Some(crate::scene::StrokeSpec {
                                        color: ctrl_col.clone(),
                                        width: 1.5,
                                    }),
                                    radius: None,
                                }
                            };
                            frame_children.push(ResolvedNode {
                                id: ctrl_id,
                                pointer: format!("{pointer}/chrome"),
                                time_in,
                                time_out,
                                box_spec: BoxSpec {
                                    x: Some((w - offset_r).max(0.0)),
                                    y: Some(if wi == 0 { ctrl_y + 5.0 } else { ctrl_y }),
                                    width: Some(10.0),
                                    height: Some(if wi == 0 { 1.5 } else { 10.0 }),
                                    flex_grow: None,
                                    align_self: None,
                                },
                                opacity: ResolvedAnim::Static(0.75),
                                transform: None,
                                blend: crate::scene::BlendMode::Normal,
                                mask: None,
                                depth: None,
                                hidden: false,
                                synthetic_scale: false,
                                fill_parent: false,
                                effects: Vec::new(),
                                content,
                            });
                        }
                    }

                    if let Some(t) = title.as_ref().filter(|s| !s.trim().is_empty()) {
                        let short_edge = self.scene.canvas.width.min(self.scene.canvas.height) as f64;
                        let min_legible = (short_edge * 0.016).ceil().max(16.0);
                        let tsize = (bh * 0.44).clamp(min_legible, (min_legible + 4.0).max(22.0));
                        let tid = self.next_id(Some(&format!("{id}_title")), "window_title");
                        frame_children.push(ResolvedNode {
                            id: tid,
                            pointer: format!("{pointer}/title"),
                            time_in,
                            time_out,
                            box_spec: BoxSpec {
                                x: Some(0.0),
                                y: Some(((bh - tsize * 1.2) * 0.5).max(0.0)),
                                width: Some(w),
                                height: Some(tsize * 1.2),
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
                            fill_parent: false,
                            effects: Vec::new(),
                            content: ResolvedContent::Text {
                                text: t.clone(),
                                font: Some(
                                    title_font
                                        .clone()
                                        .unwrap_or_else(|| "ultrafast:sans".to_string()),
                                ),
                                size: tsize,
                                weight: Some(ResolvedAnim::Static(500.0)),
                                style: None,
                                color: title_color
                                    .clone()
                                    .unwrap_or_else(|| "#CBD5E1".to_string()),
                                stroke: None,
                                dash: None,
                                dash_offset: None,
                                align: TextAlign::Center,
                                line_height: 1.2,
                                tracking: None,
                                features: None,
                                variations: None,
                                axes: BTreeMap::new(),
                                markup: None,
                                em_color: None,
                                em_font: None,
                                em_weight: None,
                                em_style: None,
                                em_size: None,
                                em_highlight: None,
                                em_underline: None,
                                em_underline_color: None,
                                em_rise: None,
                                em_draw: None,
                                glyphs: None,
                                reveal: None,
                                reveal_softness: None,
                                reveal_offset: None,
                                on_path: None,
                                path_offset: None,
                                number: None,
                                decimals: None,
                                thousands: None,
                                prefix: None,
                                suffix: None,
                                scramble: None,
                                scramble_chars: None,
                                skim: true,
                            },
                        });
                    }
                }

                if shadow.unwrap_or(true)
                    && !effects
                        .iter()
                        .any(|e| matches!(e, ResolvedEffect::DropShadow { .. }))
                {
                    effects.push(ResolvedEffect::DropShadow {
                        color: "#000000".to_string(),
                        offset: [0.0, 24.0],
                        opacity: 0.45,
                        radius: 44.0,
                    });
                }

                ResolvedContent::Group {
                    layout: None,
                    fill: Some(crate::scene::FillSpec::Color(
                        bar_color
                            .clone()
                            .unwrap_or_else(|| "#0F131A".to_string()),
                    )),
                    stroke: Some(crate::scene::StrokeSpec {
                        color: border_color
                            .clone()
                            .unwrap_or_else(|| "#FFFFFF1F".to_string()),
                        width: border_width.unwrap_or(1.5),
                    }),
                    radius: Some(rad),
                    glass: None,
                    clip: true,
                    children: frame_children,
                }
            }
            NodeContent::Gpu { op, params, inputs } => {
                self.requires_gpu = true;
                let resolved_params = resolve_gpu_params(
                    params,
                    local,
                    time_offset,
                    &format!("{pointer}/params"),
                )?;
                ResolvedContent::Gpu {
                    op: op.clone(),
                    params: resolved_params,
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
        } else if matches!(node.content, NodeContent::WindowFrame { .. })
            && resolved_box.width.is_none()
            && resolved_box.height.is_none()
            && resolved_box.flex_grow.is_none()
        {
            let w = self.scene.canvas.width as f64 * 0.86;
            let h = self.scene.canvas.height as f64 * 0.82;
            resolved_box.x.get_or_insert((self.scene.canvas.width as f64 - w) * 0.5);
            resolved_box.y.get_or_insert((self.scene.canvas.height as f64 - h) * 0.5);
            resolved_box.width = Some(w);
            resolved_box.height = Some(h);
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

fn resolve_gpu_params(
    params: &BTreeMap<String, Value>,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
) -> Result<BTreeMap<String, Value>, ExpandError> {
    let mut out = BTreeMap::new();
    for (k, v) in params {
        let resolved = resolve_gpu_value(v, markers, time_offset, &format!("{pointer}/{k}"))?;
        out.insert(k.clone(), resolved);
    }
    Ok(out)
}

fn is_kino_keyframe_array(arr: &[Value]) -> bool {
    !arr.is_empty()
        && arr.iter().all(|item| {
            item.as_object().is_some_and(|obj| {
                obj.contains_key("t")
                    && obj.contains_key("v")
                    && obj
                        .keys()
                        .all(|k| matches!(k.as_str(), "t" | "v" | "ease" | "ease_in"))
            })
        })
}

fn is_uf_keys_object(obj: &serde_json::Map<String, Value>) -> bool {
    obj.get("keys")
        .and_then(Value::as_array)
        .is_some_and(|keys| !keys.is_empty())
        && obj
            .keys()
            .all(|k| matches!(k.as_str(), "keys" | "interp" | "repeat" | "space"))
}

fn resolve_gpu_time(
    t_val: &Value,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
    strict: bool,
) -> Result<Value, ExpandError> {
    if let Some(num) = t_val.as_f64() {
        return Ok(serde_json::json!(num + time_offset));
    }
    if let Some(raw) = t_val.as_str() {
        let trimmed = raw.trim();
        let must_resolve = strict || trimmed.contains('@');
        match markers.eval_shifted(&TimeSpec::Expr(trimmed.to_string()), time_offset) {
            Ok(secs) => return Ok(serde_json::json!(secs)),
            Err(err) if must_resolve => {
                return Err(ExpandError::Time {
                    pointer: pointer.to_string(),
                    err,
                });
            }
            Err(_) => return Ok(t_val.clone()),
        }
    }
    if strict {
        return Err(ExpandError::Time {
            pointer: pointer.to_string(),
            err: TimeError::InvalidExpr(t_val.to_string()),
        });
    }
    Ok(t_val.clone())
}

fn resolve_gpu_value(
    val: &Value,
    markers: &MarkerTable,
    time_offset: f64,
    pointer: &str,
) -> Result<Value, ExpandError> {
    match val {
        Value::Array(arr) if is_kino_keyframe_array(arr) => {
            let mut keys = Vec::with_capacity(arr.len());
            for (idx, item) in arr.iter().enumerate() {
                let mut obj = item.as_object().cloned().unwrap_or_default();
                if let Some(t_val) = obj.get("t").cloned() {
                    let resolved_t = resolve_gpu_time(
                        &t_val,
                        markers,
                        time_offset,
                        &format!("{pointer}/{idx}/t"),
                        true,
                    )?;
                    obj.insert("t".to_string(), resolved_t);
                }
                keys.push(Value::Object(obj));
            }
            Ok(serde_json::json!({ "keys": keys }))
        }
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for (idx, item) in arr.iter().enumerate() {
                out.push(resolve_gpu_value(
                    item,
                    markers,
                    time_offset,
                    &format!("{pointer}/{idx}"),
                )?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) if is_uf_keys_object(map) => {
            let mut out = map.clone();
            if let Some(Value::Array(keys)) = map.get("keys") {
                let mut resolved_keys = Vec::with_capacity(keys.len());
                for (idx, item) in keys.iter().enumerate() {
                    match item {
                        Value::Object(kobj) if kobj.contains_key("t") => {
                            let mut next = kobj.clone();
                            if let Some(t_val) = kobj.get("t") {
                                let resolved_t = resolve_gpu_time(
                                    t_val,
                                    markers,
                                    time_offset,
                                    &format!("{pointer}/keys/{idx}/t"),
                                    false,
                                )?;
                                next.insert("t".to_string(), resolved_t);
                            }
                            resolved_keys.push(Value::Object(next));
                        }
                        Value::Array(tuple) if (2..=4).contains(&tuple.len()) => {
                            let mut next = tuple.clone();
                            next[0] = resolve_gpu_time(
                                &tuple[0],
                                markers,
                                time_offset,
                                &format!("{pointer}/keys/{idx}/0"),
                                false,
                            )?;
                            resolved_keys.push(Value::Array(next));
                        }
                        other => resolved_keys.push(other.clone()),
                    }
                }
                out.insert("keys".to_string(), Value::Array(resolved_keys));
            }
            Ok(Value::Object(out))
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(
                    k.clone(),
                    resolve_gpu_value(v, markers, time_offset, &format!("{pointer}/{k}"))?,
                );
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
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
        EffectSpec::StrokeOutline { color, width } => Ok(ResolvedEffect::StrokeOutline {
            color: color.clone(),
            width: width.resolve(markers, time_offset).map_err(|err| {
                ExpandError::Time {
                    pointer: format!("{pointer}/width"),
                    err,
                }
            })?,
        }),
        EffectSpec::Repeater {
            count,
            dx,
            dy,
            rotate,
            scale,
            cx,
            cy,
            fade,
        } => Ok(ResolvedEffect::Repeater {
            count: *count,
            dx: dx.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/dx"),
                err,
            })?,
            dy: dy.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/dy"),
                err,
            })?,
            rotate: rotate.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/rotate"),
                err,
            })?,
            scale: scale.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/scale"),
                err,
            })?,
            cx: *cx,
            cy: *cy,
            fade: *fade,
        }),
        EffectSpec::Tint { dark, light } => Ok(ResolvedEffect::Tint {
            dark: dark.clone(),
            light: light.clone(),
        }),
        EffectSpec::Invert { amount } => Ok(ResolvedEffect::Invert {
            amount: amount.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/amount"),
                err,
            })?,
        }),
        EffectSpec::Threshold { level, softness } => Ok(ResolvedEffect::Threshold {
            level: level.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/level"),
                err,
            })?,
            softness: *softness,
        }),
        EffectSpec::Levels {
            in_black,
            in_white,
            gamma,
            out_black,
            out_white,
        } => Ok(ResolvedEffect::Levels {
            in_black: *in_black,
            in_white: *in_white,
            gamma: *gamma,
            out_black: *out_black,
            out_white: *out_white,
        }),
        EffectSpec::Wave {
            amplitude,
            wavelength,
            phase,
            direction,
        } => Ok(ResolvedEffect::Wave {
            amplitude: amplitude.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/amplitude"),
                err,
            })?,
            wavelength: wavelength.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/wavelength"),
                err,
            })?,
            phase: phase.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/phase"),
                err,
            })?,
            direction: *direction,
        }),
        EffectSpec::Twirl {
            center,
            radius,
            angle,
        } => Ok(ResolvedEffect::Twirl {
            center: *center,
            radius: *radius,
            angle: angle.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/angle"),
                err,
            })?,
        }),
        EffectSpec::ChromaKey {
            color,
            tolerance,
            softness,
            spill,
        } => Ok(ResolvedEffect::ChromaKey {
            color: color.clone(),
            tolerance: *tolerance,
            softness: *softness,
            spill: *spill,
        }),
        EffectSpec::DotMatrix { cell, color } => Ok(ResolvedEffect::DotMatrix {
            cell: *cell,
            color: color.clone(),
        }),
        EffectSpec::LightLeak {
            intensity,
            speed,
            color,
        } => Ok(ResolvedEffect::LightLeak {
            intensity: *intensity,
            speed: *speed,
            color: color.clone(),
        }),
        EffectSpec::LensFlare {
            x,
            y,
            intensity,
            color,
        } => Ok(ResolvedEffect::LensFlare {
            x: x.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/x"),
                err,
            })?,
            y: y.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                pointer: format!("{pointer}/y"),
                err,
            })?,
            intensity: *intensity,
            color: color.clone(),
        }),
        EffectSpec::Grade { look, amount } => Ok(ResolvedEffect::Grade {
            look: *look,
            amount: *amount,
        }),
    }
}

fn default_path_content(
    d: String,
    fill: Option<crate::scene::FillSpec>,
    stroke: Option<crate::scene::StrokeSpec>,
    cap: Option<String>,
    join: Option<String>,
) -> ResolvedContent {
    ResolvedContent::Path {
        d,
        to: None,
        morph: None,
        kind: None,
        sides: None,
        radius: None,
        inner_radius: None,
        points: None,
        fill,
        fill_rule: None,
        stroke,
        dash: None,
        dash_offset: None,
        trim_start: None,
        trim_end: None,
        cap,
        join,
        rough: None,
        boil: None,
        feather: None,
        texture: None,
        texture_amount: None,
        texture_scale: None,
        texture_angle: None,
        texture_color: None,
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
        scale: match &g.scale {
            Some(a) => {
                let resolved = a.resolve(markers, time_offset).map_err(|err| ExpandError::Time {
                    pointer: format!("{pointer}/glyphs/scale"),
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
