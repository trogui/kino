use kino_core::check::parse_hex_rgb;
use kino_core::curve::{Ease, NamedEase, ResolvedAnim, ResolvedKeyframe};
use kino_core::layout::{compute_layout, project_25d_corners, strip_text_markup, LayoutMap, RectBox};
use kino_core::scene::{
    BlendMode, FillSpec, GradientKind, GradientSpec, ImageFilter, ImageFit, MaskMode,
    ResolvedCamera, ResolvedContent, ResolvedEffect, ResolvedNode, ResolvedScene, StrokeSpec,
    TextAlign, TransitionKind,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub fn compile_to_ultrafast(scene: &ResolvedScene) -> Value {
    compile_to_ultrafast_with_sources(scene).0
}

pub fn compile_to_ultrafast_with_sources(
    scene: &ResolvedScene,
) -> (Value, BTreeMap<String, (String, String)>) {
    let layout = compute_layout(scene);
    let mut compiler = Compiler {
        scene,
        layout: &layout,
        stage_duration: scene.canvas.duration,
        nodes: Map::new(),
        compiled_ids: BTreeMap::new(),
        raw_gpu_ids: BTreeMap::new(),
        node_sources: BTreeMap::new(),
        current_source: None,
        pending_inputs: Vec::new(),
        seq: 0,
    };
    let doc = compiler.compile();
    (doc, compiler.node_sources)
}

struct Compiler<'a> {
    scene: &'a ResolvedScene,
    layout: &'a LayoutMap,
    stage_duration: f64,
    nodes: Map<String, Value>,
    compiled_ids: BTreeMap<String, String>,
    raw_gpu_ids: BTreeMap<String, String>,
    node_sources: BTreeMap<String, (String, String)>,
    current_source: Option<(String, String)>,
    pending_inputs: Vec<(String, String, String, bool)>,
    seq: usize,
}

impl<'a> Compiler<'a> {
    fn fresh(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}_{}", self.seq)
    }

    fn insert(&mut self, id: String, node: Value) -> String {
        if let Some(src) = &self.current_source {
            self.node_sources.insert(id.clone(), src.clone());
        }
        self.nodes.insert(id.clone(), node);
        id
    }

    fn compile(&mut self) -> Value {
        let mut format = json!({
            "width": self.scene.canvas.width,
            "height": self.scene.canvas.height,
            "fps": self.scene.canvas.fps,
            "duration": self.scene.canvas.duration,
        });
        if let Some(mb) = &self.scene.canvas.motion_blur {
            format["motion_blur"] = json!({
                "samples": mb.samples,
                "shutter": mb.shutter,
            });
        }

        let mut acc = if !self.scene.shots.is_empty() {
            let mut seq_items = Vec::with_capacity(self.scene.shots.len());
            let mut cursor = 0.0;
            for (idx, shot) in self.scene.shots.iter().enumerate() {
                let bg = shot
                    .background
                    .as_ref()
                    .or(self.scene.canvas.background.as_ref());
                let src = self.compile_stage(
                    bg,
                    &shot.nodes,
                    shot.camera.as_ref(),
                    shot.duration,
                    &format!("shot_{}", shot.id),
                );
                let mut item = Map::new();
                item.insert("source".to_string(), json!(src));
                if idx > 0 || shot.start > 1e-4 || shot.over {
                    if (shot.start - cursor).abs() > 1e-4 || shot.over {
                        item.insert("start".to_string(), json!(shot.start));
                    }
                }
                item.insert("duration".to_string(), json!(shot.duration));
                if shot.over {
                    item.insert("over".to_string(), json!(true));
                }
                if let Some(tr) = &shot.transition {
                    if tr.kind != TransitionKind::Cut {
                        item.insert("transition".to_string(), json!(transition_kind_str(tr.kind)));
                        item.insert("transition_time".to_string(), json!(tr.duration));
                        if let Some(dir) = tr.direction {
                            item.insert("direction".to_string(), json!(dir));
                        }
                        if let Some(soft) = tr.softness {
                            item.insert("softness".to_string(), json!(soft));
                        }
                        if let Some(col) = &tr.color {
                            item.insert("color".to_string(), json!(col));
                        }
                    }
                }
                seq_items.push(Value::Object(item));
                if !shot.over {
                    cursor = shot.start + shot.duration;
                }
            }
            let seq_id = self.fresh("sequence");
            self.insert(
                seq_id,
                json!({
                    "op": "sequence",
                    "items": seq_items,
                }),
            )
        } else {
            self.compile_stage(
                self.scene.canvas.background.as_ref(),
                &self.scene.nodes,
                self.scene.camera.as_ref(),
                self.scene.canvas.duration,
                "stage",
            )
        };

        if !self.scene.hud.is_empty() {
            self.stage_duration = self.scene.canvas.duration;
            for node in &self.scene.hud {
                acc = self.compile_and_composite_node(node, acc);
            }
        }

        let pending = std::mem::take(&mut self.pending_inputs);
        for (uf_id, port, kino_target, prefer_raw_gpu) in pending {
            let resolved = if prefer_raw_gpu {
                self.raw_gpu_ids
                    .get(&kino_target)
                    .or_else(|| self.compiled_ids.get(&kino_target))
                    .cloned()
            } else {
                self.compiled_ids.get(&kino_target).cloned()
            };
            if let Some(resolved_id) = resolved {
                if let Some(node_obj) = self.nodes.get_mut(&uf_id).and_then(Value::as_object_mut) {
                    if let Some(inputs_obj) =
                        node_obj.get_mut("inputs").and_then(Value::as_object_mut)
                    {
                        inputs_obj.insert(port, Value::String(resolved_id));
                    }
                }
            }
        }

        let sfx_dir = std::env::temp_dir().join("kino_sfx");
        for track in &self.scene.audio {
            let src_path = if let Some(ref params) = track.sfx_params {
                kino_core::materialize_sfx_params_wav(params, &sfx_dir)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| track.src.clone())
            } else if track.src.starts_with("sfx:") {
                kino_core::materialize_sfx_wav(&track.src, &sfx_dir)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| track.src.clone())
            } else {
                track.src.clone()
            };
            let mut params = Map::new();
            params.insert("src".to_string(), json!(src_path));
            params.insert("from".to_string(), json!(track.time_in));
            if let Some(dur) = track.duration {
                params.insert("duration".to_string(), json!(dur));
            }
            if track.trim_in > 0.0 {
                params.insert("start".to_string(), json!(track.trim_in));
            }
            params.insert("gain".to_string(), anim_f64_to_uf(&track.volume));
            if let Some(gdb) = &track.gain_db {
                params.insert("gain_db".to_string(), anim_f64_to_uf(gdb));
            }
            if track.fade_in > 0.0 {
                params.insert("fade_in".to_string(), json!(track.fade_in));
            }
            if track.fade_out > 0.0 {
                params.insert("fade_out".to_string(), json!(track.fade_out));
            }
            if (track.rate - 1.0).abs() > 1e-4 {
                params.insert("rate".to_string(), json!(track.rate));
            }
            if let Some(bus) = &track.bus {
                params.insert("bus".to_string(), json!(bus));
            }
            let aid = self.fresh(&track.id);
            self.insert(aid, json!({ "op": "audio", "params": Value::Object(params) }));
        }

        let mut doc = Map::new();
        doc.insert("version".to_string(), json!(1));
        doc.insert("format".to_string(), format);
        doc.insert("output".to_string(), json!(acc));
        if let Some(cues) = &self.scene.cues {
            let mut co = Map::new();
            if let Some(src) = &cues.src {
                co.insert("src".to_string(), json!(src));
            }
            if !cues.names.is_empty() {
                co.insert("names".to_string(), json!(cues.names));
            }
            if !co.is_empty() {
                doc.insert("cues".to_string(), Value::Object(co));
            }
        }
        if let Some(mix) = &self.scene.mix {
            let mut mo = Map::new();
            if let Some(l) = mix.loudness {
                mo.insert("loudness".to_string(), json!(l));
            }
            if let Some(tp) = mix.true_peak {
                let safe_tp = if tp >= -1.2 { tp - 0.5 } else { tp };
                mo.insert("true_peak".to_string(), json!(safe_tp));
            }
            for (name, bus) in &mix.buses {
                let mut bo = Map::new();
                if let Some(g) = bus.gain_db {
                    bo.insert("gain_db".to_string(), json!(g));
                }
                if let Some(l) = bus.loudness {
                    bo.insert("loudness".to_string(), json!(l));
                }
                if let Some(d) = &bus.duck {
                    let mut dk = Map::new();
                    dk.insert("under".to_string(), json!(d.under));
                    if let Some(by) = d.by {
                        dk.insert("by".to_string(), json!(by));
                    }
                    if let Some(att) = d.attack {
                        dk.insert("attack".to_string(), json!(att));
                    }
                    if let Some(rel) = d.release {
                        dk.insert("release".to_string(), json!(rel));
                    }
                    bo.insert("duck".to_string(), Value::Object(dk));
                }
                mo.insert(name.clone(), Value::Object(bo));
            }
            let track_buses = self.scene.audio.iter().filter_map(|t| t.bus.as_ref());
            let duck_buses = mix.buses.values().filter_map(|b| b.duck.as_ref().map(|d| &d.under));
            for name in track_buses.chain(duck_buses) {
                mo.entry(name.clone()).or_insert_with(|| json!({}));
            }
            if !mo.is_empty() {
                doc.insert("mix".to_string(), Value::Object(mo));
            }
        }
        doc.insert("nodes".to_string(), Value::Object(self.nodes.clone()));
        Value::Object(doc)
    }

    fn compile_stage(
        &mut self,
        background: Option<&FillSpec>,
        nodes: &[ResolvedNode],
        camera: Option<&ResolvedCamera>,
        stage_duration: f64,
        prefix: &str,
    ) -> String {
        self.stage_duration = stage_duration;
        let canvas_box = RectBox {
            x: 0.0,
            y: 0.0,
            width: self.scene.canvas.width as f64,
            height: self.scene.canvas.height as f64,
        };

        let bg_name = if prefix == "stage" {
            "bg".to_string()
        } else {
            self.fresh(&format!("{prefix}_bg"))
        };
        let bg_id = match background {
            Some(FillSpec::Color(c)) => self.insert(
                bg_name,
                json!({ "op": "solid", "params": { "color": c } }),
            ),
            Some(FillSpec::Gradient(g)) => self.emit_gradient(&bg_name, g, canvas_box),
            None => self.insert(
                bg_name,
                json!({ "op": "solid", "params": { "color": "#000000" } }),
            ),
        };

        let use_scene2d = nodes.iter().any(|n| !n.hidden && n.depth.is_some())
            || camera.map(|c| c.uses_camera2d()).unwrap_or(false);

        if use_scene2d {
            let mut items = vec![json!({ "source": bg_id, "parallax": 0.0 })];
            let mut prior_layers = vec![bg_id.clone()];
            for node in nodes {
                let has_glass = matches!(
                    &node.content,
                    ResolvedContent::Group { glass: Some(_), .. }
                );
                let uses_backdrop = matches!(
                    &node.content,
                    ResolvedContent::Gpu { inputs, .. } if inputs.values().any(|v| v == "$backdrop")
                ) || matches!(
                    &node.content,
                    ResolvedContent::Gpu { op, inputs, .. }
                        if inputs.is_empty() && matches!(op.as_str(), "glass_pane" | "film_look")
                );
                let backdrop_ref = if has_glass || uses_backdrop {
                    if prior_layers.len() == 1 {
                        prior_layers[0].clone()
                    } else {
                        let bid = self.fresh("backdrop");
                        self.insert(
                            bid,
                            json!({
                                "op": "over",
                                "inputs": prior_layers,
                                "params": { "space": "srgb" }
                            }),
                        )
                    }
                } else {
                    prior_layers.last().cloned().unwrap_or_else(|| bg_id.clone())
                };

                let glass_cutout = if !node.hidden {
                    if let ResolvedContent::Group {
                        glass: Some(glass),
                        radius,
                        ..
                    } = &node.content
                    {
                        let rect = self.node_rect(node);
                        let gp = self.emit_glass_pane(node, rect, glass, *radius, &backdrop_ref);
                        let matte_id = self.fresh(&format!("{}_glass_matte", node.id));
                        let mut matte = self.insert(
                            matte_id,
                            json!({
                                "op": "shape",
                                "params": {
                                    "kind": "rect",
                                    "color": "#ffffff",
                                    "center": rect.center(),
                                    "size": [rect.width, rect.height],
                                    "radius": radius.unwrap_or(24.0),
                                }
                            }),
                        );
                        if let Some(tr) = &node.transform {
                            matte = self.apply_transform_node(matte, rect, tr, node.time_in, node.time_out, &format!("{}_gm", node.id));
                        }
                        let mask_id = self.fresh(&format!("{}_glass_cut", node.id));
                        let mut cut = self.insert(
                            mask_id,
                            json!({
                                "op": "mask",
                                "inputs": { "source": gp, "matte": matte },
                                "params": { "mode": "alpha" }
                            }),
                        );
                        let needs_opacity = match &node.opacity {
                            ResolvedAnim::Static(v) => (*v - 1.0).abs() > 1e-4,
                            ResolvedAnim::Keys(_) => true,
                        };
                        if needs_opacity {
                            let op_id = self.fresh(&format!("{}_glass_op", node.id));
                            cut = self.insert(
                                op_id,
                                json!({
                                    "op": "opacity",
                                    "inputs": { "source": cut },
                                    "params": { "opacity": anim_f64_to_uf(&node.opacity) }
                                }),
                            );
                        }
                        Some(cut)
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some(mut layer) = self.compile_node(node, &backdrop_ref) {
                    if node.hidden {
                        continue;
                    }
                    if let Some(cut) = glass_cutout {
                        let comb_id = self.fresh(&format!("{}_glass_comb", node.id));
                        layer = self.insert(
                            comb_id,
                            json!({
                                "op": "over",
                                "inputs": { "fg": layer, "bg": cut },
                                "params": { "space": "srgb" }
                            }),
                        );
                    }
                    let full_window =
                        node.time_in <= 1e-6 && node.time_out >= stage_duration - 1e-6;
                    if !full_window {
                        let gid = self.fresh(&format!("{}_win", node.id));
                        layer = self.insert(
                            gid,
                            json!({
                                "op": "group",
                                "inputs": { "source": layer },
                                "timing": { "in": node.time_in, "out": node.time_out }
                            }),
                        );
                    }
                    let mut item = json!({
                        "source": layer,
                        "parallax": node.depth.unwrap_or(1.0),
                    });
                    if node.blend != BlendMode::Normal {
                        item["mode"] = json!(blend_mode_str(node.blend));
                    }
                    items.push(item);
                    prior_layers.push(layer);
                }
            }
            let world_id = self.fresh(&format!("{prefix}_world"));
            let world = self.insert(
                world_id,
                json!({
                    "op": "scene2d",
                    "items": items,
                }),
            );
            let cx = self.scene.canvas.width as f64 * 0.5;
            let cy = self.scene.canvas.height as f64 * 0.5;
            let mut cam_params = Map::new();
            if let Some(cam) = camera {
                if let Some(p) = &cam.pan {
                    cam_params.insert("look".to_string(), anim_vec2_shifted_to_uf(p, [cx, cy]));
                }
                if let Some(z) = &cam.zoom {
                    cam_params.insert("zoom".to_string(), anim_f64_to_uf(z));
                }
                if let Some(r) = &cam.rotation {
                    cam_params.insert("roll".to_string(), anim_f64_to_uf(r));
                }
                if let Some(d) = cam.drift {
                    cam_params.insert("drift".to_string(), json!(d));
                }
                if let Some(s) = &cam.shake {
                    cam_params.insert("shake".to_string(), anim_f64_to_uf(s));
                }
                if let Some(seed) = cam.seed {
                    cam_params.insert("seed".to_string(), json!(seed));
                }
                if let Some(h) = &cam.haze {
                    cam_params.insert("haze".to_string(), json!(h));
                }
                if let Some(ha) = cam.haze_amount {
                    cam_params.insert("haze_amount".to_string(), json!(ha));
                }
                if let Some(f) = &cam.focus {
                    cam_params.insert("focus".to_string(), anim_f64_to_uf(f));
                }
                if let Some(ap) = &cam.aperture {
                    cam_params.insert("aperture".to_string(), anim_f64_to_uf(ap));
                }
            }
            let cam_id = self.fresh(&format!("{prefix}_camera2d"));
            let mut out = self.insert(
                cam_id,
                json!({
                    "op": "camera2d",
                    "inputs": { "scene": world },
                    "params": Value::Object(cam_params),
                }),
            );
            if let Some(cam) = camera {
                for eff in &cam.effects {
                    out = self.apply_effect(&out, eff, &format!("{prefix}_camera"));
                }
            }
            out
        } else {
            let mut acc = bg_id;
            for node in nodes {
                acc = self.compile_and_composite_node(node, acc);
            }
            if let Some(cam) = camera {
                let cx = self.scene.canvas.width as f64 * 0.5;
                let cy = self.scene.canvas.height as f64 * 0.5;
                if cam.pan.is_some() || cam.zoom.is_some() || cam.rotation.is_some() {
                    let mut params = Map::new();
                    params.insert("anchor".to_string(), json!([cx, cy]));
                    let pos = match &cam.pan {
                        Some(p) => anim_vec2_camera_pan_zoom_to_uf(
                            p,
                            cam.zoom.as_ref(),
                            [cx, cy],
                            stage_duration,
                            self.scene.canvas.fps,
                        ),
                        None => json!([cx, cy]),
                    };
                    params.insert("position".to_string(), pos);
                    if let Some(z) = &cam.zoom {
                        params.insert("scale".to_string(), anim_f64_to_uf(z));
                    }
                    if let Some(r) = &cam.rotation {
                        params.insert("rotation".to_string(), anim_f64_negated_to_uf(r));
                    }
                    let cam_id = self.fresh(&format!("{prefix}_camera_xf"));
                    acc = self.insert(
                        cam_id,
                        json!({
                            "op": "transform",
                            "inputs": { "source": acc },
                            "params": Value::Object(params),
                        }),
                    );
                }
                for eff in &cam.effects {
                    acc = self.apply_effect(&acc, eff, &format!("{prefix}_camera"));
                }
            }
            acc
        }
    }

    fn emit_glass_pane(
        &mut self,
        node: &ResolvedNode,
        rect: RectBox,
        glass: &kino_core::scene::GlassSpec,
        radius: Option<f64>,
        source: &str,
    ) -> String {
        let center = rect.center();
        let gp_id = self.fresh(&format!("{}_glass", node.id));
        let mut gp_params = Map::new();
        let (x_val, y_val) = match node.transform.as_ref().and_then(|t| t.translate.as_ref()) {
            Some(tr) => (
                anim_vec2_axis_shifted_to_uf(tr, 0, center[0]),
                anim_vec2_axis_shifted_to_uf(tr, 1, center[1]),
            ),
            None => (json!(center[0]), json!(center[1])),
        };
        let (w_val, h_val) = match node.transform.as_ref().and_then(|t| t.scale.as_ref()) {
            Some(sc) => (
                anim_vec2_axis_scaled_to_uf(sc, 0, rect.width),
                anim_vec2_axis_scaled_to_uf(sc, 1, rect.height),
            ),
            None => (json!(rect.width), json!(rect.height)),
        };
        gp_params.insert("x".to_string(), x_val);
        gp_params.insert("y".to_string(), y_val);
        gp_params.insert("width".to_string(), w_val);
        gp_params.insert("height".to_string(), h_val);
        gp_params.insert("radius".to_string(), json!(radius.unwrap_or(24.0)));
        gp_params.insert("frost".to_string(), json!(glass.frost));
        gp_params.insert("bend".to_string(), json!(glass.bend));
        gp_params.insert("bevel".to_string(), json!(glass.bevel));
        gp_params.insert("lift".to_string(), json!(glass.lift));

        let gp_node = json!({
            "op": "glass_pane",
            "inputs": { "source": source },
            "params": Value::Object(gp_params)
        });
        self.insert(gp_id, gp_node)
    }

    fn apply_transform_node(
        &mut self,
        current: String,
        rect: RectBox,
        tr: &kino_core::scene::ResolvedTransform,
        time_in: f64,
        time_out: f64,
        prefix: &str,
    ) -> String {
        if tr.has_perspective_3d() && rect.width > 0.5 && rect.height > 0.5 {
            let corners_val = compile_25d_corners(
                rect,
                tr,
                time_in,
                time_out,
                self.scene.canvas.fps,
            );
            let cp_id = self.fresh(&format!("{prefix}_cp"));
            self.insert(
                cp_id,
                json!({
                    "op": "corner_pin",
                    "inputs": { "source": current },
                    "params": {
                        "source_rect": [rect.x, rect.y, rect.width, rect.height],
                        "corners": corners_val,
                    },
                }),
            )
        } else {
            let ax = rect.x + rect.width * tr.anchor[0];
            let ay = rect.y + rect.height * tr.anchor[1];
            let mut params = Map::new();
            params.insert("anchor".to_string(), json!([ax, ay]));
            let pos = match &tr.translate {
                Some(anim) => anim_vec2_shifted_to_uf(anim, [ax, ay]),
                None => json!([ax, ay]),
            };
            params.insert("position".to_string(), pos);
            if let Some(scale) = &tr.scale {
                params.insert("scale".to_string(), anim_vec2_to_uf(scale));
            }
            if let Some(rot) = &tr.rotation {
                params.insert("rotation".to_string(), anim_f64_to_uf(rot));
            }
            if let Some(skew) = &tr.skew {
                params.insert("skew".to_string(), anim_f64_to_uf(skew));
            }
            let xf_id = self.fresh(&format!("{prefix}_xf"));
            self.insert(
                xf_id,
                json!({
                    "op": "transform",
                    "inputs": { "source": current },
                    "params": Value::Object(params),
                }),
            )
        }
    }

    fn compile_and_composite_node(&mut self, node: &ResolvedNode, mut acc: String) -> String {
        if let ResolvedContent::Group {
            glass: Some(glass),
            radius,
            ..
        } = &node.content
        {
            let rect = self.node_rect(node);
            let gp = self.emit_glass_pane(node, rect, glass, *radius, &acc);
            let needs_opacity = match &node.opacity {
                ResolvedAnim::Static(v) => (*v - 1.0).abs() > 1e-4,
                ResolvedAnim::Keys(_) => true,
            };
            let full_window =
                node.time_in <= 1e-6 && node.time_out >= self.stage_duration - 1e-6;
            if needs_opacity || !full_window {
                let mut blend_over = json!({
                    "op": "over",
                    "inputs": { "fg": gp, "bg": acc },
                    "params": {
                        "opacity": anim_f64_to_uf(&node.opacity),
                        "space": "srgb"
                    }
                });
                if !full_window {
                    blend_over["timing"] = json!({ "in": node.time_in, "out": node.time_out });
                }
                let over_id = self.fresh(&format!("{}_glass_over", node.id));
                acc = self.insert(over_id, blend_over);
            } else {
                acc = gp;
            }
        }

        if let Some(layer) = self.compile_node(node, &acc) {
            if !node.hidden {
                acc = self.composite_over(
                    &acc,
                    &layer,
                    node.blend,
                    node.time_in,
                    node.time_out,
                    &node.id,
                );
            }
        }
        acc
    }

    fn node_rect(&self, node: &ResolvedNode) -> RectBox {
        self.layout.boxes.get(&node.id).copied().unwrap_or(RectBox {
            x: 0.0,
            y: 0.0,
            width: self.scene.canvas.width as f64,
            height: self.scene.canvas.height as f64,
        })
    }

    fn compile_node(&mut self, node: &ResolvedNode, backdrop_ref: &str) -> Option<String> {
        let prev_source = self
            .current_source
            .replace((node.id.clone(), node.pointer.clone()));
        let res = self.compile_node_inner(node, backdrop_ref);
        self.current_source = prev_source;
        res
    }

    fn compile_node_inner(&mut self, node: &ResolvedNode, backdrop_ref: &str) -> Option<String> {
        let rect = self.node_rect(node);

        let mut current = match &node.content {
            ResolvedContent::Group {
                fill,
                stroke,
                radius,
                clip,
                children,
                ..
            } => {
                let mut acc = if fill.is_some() || stroke.is_some() {
                    self.emit_rect_shape(&node.id, rect, fill.as_ref(), stroke.as_ref(), *radius)
                } else {
                    let id = self.fresh("empty");
                    self.insert(
                        id,
                        json!({ "op": "solid", "params": { "color": [0.0, 0.0, 0.0, 0.0] } }),
                    )
                };

                for child in children {
                    acc = self.compile_and_composite_node(child, acc);
                }

                if *clip && rect.width > 0.0 && rect.height > 0.0 {
                    if let Some(r) = radius.filter(|&r| r > 0.0) {
                        let matte_id = self.fresh(&format!("{}_clip_matte", node.id));
                        let matte = self.insert(
                            matte_id,
                            json!({
                                "op": "shape",
                                "params": {
                                    "kind": "rect",
                                    "color": "#ffffff",
                                    "center": rect.center(),
                                    "size": [rect.width, rect.height],
                                    "radius": r,
                                }
                            }),
                        );
                        let clip_id = self.fresh(&format!("{}_clip", node.id));
                        acc = self.insert(
                            clip_id,
                            json!({
                                "op": "mask",
                                "inputs": { "source": acc, "matte": matte },
                                "params": { "mode": "alpha" }
                            }),
                        );
                    } else {
                        let clip_id = self.fresh(&format!("{}_clip", node.id));
                        acc = self.insert(
                            clip_id,
                            json!({
                                "op": "crop",
                                "inputs": { "source": acc },
                                "params": {
                                    "rect": [rect.x, rect.y, rect.width, rect.height],
                                    "softness": 1.0,
                                }
                            }),
                        );
                    }
                }
                acc
            }
            ResolvedContent::Rect {
                fill,
                stroke,
                radius,
            } => self.emit_rect_shape(&node.id, rect, fill.as_ref(), stroke.as_ref(), *radius),
            ResolvedContent::Ellipse { fill, stroke } => {
                self.emit_ellipse_shape(&node.id, rect, fill.as_ref(), stroke.as_ref())
            }
            ResolvedContent::Path {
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
            } => {
                let mut params = Map::new();
                if !d.is_empty() {
                    params.insert("d".to_string(), json!(d));
                }
                if let Some(t) = to {
                    params.insert("to".to_string(), json!(t));
                }
                if let Some(m) = morph {
                    params.insert("morph".to_string(), anim_f64_to_uf(m));
                }
                if let Some(k) = kind {
                    params.insert("kind".to_string(), json!(k));
                    if rect.width > 0.5 && rect.height > 0.5 {
                        params.insert("center".to_string(), json!(rect.center()));
                        if radius.is_none() && matches!(k.as_str(), "star" | "polygon" | "circle") {
                            params.insert("radius".to_string(), json!(rect.width.min(rect.height) * 0.5));
                        }
                    }
                } else {
                    params.insert("position".to_string(), json!([rect.x, rect.y]));
                }
                if let Some(s) = sides {
                    params.insert("sides".to_string(), json!(s));
                }
                if let Some(r) = radius {
                    params.insert("radius".to_string(), json!(r));
                }
                if let Some(ir) = inner_radius {
                    params.insert("inner_radius".to_string(), json!(ir));
                }
                if let Some(pts) = points {
                    params.insert("points".to_string(), json!(pts));
                }
                if let Some(fr) = fill_rule {
                    params.insert("fill_rule".to_string(), json!(fr));
                }
                if let Some(da) = dash {
                    params.insert("dash".to_string(), json!(da));
                }
                if let Some(doff) = dash_offset {
                    params.insert("dash_offset".to_string(), anim_f64_to_uf(doff));
                }
                if let Some(ts) = trim_start {
                    params.insert("trim_start".to_string(), anim_f64_to_uf(ts));
                }
                if let Some(te) = trim_end {
                    params.insert("trim_end".to_string(), anim_f64_to_uf(te));
                }
                if let Some(c) = cap {
                    params.insert("cap".to_string(), json!(c));
                }
                if let Some(j) = join {
                    params.insert("join".to_string(), json!(j));
                }
                if let Some(r) = rough {
                    params.insert("rough".to_string(), json!(r));
                }
                if let Some(b) = boil {
                    params.insert("boil".to_string(), json!(b));
                }
                if let Some(f) = feather {
                    params.insert("feather".to_string(), json!(f));
                }
                if let Some(tex) = texture {
                    params.insert("texture".to_string(), json!(tex));
                }
                if let Some(ta) = texture_amount {
                    params.insert("texture_amount".to_string(), json!(ta));
                }
                if let Some(ts) = texture_scale {
                    params.insert("texture_scale".to_string(), json!(ts));
                }
                if let Some(tang) = texture_angle {
                    params.insert("texture_angle".to_string(), json!(tang));
                }
                if let Some(tc) = texture_color {
                    params.insert("texture_color".to_string(), json!(tc));
                }

                match fill {
                    Some(FillSpec::Gradient(g)) => {
                        let grad_rect = if rect.width > 0.5 && rect.height > 0.5 {
                            rect
                        } else {
                            RectBox {
                                x: 0.0,
                                y: 0.0,
                                width: self.scene.canvas.width as f64,
                                height: self.scene.canvas.height as f64,
                            }
                        };
                        let grad = self.emit_gradient(&format!("{}_grad", node.id), g, grad_rect);
                        let mut matte_params = params.clone();
                        matte_params.insert("color".to_string(), json!("#ffffff"));
                        let matte_id = self.fresh(&format!("{}_matte", node.id));
                        let matte = self.insert(
                            matte_id,
                            json!({ "op": "path", "params": Value::Object(matte_params) }),
                        );
                        let mask_id = self.fresh(&format!("{}_fill", node.id));
                        let mut layer = self.insert(
                            mask_id,
                            json!({
                                "op": "mask",
                                "inputs": { "source": grad, "matte": matte },
                                "params": { "mode": "alpha" }
                            }),
                        );
                        if let Some(s) = stroke {
                            let mut st_params = params;
                            st_params.insert("color".to_string(), json!(s.color));
                            st_params.insert("stroke".to_string(), json!(s.width));
                            let st_id = self.fresh(&format!("{}_stroke", node.id));
                            let st_node = self.insert(
                                st_id,
                                json!({ "op": "path", "params": Value::Object(st_params) }),
                            );
                            let over_id = self.fresh(&format!("{}_stroked", node.id));
                            layer = self.insert(
                                over_id,
                                json!({
                                    "op": "over",
                                    "inputs": { "fg": st_node, "bg": layer },
                                    "params": { "space": "srgb" }
                                }),
                            );
                        }
                        layer
                    }
                    Some(FillSpec::Color(f)) => {
                        if let Some(s) = stroke {
                            params.insert("color".to_string(), json!(f));
                            params.insert("stroke".to_string(), json!(s.width));
                            params.insert("stroke_color".to_string(), json!(s.color));
                        } else {
                            params.insert("color".to_string(), json!(f));
                        }
                        let id = self.fresh(&node.id);
                        self.insert(id, json!({ "op": "path", "params": Value::Object(params) }))
                    }
                    None => {
                        if let Some(s) = stroke {
                            params.insert("color".to_string(), json!(s.color));
                            params.insert("stroke".to_string(), json!(s.width));
                        } else {
                            params.insert("color".to_string(), json!("#ffffff"));
                        }
                        let id = self.fresh(&node.id);
                        self.insert(id, json!({ "op": "path", "params": Value::Object(params) }))
                    }
                }
            }
            ResolvedContent::Text {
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
                let mut params = Map::new();
                if !text.is_empty() {
                    params.insert("text".to_string(), json!(text));
                }
                params.insert(
                    "font".to_string(),
                    json!(font.as_deref().unwrap_or("ultrafast:sans")),
                );
                params.insert("size".to_string(), json!(size));
                params.insert("color".to_string(), json!(color));
                params.insert("line_height".to_string(), json!(line_height));
                params.insert("valign".to_string(), json!("top"));
                params.insert("skim".to_string(), json!(skim));
                if let Some(st) = style {
                    params.insert("style".to_string(), json!(st));
                }

                let (align_str, px) = match align {
                    TextAlign::Left => ("left", rect.x),
                    TextAlign::Center => ("center", rect.x + rect.width * 0.5),
                    TextAlign::Right => ("right", rect.x + rect.width),
                };
                params.insert("align".to_string(), json!(align_str));
                if on_path.is_none() {
                    params.insert("position".to_string(), json!([px, rect.y]));
                    let weight_at_in = weight.as_ref().map(|w| w.eval(node.time_in)).unwrap_or(400.0);
                    let tracking_at_in = tracking.as_ref().map(|t| t.eval(node.time_in)).unwrap_or(0.0);
                    let wraps = node.box_spec.width.is_some()
                        || kino_core::layout::estimate_line_count(
                            text,
                            font.as_deref(),
                            *size,
                            *line_height,
                            rect.width + 1.0,
                            tracking_at_in,
                            weight_at_in,
                        ) > text.split('\n').count();
                    if rect.width > 0.0 && number.is_none() && wraps {
                        params.insert("width".to_string(), json!(rect.width));
                    }
                } else {
                    params.insert("position".to_string(), json!([rect.x, rect.y]));
                }

                if let Some(w) = weight {
                    params.insert("weight".to_string(), anim_f64_to_uf(w));
                }
                if let Some(tr) = tracking {
                    params.insert("tracking".to_string(), anim_f64_to_uf(tr));
                }
                if let Some(feat) = features {
                    params.insert("features".to_string(), json!(feat));
                }
                if let Some(var) = variations {
                    params.insert("variations".to_string(), json!(var));
                }
                for (tag, anim) in axes {
                    params.insert(format!("axis_{tag}"), anim_f64_to_uf(anim));
                }
                if let Some(m) = markup {
                    params.insert("markup".to_string(), json!(m));
                }
                if let Some(ec) = em_color {
                    params.insert("em_color".to_string(), json!(ec));
                }
                if let Some(ef) = em_font {
                    params.insert("em_font".to_string(), json!(ef));
                }
                if let Some(ew) = em_weight {
                    params.insert("em_weight".to_string(), json!(ew));
                }
                if let Some(es) = em_style {
                    params.insert("em_style".to_string(), json!(es));
                }
                if let Some(esz) = em_size {
                    params.insert("em_size".to_string(), json!(esz));
                }
                if let Some(eh) = em_highlight {
                    params.insert("em_highlight".to_string(), json!(eh));
                }
                if let Some(eu) = em_underline {
                    params.insert("em_underline".to_string(), json!(eu));
                }
                if let Some(euc) = em_underline_color {
                    params.insert("em_underline_color".to_string(), json!(euc));
                }
                if let Some(er) = em_rise {
                    params.insert("em_rise".to_string(), json!(er));
                }
                if let Some(ed) = em_draw {
                    params.insert("em_draw".to_string(), anim_f64_to_uf(ed));
                }
                if let Some(g) = glyphs {
                    params.insert("stagger".to_string(), json!(g.stagger));
                    params.insert("stagger_order".to_string(), json!(g.order));
                    if let Some(off) = &g.offset {
                        params.insert("glyph_offset".to_string(), anim_vec2_to_uf(off));
                    }
                    if let Some(sc) = &g.scale {
                        params.insert("glyph_scale".to_string(), anim_vec2_to_uf(sc));
                    }
                    if let Some(op) = &g.opacity {
                        params.insert("glyph_opacity".to_string(), anim_f64_to_uf(op));
                    }
                    if let Some(rot) = &g.rotation {
                        params.insert("glyph_rotation".to_string(), anim_f64_to_uf(rot));
                    }
                }
                if let Some(rev) = reveal {
                    let glyph_count = strip_text_markup(text).chars().count().max(1) as f64;
                    params.insert("reveal".to_string(), anim_reveal_to_uf(rev, glyph_count));
                }
                if let Some(rs) = reveal_softness {
                    params.insert("reveal_softness".to_string(), json!(rs));
                }
                if let Some(ro) = reveal_offset {
                    params.insert("reveal_offset".to_string(), json!(ro));
                }
                if let Some(p) = on_path {
                    params.insert("on_path".to_string(), json!(p));
                }
                if let Some(po) = path_offset {
                    params.insert("path_offset".to_string(), anim_f64_to_uf(po));
                }
                if let Some(num) = number {
                    params.insert("number".to_string(), anim_f64_to_uf(num));
                    if let Some(dec) = decimals {
                        params.insert("decimals".to_string(), json!(dec));
                    }
                    if let Some(th) = thousands {
                        params.insert("thousands".to_string(), json!(th));
                    }
                    if let Some(pre) = prefix {
                        params.insert("prefix".to_string(), json!(pre));
                    }
                    if let Some(suf) = suffix {
                        params.insert("suffix".to_string(), json!(suf));
                    }
                }
                if let Some(sc) = scramble {
                    params.insert("scramble".to_string(), anim_f64_to_uf(sc));
                    if text.chars().any(|c| c.is_ascii_digit()) && !text.chars().any(char::is_alphabetic) {
                        params.insert("scramble_chars".to_string(), json!("0123456789"));
                    }
                }
                if let Some(sch) = scramble_chars {
                    params.insert("scramble_chars".to_string(), json!(sch));
                }
                if let Some(da) = dash {
                    params.insert("dash".to_string(), json!(da));
                }
                if let Some(doff) = dash_offset {
                    params.insert("dash_offset".to_string(), anim_f64_to_uf(doff));
                }

                if let Some(st) = stroke {
                    let transparent_fill = is_transparent_hex(color);
                    if transparent_fill {
                        params.insert("color".to_string(), json!(st.color));
                        params.insert("stroke".to_string(), json!(st.width));
                        let id = self.fresh(&node.id);
                        self.insert(id, json!({ "op": "text", "params": Value::Object(params) }))
                    } else {
                        let mut stroke_params = params.clone();
                        stroke_params.insert("color".to_string(), json!(st.color));
                        stroke_params.insert("stroke".to_string(), json!(st.width));
                        let fill_id = self.fresh(&node.id);
                        let fill_node =
                            self.insert(fill_id, json!({ "op": "text", "params": Value::Object(params) }));
                        let st_id = self.fresh(&format!("{}_stroke", node.id));
                        let st_node = self.insert(
                            st_id,
                            json!({ "op": "text", "params": Value::Object(stroke_params) }),
                        );
                        let over_id = self.fresh(&format!("{}_stroked", node.id));
                        self.insert(
                            over_id,
                            json!({
                                "op": "over",
                                "inputs": { "fg": st_node, "bg": fill_node },
                                "params": { "space": "srgb" }
                            }),
                        )
                    }
                } else {
                    let id = self.fresh(&node.id);
                    self.insert(id, json!({ "op": "text", "params": Value::Object(params) }))
                }
            }
            ResolvedContent::Image { src, fit, filter } => {
                let native_dims = if *filter == ImageFilter::Nearest {
                    self.media_dimensions(src)
                } else {
                    None
                };
                let use_native_none = self.can_use_native_nearest(rect, native_dims);
                let (fit_str, media_rect) = if use_native_none {
                    let [sw, sh] = native_dims.unwrap();
                    ("none", [0.0, 0.0, sw as f64, sh as f64])
                } else {
                    let s = match fit {
                        ImageFit::Contain => "contain",
                        ImageFit::Cover => "cover",
                        ImageFit::Fill => "fill",
                    };
                    (s, [rect.x, rect.y, rect.width, rect.height])
                };
                let id = self.fresh(&node.id);
                let raw_id = self.insert(
                    id,
                    json!({
                        "op": "image",
                        "params": {
                            "src": src,
                            "fit": fit_str,
                            "rect": media_rect,
                            "space": "srgb",
                        }
                    }),
                );
                if *filter == ImageFilter::Nearest {
                    self.wrap_nearest_shader(&node.id, raw_id, rect, *fit, native_dims)
                } else {
                    raw_id
                }
            }
            ResolvedContent::Video {
                src,
                fit,
                filter,
                trim_in,
                speed,
                loop_video,
                time,
            } => {
                let native_dims = if *filter == ImageFilter::Nearest {
                    self.media_dimensions(src)
                } else {
                    None
                };
                let use_native_none = self.can_use_native_nearest(rect, native_dims);
                let (fit_str, media_rect) = if use_native_none {
                    let [sw, sh] = native_dims.unwrap();
                    ("none", [0.0, 0.0, sw as f64, sh as f64])
                } else {
                    let s = match fit {
                        ImageFit::Contain => "contain",
                        ImageFit::Cover => "cover",
                        ImageFit::Fill => "fill",
                    };
                    (s, [rect.x, rect.y, rect.width, rect.height])
                };
                let id = self.fresh(&node.id);
                let mut params = Map::new();
                params.insert("src".to_string(), json!(src));
                params.insert("fit".to_string(), json!(fit_str));
                params.insert("rect".to_string(), json!(media_rect));
                params.insert("space".to_string(), json!("srgb"));
                if let Some(t_anim) = time {
                    params.insert("time".to_string(), anim_f64_to_uf(t_anim));
                } else {
                    let effective_start = trim_in - node.time_in * speed;
                    params.insert("start".to_string(), json!(effective_start));
                    params.insert("speed".to_string(), json!(speed));
                    params.insert("loop".to_string(), json!(loop_video));
                }
                let raw_id =
                    self.insert(id, json!({ "op": "video", "params": Value::Object(params) }));
                if *filter == ImageFilter::Nearest {
                    self.wrap_nearest_shader(&node.id, raw_id, rect, *fit, native_dims)
                } else {
                    raw_id
                }
            }
            ResolvedContent::Svg { src, .. } => {
                let id = self.fresh(&node.id);
                let mut params = Map::new();
                params.insert("src".to_string(), json!(src));
                params.insert("position".to_string(), json!([rect.x, rect.y]));
                if rect.width > 0.5 && rect.height > 0.5 {
                    params.insert("size".to_string(), json!([rect.width, rect.height]));
                }
                self.insert(id, json!({ "op": "svg", "params": Value::Object(params) }))
            }
            ResolvedContent::Lottie { src, loop_anim } => {
                let id = self.fresh(&node.id);
                let mut params = Map::new();
                params.insert("src".to_string(), json!(src));
                params.insert("loop".to_string(), json!(loop_anim));
                params.insert("position".to_string(), json!([rect.x, rect.y]));
                if rect.width > 0.5 && rect.height > 0.5 {
                    params.insert("size".to_string(), json!([rect.width, rect.height]));
                }
                self.insert(id, json!({ "op": "lottie", "params": Value::Object(params) }))
            }
            ResolvedContent::Code {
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
                let id = self.fresh(&node.id);
                let mut params = Map::new();
                params.insert("code".to_string(), json!(code));
                if let Some(v) = language {
                    params.insert("language".to_string(), json!(v));
                }
                if let Some(v) = theme {
                    params.insert("theme".to_string(), json!(v));
                }
                if let Some(v) = title {
                    params.insert("title".to_string(), json!(v));
                }
                if let Some(v) = window {
                    params.insert("window".to_string(), json!(v));
                }
                if let Some(v) = background {
                    params.insert("background".to_string(), json!(v));
                }
                if let Some(v) = line_numbers {
                    params.insert("line_numbers".to_string(), json!(v));
                }
                if let Some(v) = highlight {
                    params.insert("highlight".to_string(), json!(v));
                }
                if let Some(v) = highlight_at {
                    params.insert("highlight_at".to_string(), json!(v));
                }
                if let Some(v) = type_speed {
                    params.insert("type_speed".to_string(), json!(v));
                }
                if let Some(v) = at {
                    params.insert("at".to_string(), json!(v));
                }
                if let Some(v) = caret {
                    params.insert("caret".to_string(), json!(v));
                }
                if let Some(v) = font {
                    params.insert("font".to_string(), json!(v));
                }
                if let Some(v) = size {
                    params.insert("size".to_string(), json!(v));
                }
                if let Some(v) = line_height {
                    params.insert("line_height".to_string(), json!(v));
                }
                if let Some(v) = padding {
                    params.insert("padding".to_string(), json!(v));
                }
                if let Some(v) = radius {
                    params.insert("radius".to_string(), json!(v));
                }
                if node.box_spec.x.is_some()
                    || node.box_spec.y.is_some()
                    || rect.x.abs() > 0.5
                    || rect.y.abs() > 0.5
                {
                    params.insert("position".to_string(), json!([rect.x, rect.y]));
                }
                if let Some(w) = node.box_spec.width {
                    params.insert("width".to_string(), json!(w));
                } else if rect.width > 0.5 {
                    params.insert("width".to_string(), json!(rect.width));
                }
                self.insert(id, json!({ "op": "code", "params": Value::Object(params) }))
            }
            ResolvedContent::Captions {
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
            } => {
                let mut base_params = Map::new();
                if let Some(v) = style {
                    base_params.insert("style".to_string(), json!(v));
                }
                if let Some(v) = font {
                    base_params.insert("font".to_string(), json!(v));
                }
                if let Some(v) = size {
                    base_params.insert("size".to_string(), json!(v));
                }
                if let Some(v) = weight {
                    base_params.insert("weight".to_string(), json!(v));
                }
                if let Some(v) = color {
                    base_params.insert("color".to_string(), json!(v));
                }
                if let Some(v) = highlight {
                    base_params.insert("highlight".to_string(), json!(v));
                }
                if let Some(v) = spoken {
                    base_params.insert("spoken".to_string(), json!(v));
                }
                if let Some(v) = highlight_background {
                    base_params.insert("highlight_background".to_string(), json!(v));
                }
                if let Some(v) = background {
                    base_params.insert("background".to_string(), json!(v));
                }
                if let Some(v) = uppercase {
                    base_params.insert("uppercase".to_string(), json!(v));
                }
                if let Some(v) = tracking {
                    base_params.insert("tracking".to_string(), json!(v));
                }
                if let Some(v) = max_lines {
                    base_params.insert("max_lines".to_string(), json!(v));
                }
                if let Some(v) = line_height {
                    base_params.insert("line_height".to_string(), json!(v));
                }
                if let Some(a) = align {
                    let s = match a {
                        TextAlign::Left => "left",
                        TextAlign::Center => "center",
                        TextAlign::Right => "right",
                    };
                    base_params.insert("align".to_string(), json!(s));
                }
                let is_placed = node.box_spec.x.is_some() || node.box_spec.y.is_some();
                if let Some(v) = safe.as_deref().or(is_placed.then_some("none")) {
                    base_params.insert("safe".to_string(), json!(v));
                }
                if node.box_spec.x.is_some() || node.box_spec.y.is_some() {
                    let pos = if node.box_spec.width.is_some() || node.box_spec.height.is_some() {
                        rect.center()
                    } else {
                        [rect.x, rect.y]
                    };
                    base_params.insert("position".to_string(), json!(pos));
                }
                if let Some(w) = node.box_spec.width {
                    base_params.insert("width".to_string(), json!(w));
                }

                let raw_transcript = words.as_deref().or_else(|| {
                    src.as_deref()
                        .and_then(|s| self.scene.caption_sources.get(s).map(String::as_str))
                });
                let cw = self.scene.canvas.width.max(1) as f64;
                let ch = self.scene.canvas.height.max(1) as f64;
                let eff_size = size.unwrap_or_else(|| cw.min(ch) * 0.065);
                let eff_width = node.box_spec.width.unwrap_or(cw * 0.82);
                let pages = raw_transcript
                    .map(|raw| {
                        kino_core::captions::split_caption_pages(
                            raw,
                            font.as_deref(),
                            eff_size,
                            weight.unwrap_or(800.0),
                            tracking.unwrap_or(0.0),
                            uppercase.unwrap_or(false),
                            eff_width,
                            max_lines.unwrap_or(2) as usize,
                        )
                    })
                    .unwrap_or_default();

                if pages.len() > 1 {
                    let user_linger = linger.unwrap_or(0.6);
                    let mut page_ids = Vec::with_capacity(pages.len());
                    for (pi, page) in pages.iter().enumerate() {
                        let mut p = base_params.clone();
                        p.insert(
                            "words".to_string(),
                            json!(kino_core::captions::page_words_json(page)),
                        );
                        if let Some(next_page) = pages.get(pi + 1) {
                            let cap_linger = (next_page.start - page.end - 0.01)
                                .clamp(0.0, user_linger);
                            p.insert("linger".to_string(), json!((cap_linger * 1000.0).round() / 1000.0));
                        } else if let Some(v) = linger {
                            p.insert("linger".to_string(), json!(v));
                        }
                        let pid = self.fresh(&format!("{}_p{}", node.id, pi));
                        page_ids.push(self.insert(
                            pid,
                            json!({ "op": "captions", "params": Value::Object(p) }),
                        ));
                    }
                    let over_id = self.fresh(&format!("{}_pages", node.id));
                    self.insert(
                        over_id,
                        json!({
                            "op": "over",
                            "inputs": page_ids,
                            "params": { "space": "srgb" }
                        }),
                    )
                } else {
                    let mut params = base_params;
                    if let Some(page) = pages.first() {
                        params.insert(
                            "words".to_string(),
                            json!(kino_core::captions::page_words_json(page)),
                        );
                    } else {
                        if let Some(v) = src {
                            params.insert("src".to_string(), json!(v));
                        }
                        if let Some(v) = words {
                            params.insert("words".to_string(), json!(v));
                        }
                    }
                    if let Some(v) = linger {
                        params.insert("linger".to_string(), json!(v));
                    }
                    let id = self.fresh(&node.id);
                    self.insert(
                        id,
                        json!({ "op": "captions", "params": Value::Object(params) }),
                    )
                }
            }
            ResolvedContent::Gpu { op, params, inputs } => {
                let id = self.fresh(&node.id);
                let mut compiled_params = params.clone();
                for val in compiled_params.values_mut() {
                    translate_gpu_param_eases(val);
                }
                if matches!(op.as_str(), "shader" | "feedback") {
                    inject_slang_srgb_preamble(&mut compiled_params, "code");
                } else if op == "raymarch" {
                    inject_slang_srgb_preamble(&mut compiled_params, "scene");
                }
                let mut node_obj = json!({ "op": op, "params": compiled_params });
                if !inputs.is_empty() {
                    let mut mapped = Map::new();
                    for (port, target) in inputs {
                        let prefer_raw_gpu = op == "pin3d" && port == "scene";
                        let resolved_target = if target == "$backdrop" {
                            backdrop_ref.to_string()
                        } else if prefer_raw_gpu {
                            if let Some(cid) = self
                                .raw_gpu_ids
                                .get(target)
                                .or_else(|| self.compiled_ids.get(target))
                            {
                                cid.clone()
                            } else {
                                self.pending_inputs.push((
                                    id.clone(),
                                    port.clone(),
                                    target.clone(),
                                    true,
                                ));
                                target.clone()
                            }
                        } else if let Some(cid) = self.compiled_ids.get(target) {
                            cid.clone()
                        } else {
                            self.pending_inputs.push((
                                id.clone(),
                                port.clone(),
                                target.clone(),
                                false,
                            ));
                            target.clone()
                        };
                        mapped.insert(port.clone(), Value::String(resolved_target));
                    }
                    node_obj["inputs"] = Value::Object(mapped);
                } else if matches!(op.as_str(), "glass_pane" | "film_look") {
                    node_obj["inputs"] = json!({ "source": backdrop_ref });
                }
                self.raw_gpu_ids.insert(node.id.clone(), id.clone());
                self.insert(id, node_obj)
            }
        };

        if let Some(tr) = &node.transform {
            current = self.apply_transform_node(current, rect, tr, node.time_in, node.time_out, &node.id);
        }

        if let Some(mask) = &node.mask {
            if let Some(matte_id) = self.compile_node(&mask.node, backdrop_ref) {
                let mode_str = match mask.mode {
                    MaskMode::Alpha => "alpha",
                    MaskMode::AlphaInverted => "alpha_inverted",
                    MaskMode::Luma => "luma",
                    MaskMode::LumaInverted => "luma_inverted",
                };
                let mask_id = self.fresh(&format!("{}_masked", node.id));
                current = self.insert(
                    mask_id,
                    json!({
                        "op": "mask",
                        "inputs": { "source": current, "matte": matte_id },
                        "params": { "mode": mode_str }
                    }),
                );
            }
        }

        for eff in &node.effects {
            current = self.apply_effect(&current, eff, &node.id);
        }

        let needs_opacity = match &node.opacity {
            ResolvedAnim::Static(v) => (*v - 1.0).abs() > 1e-4,
            ResolvedAnim::Keys(_) => true,
        };
        if needs_opacity {
            let op_id = self.fresh(&format!("{}_op", node.id));
            current = self.insert(
                op_id,
                json!({
                    "op": "opacity",
                    "inputs": { "source": current },
                    "params": { "opacity": anim_f64_to_uf(&node.opacity) }
                }),
            );
        }

        self.compiled_ids.insert(node.id.clone(), current.clone());
        Some(current)
    }

    fn apply_effect(&mut self, source: &str, eff: &ResolvedEffect, prefix: &str) -> String {
        match eff {
            ResolvedEffect::Blur { radius } => {
                let id = self.fresh(&format!("{prefix}_blur"));
                self.insert(
                    id,
                    json!({
                        "op": "blur",
                        "inputs": { "source": source },
                        "params": { "radius": anim_f64_to_uf(radius) }
                    }),
                )
            }
            ResolvedEffect::DropShadow {
                color,
                offset,
                opacity,
                radius,
            } => {
                let id = self.fresh(&format!("{prefix}_shadow"));
                self.insert(
                    id,
                    json!({
                        "op": "drop_shadow",
                        "inputs": { "source": source },
                        "params": {
                            "color": color,
                            "offset": offset,
                            "opacity": opacity,
                            "radius": radius,
                        }
                    }),
                )
            }
            ResolvedEffect::Grain { amount } => {
                let id = self.fresh(&format!("{prefix}_grain"));
                self.insert(
                    id,
                    json!({
                        "op": "grain",
                        "inputs": { "source": source },
                        "params": { "amount": amount }
                    }),
                )
            }
            ResolvedEffect::Bloom {
                threshold,
                intensity,
                radius,
            } => {
                let id = self.fresh(&format!("{prefix}_bloom"));
                self.insert(
                    id,
                    json!({
                        "op": "bloom",
                        "inputs": { "source": source },
                        "params": {
                            "threshold": threshold,
                            "intensity": intensity,
                            "radius": radius,
                        }
                    }),
                )
            }
            ResolvedEffect::Vignette { inner, outer } => {
                let id = self.fresh(&format!("{prefix}_vignette"));
                self.insert(
                    id,
                    json!({
                        "op": "vignette",
                        "inputs": { "source": source },
                        "params": {
                            "inner": inner,
                            "outer": outer,
                        }
                    }),
                )
            }
            ResolvedEffect::Aberration { amount } => {
                let id = self.fresh(&format!("{prefix}_aberration"));
                self.insert(
                    id,
                    json!({
                        "op": "aberration",
                        "inputs": { "source": source },
                        "params": { "amount": anim_f64_to_uf(amount) }
                    }),
                )
            }
            ResolvedEffect::Glow { intensity, radius } => {
                let id = self.fresh(&format!("{prefix}_glow"));
                self.insert(
                    id,
                    json!({
                        "op": "glow",
                        "inputs": { "source": source },
                        "params": {
                            "intensity": intensity,
                            "radius": radius,
                        }
                    }),
                )
            }
            ResolvedEffect::FilmLook {
                halation,
                grain,
                grit,
                aberration,
                lift,
                saturation,
                softness,
                vignette,
            } => {
                let id = self.fresh(&format!("{prefix}_film"));
                let mut params = Map::new();
                if let Some(v) = halation {
                    params.insert("halation".to_string(), json!(v));
                }
                if let Some(v) = grain {
                    params.insert("grain".to_string(), json!(v));
                }
                if let Some(v) = grit {
                    params.insert("grit".to_string(), json!(v));
                }
                if let Some(v) = aberration {
                    params.insert("aberration".to_string(), json!(v));
                }
                if let Some(v) = lift {
                    params.insert("lift".to_string(), json!(v));
                }
                if let Some(v) = saturation {
                    params.insert("saturation".to_string(), json!(v));
                }
                if let Some(v) = softness {
                    params.insert("softness".to_string(), json!(v));
                }
                if let Some(v) = vignette {
                    params.insert("vignette".to_string(), json!(v));
                }
                self.insert(
                    id,
                    json!({
                        "op": "film_look",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::Adjust {
                exposure,
                contrast,
                saturation,
                hue,
                brightness,
                gamma,
            } => {
                let id = self.fresh(&format!("{prefix}_adjust"));
                let mut params = Map::new();
                if let Some(v) = exposure {
                    params.insert("exposure".to_string(), anim_f64_to_uf(v));
                }
                if let Some(v) = contrast {
                    params.insert("contrast".to_string(), anim_f64_to_uf(v));
                }
                if let Some(v) = saturation {
                    params.insert("saturation".to_string(), anim_f64_to_uf(v));
                }
                if let Some(v) = hue {
                    params.insert("hue".to_string(), anim_f64_to_uf(v));
                }
                if let Some(v) = brightness {
                    params.insert("brightness".to_string(), anim_f64_to_uf(v));
                }
                if let Some(v) = gamma {
                    params.insert("gamma".to_string(), anim_f64_to_uf(v));
                }
                self.insert(
                    id,
                    json!({
                        "op": "adjust",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::Lut { src, amount, space } => {
                let id = self.fresh(&format!("{prefix}_lut"));
                let mut params = Map::new();
                params.insert("src".to_string(), json!(src));
                params.insert("amount".to_string(), json!(amount));
                if let Some(s) = space {
                    params.insert("space".to_string(), json!(s));
                }
                self.insert(
                    id,
                    json!({
                        "op": "lut",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::Halftone {
                cell,
                angle,
                color,
                tone,
            } => {
                let id = self.fresh(&format!("{prefix}_halftone"));
                let mut params = Map::new();
                params.insert("cell".to_string(), json!(cell));
                params.insert("angle".to_string(), json!(angle));
                params.insert("tone".to_string(), json!(tone));
                if let Some(rgb) = color.as_deref().and_then(parse_hex_rgb) {
                    params.insert("r".to_string(), json!(rgb[0]));
                    params.insert("g".to_string(), json!(rgb[1]));
                    params.insert("b".to_string(), json!(rgb[2]));
                }
                self.insert(
                    id,
                    json!({
                        "op": "halftone",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::Engrave {
                spacing,
                backdrop,
                ink,
                paper,
            } => {
                let id = self.fresh(&format!("{prefix}_engrave"));
                let mut params = Map::new();
                params.insert("spacing".to_string(), json!(spacing));
                params.insert("backdrop".to_string(), json!(backdrop));
                if let Some(rgb) = ink.as_deref().and_then(parse_hex_rgb) {
                    params.insert("ink_r".to_string(), json!(rgb[0]));
                    params.insert("ink_g".to_string(), json!(rgb[1]));
                    params.insert("ink_b".to_string(), json!(rgb[2]));
                }
                if let Some(rgb) = paper.as_deref().and_then(parse_hex_rgb) {
                    params.insert("paper_r".to_string(), json!(rgb[0]));
                    params.insert("paper_g".to_string(), json!(rgb[1]));
                    params.insert("paper_b".to_string(), json!(rgb[2]));
                }
                self.insert(
                    id,
                    json!({
                        "op": "engrave",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::Crt { phosphor } => {
                let id = self.fresh(&format!("{prefix}_crt"));
                self.insert(
                    id,
                    json!({
                        "op": "crt",
                        "inputs": { "source": source },
                        "params": { "phosphor": phosphor }
                    }),
                )
            }
            ResolvedEffect::Glitch {
                amount,
                roll,
                tracking,
            } => {
                let id = self.fresh(&format!("{prefix}_glitch"));
                self.insert(
                    id,
                    json!({
                        "op": "glitch",
                        "inputs": { "source": source },
                        "params": {
                            "amount": anim_f64_to_uf(amount),
                            "roll": roll,
                            "tracking": tracking,
                        }
                    }),
                )
            }
            ResolvedEffect::StrokeOutline { color, width } => {
                let id = self.fresh(&format!("{prefix}_outline"));
                self.insert(
                    id,
                    json!({
                        "op": "stroke_outline",
                        "inputs": { "source": source },
                        "params": {
                            "color": color,
                            "width": anim_f64_to_uf(width),
                        }
                    }),
                )
            }
            ResolvedEffect::Repeater {
                count,
                dx,
                dy,
                rotate,
                scale,
                cx,
                cy,
                fade,
            } => {
                let id = self.fresh(&format!("{prefix}_repeater"));
                self.insert(
                    id,
                    json!({
                        "op": "repeater",
                        "inputs": { "source": source },
                        "params": {
                            "count": *count as f64,
                            "dx": anim_f64_to_uf(dx),
                            "dy": anim_f64_to_uf(dy),
                            "rotate": anim_f64_to_uf(rotate),
                            "scale": anim_f64_to_uf(scale),
                            "cx": cx,
                            "cy": cy,
                            "fade": fade,
                        }
                    }),
                )
            }
            ResolvedEffect::Tint { dark, light } => {
                let id = self.fresh(&format!("{prefix}_tint"));
                self.insert(
                    id,
                    json!({
                        "op": "tint",
                        "inputs": { "source": source },
                        "params": { "dark": dark, "light": light }
                    }),
                )
            }
            ResolvedEffect::Invert { amount } => {
                let id = self.fresh(&format!("{prefix}_invert"));
                self.insert(
                    id,
                    json!({
                        "op": "invert",
                        "inputs": { "source": source },
                        "params": { "amount": anim_f64_to_uf(amount) }
                    }),
                )
            }
            ResolvedEffect::Threshold { level, softness } => {
                let id = self.fresh(&format!("{prefix}_threshold"));
                self.insert(
                    id,
                    json!({
                        "op": "threshold",
                        "inputs": { "source": source },
                        "params": {
                            "level": anim_f64_to_uf(level),
                            "softness": softness,
                        }
                    }),
                )
            }
            ResolvedEffect::Levels {
                in_black,
                in_white,
                gamma,
                out_black,
                out_white,
            } => {
                let id = self.fresh(&format!("{prefix}_levels"));
                self.insert(
                    id,
                    json!({
                        "op": "levels",
                        "inputs": { "source": source },
                        "params": {
                            "in_black": in_black,
                            "in_white": in_white,
                            "gamma": gamma,
                            "out_black": out_black,
                            "out_white": out_white,
                        }
                    }),
                )
            }
            ResolvedEffect::Wave {
                amplitude,
                wavelength,
                phase,
                direction,
            } => {
                let id = self.fresh(&format!("{prefix}_wave"));
                self.insert(
                    id,
                    json!({
                        "op": "wave",
                        "inputs": { "source": source },
                        "params": {
                            "amplitude": anim_f64_to_uf(amplitude),
                            "wavelength": anim_f64_to_uf(wavelength),
                            "phase": anim_f64_to_uf(phase),
                            "direction": direction,
                        }
                    }),
                )
            }
            ResolvedEffect::Twirl {
                center,
                radius,
                angle,
            } => {
                let id = self.fresh(&format!("{prefix}_twirl"));
                let mut params = Map::new();
                if let Some(c) = center {
                    params.insert("center".to_string(), json!(c));
                }
                if let Some(r) = radius {
                    params.insert("radius".to_string(), json!(r));
                }
                params.insert("angle".to_string(), anim_f64_to_uf(angle));
                self.insert(
                    id,
                    json!({
                        "op": "twirl",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::ChromaKey {
                color,
                tolerance,
                softness,
                spill,
            } => {
                let id = self.fresh(&format!("{prefix}_chromakey"));
                let mut params = Map::new();
                if let Some(rgb) = parse_hex_rgb(color) {
                    params.insert("r".to_string(), json!(rgb[0]));
                    params.insert("g".to_string(), json!(rgb[1]));
                    params.insert("b".to_string(), json!(rgb[2]));
                }
                params.insert("tolerance".to_string(), json!(tolerance));
                params.insert("softness".to_string(), json!(softness));
                params.insert("spill".to_string(), json!(spill));
                self.insert(
                    id,
                    json!({
                        "op": "chroma_key",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::DotMatrix { cell, color } => {
                let id = self.fresh(&format!("{prefix}_dotmatrix"));
                let mut params = Map::new();
                params.insert("cell".to_string(), json!(cell));
                if let Some(rgb) = color.as_deref().and_then(parse_hex_rgb) {
                    params.insert("r".to_string(), json!(rgb[0]));
                    params.insert("g".to_string(), json!(rgb[1]));
                    params.insert("b".to_string(), json!(rgb[2]));
                }
                self.insert(
                    id,
                    json!({
                        "op": "dot_matrix",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::LightLeak {
                intensity,
                speed,
                color,
            } => {
                let id = self.fresh(&format!("{prefix}_lightleak"));
                let mut params = Map::new();
                params.insert("intensity".to_string(), json!(intensity));
                params.insert("speed".to_string(), json!(speed));
                if let Some(rgb) = color.as_deref().and_then(parse_hex_rgb) {
                    params.insert("r".to_string(), json!(rgb[0]));
                    params.insert("g".to_string(), json!(rgb[1]));
                    params.insert("b".to_string(), json!(rgb[2]));
                }
                self.insert(
                    id,
                    json!({
                        "op": "light_leak",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::LensFlare {
                x,
                y,
                intensity,
                color,
            } => {
                let id = self.fresh(&format!("{prefix}_flare"));
                let mut params = Map::new();
                params.insert("x".to_string(), anim_f64_to_uf(x));
                params.insert("y".to_string(), anim_f64_to_uf(y));
                params.insert("intensity".to_string(), json!(intensity));
                if let Some(rgb) = color.as_deref().and_then(parse_hex_rgb) {
                    params.insert("r".to_string(), json!(rgb[0]));
                    params.insert("g".to_string(), json!(rgb[1]));
                    params.insert("b".to_string(), json!(rgb[2]));
                }
                self.insert(
                    id,
                    json!({
                        "op": "lens_flare",
                        "inputs": { "source": source },
                        "params": Value::Object(params),
                    }),
                )
            }
            ResolvedEffect::Grade { look, amount } => {
                let id = self.fresh(&format!("{prefix}_grade"));
                self.insert(
                    id,
                    json!({
                        "op": "grade",
                        "inputs": { "source": source },
                        "params": {
                            "look": *look as f64,
                            "amount": amount,
                        }
                    }),
                )
            }
        }
    }

    fn emit_rect_shape(
        &mut self,
        prefix: &str,
        rect: RectBox,
        fill: Option<&FillSpec>,
        stroke: Option<&StrokeSpec>,
        radius: Option<f64>,
    ) -> String {
        let center = rect.center();
        let size = [rect.width, rect.height];
        let r = radius.unwrap_or(0.0);

        let mut layer = match fill {
            Some(FillSpec::Color(c)) => {
                let id = self.fresh(prefix);
                self.insert(
                    id,
                    json!({
                        "op": "shape",
                        "params": {
                            "kind": "rect",
                            "color": c,
                            "center": center,
                            "size": size,
                            "radius": r,
                        }
                    }),
                )
            }
            Some(FillSpec::Gradient(g)) => {
                let grad = self.emit_gradient(&format!("{prefix}_grad"), g, rect);
                let matte_id = self.fresh(&format!("{prefix}_matte"));
                let matte = self.insert(
                    matte_id,
                    json!({
                        "op": "shape",
                        "params": {
                            "kind": "rect",
                            "color": "#ffffff",
                            "center": center,
                            "size": size,
                            "radius": r,
                        }
                    }),
                );
                let mask_id = self.fresh(&format!("{prefix}_fill"));
                self.insert(
                    mask_id,
                    json!({
                        "op": "mask",
                        "inputs": { "source": grad, "matte": matte },
                        "params": { "mode": "alpha" }
                    }),
                )
            }
            None => {
                let id = self.fresh(&format!("{prefix}_empty"));
                self.insert(
                    id,
                    json!({ "op": "solid", "params": { "color": [0.0, 0.0, 0.0, 0.0] } }),
                )
            }
        };

        if let Some(s) = stroke {
            let stroke_id = self.fresh(&format!("{prefix}_stroke"));
            let stroke_node = self.insert(
                stroke_id,
                json!({
                    "op": "shape",
                    "params": {
                        "kind": "rect",
                        "color": s.color,
                        "center": center,
                        "size": size,
                        "radius": r,
                        "stroke": s.width,
                    }
                }),
            );
            let over_id = self.fresh(&format!("{prefix}_stroked"));
            layer = self.insert(
                over_id,
                json!({
                    "op": "over",
                    "inputs": { "fg": stroke_node, "bg": layer },
                    "params": { "space": "srgb" }
                }),
            );
        }

        layer
    }

    fn emit_ellipse_shape(
        &mut self,
        prefix: &str,
        rect: RectBox,
        fill: Option<&FillSpec>,
        stroke: Option<&StrokeSpec>,
    ) -> String {
        let center = rect.center();
        let size = [rect.width, rect.height];

        let mut layer = match fill {
            Some(FillSpec::Color(c)) => {
                let id = self.fresh(prefix);
                self.insert(
                    id,
                    json!({
                        "op": "shape",
                        "params": {
                            "kind": "ellipse",
                            "color": c,
                            "center": center,
                            "size": size,
                        }
                    }),
                )
            }
            Some(FillSpec::Gradient(g)) => {
                let grad = self.emit_gradient(&format!("{prefix}_grad"), g, rect);
                let matte_id = self.fresh(&format!("{prefix}_matte"));
                let matte = self.insert(
                    matte_id,
                    json!({
                        "op": "shape",
                        "params": {
                            "kind": "ellipse",
                            "color": "#ffffff",
                            "center": center,
                            "size": size,
                        }
                    }),
                );
                let mask_id = self.fresh(&format!("{prefix}_fill"));
                self.insert(
                    mask_id,
                    json!({
                        "op": "mask",
                        "inputs": { "source": grad, "matte": matte },
                        "params": { "mode": "alpha" }
                    }),
                )
            }
            None => {
                let id = self.fresh(&format!("{prefix}_empty"));
                self.insert(
                    id,
                    json!({ "op": "solid", "params": { "color": [0.0, 0.0, 0.0, 0.0] } }),
                )
            }
        };

        if let Some(s) = stroke {
            let stroke_id = self.fresh(&format!("{prefix}_stroke"));
            let stroke_node = self.insert(
                stroke_id,
                json!({
                    "op": "shape",
                    "params": {
                        "kind": "ellipse",
                        "color": s.color,
                        "center": center,
                        "size": size,
                        "stroke": s.width,
                    }
                }),
            );
            let over_id = self.fresh(&format!("{prefix}_stroked"));
            layer = self.insert(
                over_id,
                json!({
                    "op": "over",
                    "inputs": { "fg": stroke_node, "bg": layer },
                    "params": { "space": "srgb" }
                }),
            );
        }

        layer
    }

    fn emit_gradient(&mut self, prefix: &str, g: &GradientSpec, rect: RectBox) -> String {
        let mut params = Map::new();
        let kind_str = match g.kind {
            GradientKind::Linear => "linear",
            GradientKind::Radial => "radial",
            GradientKind::Conic => "conic",
        };
        params.insert("kind".to_string(), json!(kind_str));
        params.insert(
            "space".to_string(),
            json!(g.space.as_deref().unwrap_or("srgb")),
        );
        if let Some(steps) = g.steps {
            params.insert("steps".to_string(), json!(steps));
        }

        let stops_str = g
            .stops
            .iter()
            .map(|s| format!("{}:{}", s.at, s.color))
            .collect::<Vec<_>>()
            .join(", ");
        params.insert("stops".to_string(), json!(stops_str));

        match g.kind {
            GradientKind::Linear => {
                let angle_deg = g.angle.unwrap_or(180.0);
                let rad = (angle_deg - 90.0).to_radians();
                let dx = rad.cos();
                let dy = rad.sin();
                let cx = rect.x + rect.width * 0.5;
                let cy = rect.y + rect.height * 0.5;
                let half = (rect.width * dx.abs() + rect.height * dy.abs()) * 0.5;
                params.insert("start".to_string(), json!([cx - dx * half, cy - dy * half]));
                params.insert("end".to_string(), json!([cx + dx * half, cy + dy * half]));
            }
            GradientKind::Radial => {
                let center = g
                    .center
                    .map(|[u, v]| [rect.x + rect.width * u, rect.y + rect.height * v])
                    .unwrap_or_else(|| rect.center());
                let radius = g.radius.unwrap_or_else(|| rect.width.max(rect.height) * 0.5);
                params.insert("center".to_string(), json!(center));
                params.insert("radius".to_string(), json!(radius));
            }
            GradientKind::Conic => {
                let center = g
                    .center
                    .map(|[u, v]| [rect.x + rect.width * u, rect.y + rect.height * v])
                    .unwrap_or_else(|| rect.center());
                params.insert("center".to_string(), json!(center));
                params.insert("angle".to_string(), json!(g.angle.unwrap_or(0.0)));
            }
        }

        let id = self.fresh(prefix);
        self.insert(id, json!({ "op": "gradient", "params": Value::Object(params) }))
    }

    fn media_dimensions(&self, src: &str) -> Option<[u32; 2]> {
        if let Some(&dims) = self.scene.media_dimensions.get(src) {
            return Some(dims);
        }
        let path = std::path::Path::new(src);
        if path.is_file() {
            return kino_core::scene::probe_media_dimensions(path);
        }
        None
    }

    fn can_use_native_nearest(&self, rect: RectBox, native_dims: Option<[u32; 2]>) -> bool {
        let cw = self.scene.canvas.width as f64;
        let ch = self.scene.canvas.height as f64;
        rect.width > 0.0
            && rect.height > 0.0
            && native_dims.is_some_and(|[w, h]| {
                w > 0 && h > 0 && (w as f64) <= cw && (h as f64) <= ch
            })
    }

    fn wrap_nearest_shader(
        &mut self,
        node_id: &str,
        raw_id: String,
        rect: RectBox,
        fit: ImageFit,
        native_dims: Option<[u32; 2]>,
    ) -> String {
        let cw = self.scene.canvas.width.max(1) as f64;
        let ch = self.scene.canvas.height.max(1) as f64;
        let rx = rect.x;
        let ry = rect.y;
        let rw = rect.width;
        let rh = rect.height;
        if rw <= 0.0 || rh <= 0.0 {
            return raw_id;
        }
        let code = if self.can_use_native_nearest(rect, native_dims) {
            let [sw_u, sh_u] = native_dims.unwrap();
            let sw = sw_u as f64;
            let sh = sh_u as f64;
            let (fx, fy, fw, fh, cx0, cy0, cx1, cy1) = match fit {
                ImageFit::Fill => (rx, ry, rw, rh, rx, ry, rx + rw, ry + rh),
                ImageFit::Contain => {
                    let s = (rw / sw).min(rh / sh);
                    let fw = sw * s;
                    let fh = sh * s;
                    let fx = rx + (rw - fw) * 0.5;
                    let fy = ry + (rh - fh) * 0.5;
                    (fx, fy, fw, fh, fx, fy, fx + fw, fy + fh)
                }
                ImageFit::Cover => {
                    let s = (rw / sw).max(rh / sh);
                    let fw = sw * s;
                    let fh = sh * s;
                    let fx = rx + (rw - fw) * 0.5;
                    let fy = ry + (rh - fh) * 0.5;
                    (fx, fy, fw, fh, rx, ry, rx + rw, ry + rh)
                }
            };
            let sw_max = (sw - 1.0).max(0.0);
            let sh_max = (sh - 1.0).max(0.0);
            format!(
                "float4 shade(float2 pos, float px) {{ if (pos.x < {cx0:.6} || pos.x >= {cx1:.6} || pos.y < {cy0:.6} || pos.y >= {cy1:.6}) return float4(0.0, 0.0, 0.0, 0.0); float2 uv = (pos - float2({fx:.6}, {fy:.6})) / float2({fw:.6}, {fh:.6}); float2 sp = clamp(floor(uv * float2({sw:.6}, {sh:.6})), float2(0.0, 0.0), float2({sw_max:.6}, {sh_max:.6})) + float2(0.5, 0.5); return input(0, sp); }}"
            )
        } else {
            let rx1 = rx + rw;
            let ry1 = ry + rh;
            let min_x = rx.floor().max(0.0);
            let min_y = ry.floor().max(0.0);
            let max_x = (rx1.ceil() - 1.0).max(min_x).min((cw - 1.0).max(0.0));
            let max_y = (ry1.ceil() - 1.0).max(min_y).min((ch - 1.0).max(0.0));
            format!(
                "float4 shade(float2 pos, float px) {{ if (pos.x < {rx:.6} || pos.x >= {rx1:.6} || pos.y < {ry:.6} || pos.y >= {ry1:.6}) return float4(0.0, 0.0, 0.0, 0.0); float2 sp = clamp(floor(pos), float2({min_x:.6}, {min_y:.6}), float2({max_x:.6}, {max_y:.6})) + float2(0.5, 0.5); return input(0, sp); }}"
            )
        };
        let nn_id = self.fresh(&format!("{node_id}_nearest"));
        self.insert(
            nn_id,
            json!({
                "op": "shader",
                "inputs": { "in0": raw_id },
                "params": {
                    "motion_blur": false,
                    "code": code,
                }
            }),
        )
    }

    fn composite_over(
        &mut self,
        bg: &str,
        fg: &str,
        blend: BlendMode,
        t_in: f64,
        t_out: f64,
        label: &str,
    ) -> String {
        let mut node = match blend {
            BlendMode::Normal => json!({
                "op": "over",
                "inputs": { "fg": fg, "bg": bg },
                "params": { "space": "srgb" }
            }),
            other => {
                let mode = blend_mode_str(other);
                json!({
                    "op": "blend",
                    "inputs": { "fg": fg, "bg": bg },
                    "params": { "mode": mode, "space": "srgb" }
                })
            }
        };

        let full_window = t_in <= 1e-6 && t_out >= self.stage_duration - 1e-6;
        if !full_window {
            node["timing"] = json!({
                "in": t_in,
                "out": t_out,
            });
        }

        let id = self.fresh(&format!("comp_{label}"));
        self.insert(id, node)
    }
}

fn transition_kind_str(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::Cut => "cut",
        TransitionKind::Crossfade => "crossfade",
        TransitionKind::Dip => "dip",
        TransitionKind::Wipe => "wipe",
        TransitionKind::Push => "push",
        TransitionKind::Slide => "slide",
        TransitionKind::Iris => "iris",
        TransitionKind::Zoom => "zoom",
        TransitionKind::Dissolve => "dissolve",
        TransitionKind::Glitch => "glitch",
        TransitionKind::Blur => "blur",
    }
}

fn blend_mode_str(blend: BlendMode) -> &'static str {
    match blend {
        BlendMode::Normal => "normal",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color_dodge",
        BlendMode::ColorBurn => "color_burn",
        BlendMode::HardLight => "hard_light",
        BlendMode::SoftLight => "soft_light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
        BlendMode::Add => "add",
        BlendMode::Subtract => "subtract",
        BlendMode::Divide => "divide",
    }
}

fn is_transparent_hex(color: &str) -> bool {
    let trimmed = color.trim();
    if trimmed.eq_ignore_ascii_case("transparent") || trimmed.eq_ignore_ascii_case("none") {
        return true;
    }
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 8 && hex[6..8].eq_ignore_ascii_case("00") {
            return true;
        }
    }
    false
}

fn expand_slang_srgb_hex(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let bytes = code.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if code[i..].starts_with("srgb(\"#") || code[i..].starts_with("srgb('#") {
            let quote = bytes[i + 5];
            if let Some(rel_end) = code[i + 6..].find(quote as char) {
                let hex = &code[i + 6..i + 6 + rel_end];
                let after = i + 6 + rel_end + 1;
                if after < bytes.len() && bytes[after] == b')' {
                    if let Some([r, g, b]) = parse_hex_rgb(hex) {
                        out.push_str(&format!("srgb({r:.6}, {g:.6}, {b:.6})"));
                        i = after + 1;
                        continue;
                    }
                }
            }
        }
        let ch = code[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn inject_slang_srgb_preamble(params: &mut std::collections::BTreeMap<String, Value>, key: &str) {
    let Some(raw_code) = params.get(key).and_then(Value::as_str) else {
        return;
    };
    let code = expand_slang_srgb_hex(raw_code);
    if code.contains("srgb_ch(") || code.contains("float3 srgb(") || code.contains("float3 srgb3(") {
        if code != raw_code {
            params.insert(key.to_string(), Value::String(code));
        }
        return;
    }
    const PREAMBLE: &str = "float srgb_ch(float c) { return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4); }\nfloat3 srgb3(float3 c) { float3 x = saturate(c); return float3(srgb_ch(x.x), srgb_ch(x.y), srgb_ch(x.z)); }\nfloat3 srgb(float r, float g, float b) { return srgb3(float3(r, g, b)); }\n";
    params.insert(key.to_string(), Value::String(format!("{PREAMBLE}{code}")));
}

fn collect_key_times_f64(anim: &Option<ResolvedAnim<f64>>, out: &mut Vec<f64>) {
    if let Some(ResolvedAnim::Keys(ks)) = anim {
        for k in ks {
            out.push(k.t);
        }
    }
}

fn collect_key_times_vec2(anim: &Option<ResolvedAnim<[f64; 2]>>, out: &mut Vec<f64>) {
    if let Some(ResolvedAnim::Keys(ks)) = anim {
        for k in ks {
            out.push(k.t);
        }
    }
}

fn compile_25d_corners(
    rect: RectBox,
    tr: &kino_core::scene::ResolvedTransform,
    time_in: f64,
    time_out: f64,
    fps: f64,
) -> Value {
    let mut key_times = Vec::new();
    collect_key_times_vec2(&tr.translate, &mut key_times);
    collect_key_times_vec2(&tr.scale, &mut key_times);
    collect_key_times_f64(&tr.rotation, &mut key_times);
    collect_key_times_f64(&tr.rotate_x, &mut key_times);
    collect_key_times_f64(&tr.rotate_y, &mut key_times);
    collect_key_times_f64(&tr.z, &mut key_times);

    if key_times.len() < 2 {
        return json!(project_25d_corners(rect, tr, time_in));
    }

    key_times.sort_by(|a, b| a.total_cmp(b));
    key_times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);

    let mut samples: Vec<f64> = Vec::new();
    let step = 1.0 / fps.clamp(1.0, 120.0);
    for pair in key_times.windows(2) {
        let t0 = pair[0].max(time_in - 0.05);
        let t1 = pair[1].min(time_out + 0.05);
        if t1 < t0 {
            continue;
        }
        let c0 = project_25d_corners(rect, tr, t0);
        let c1 = project_25d_corners(rect, tr, t1);
        let mid = (t0 + t1) * 0.5;
        let cm = project_25d_corners(rect, tr, mid);
        let mut max_diff = 0.0_f64;
        for i in 0..8 {
            max_diff = max_diff.max((c1[i] - c0[i]).abs()).max((cm[i] - c0[i]).abs());
        }
        samples.push(t0);
        if max_diff > 0.25 && (t1 - t0) > step {
            let n = ((t1 - t0) / step).ceil() as usize;
            for i in 1..n {
                samples.push(t0 + (t1 - t0) * (i as f64 / n as f64));
            }
        }
        samples.push(t1);
    }

    samples.sort_by(|a, b| a.total_cmp(b));
    samples.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    if samples.is_empty() {
        return json!(project_25d_corners(rect, tr, time_in));
    }

    let sample_len = samples.len();
    let keys: Vec<Value> = samples
        .into_iter()
        .enumerate()
        .map(|(i, t)| {
            let c = project_25d_corners(rect, tr, t);
            let rt = (t * 10000.0).round() / 10000.0;
            if i + 1 < sample_len {
                json!({ "t": rt, "v": c, "ease": "linear" })
            } else {
                json!({ "t": rt, "v": c })
            }
        })
        .collect();
    json!({ "keys": keys })
}

fn translate_gpu_ease_value(v: &mut Value) {
    if let Some(s) = v.as_str() {
        if let Ok(ease) = serde_json::from_value::<Ease>(Value::String(s.to_string())) {
            *v = ease_to_uf(&ease);
        }
    } else if v.as_object().is_some_and(|o| o.contains_key("steps")) {
        if let Ok(ease) = serde_json::from_value::<Ease>(v.clone()) {
            *v = ease_to_uf(&ease);
        }
    }
}

fn translate_gpu_param_eases(val: &mut Value) {
    match val {
        Value::Object(map) => {
            let is_keys_obj = map.get("keys").is_some_and(Value::is_array)
                && map
                    .keys()
                    .all(|k| matches!(k.as_str(), "keys" | "interp" | "repeat" | "space"));
            if is_keys_obj {
                if let Some(Value::Array(keys)) = map.get_mut("keys") {
                    for key in keys {
                        match key {
                            Value::Object(kobj) => {
                                if let Some(e) = kobj.get_mut("ease") {
                                    translate_gpu_ease_value(e);
                                }
                                if let Some(e) = kobj.get_mut("ease_in") {
                                    translate_gpu_ease_value(e);
                                }
                            }
                            Value::Array(tuple) => {
                                if let Some(e) = tuple.get_mut(2) {
                                    translate_gpu_ease_value(e);
                                }
                                if let Some(e) = tuple.get_mut(3) {
                                    translate_gpu_ease_value(e);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            } else {
                for v in map.values_mut() {
                    translate_gpu_param_eases(v);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                translate_gpu_param_eases(item);
            }
        }
        _ => {}
    }
}

fn ease_to_uf(ease: &Ease) -> Value {
    match ease {
        Ease::Named(n) => match n {
            NamedEase::Whip => json!({ "bezier": [0.85, 0.0, 0.15, 1.0] }),
            NamedEase::WhipIn => json!({ "bezier": [0.7, 0.0, 0.84, 0.0] }),
            NamedEase::Snappy => json!({ "bezier": [0.16, 1.0, 0.3, 1.0] }),
            NamedEase::SnapOvershoot => json!({ "bezier": [0.2, 0.8, 0.2, 1.15] }),
            NamedEase::HeavySettle => json!({ "bezier": [0.45, 0.0, 0.0, 1.0] }),
            NamedEase::Spring => json!({ "spring": [0.72, 2.0] }),
            NamedEase::OnTwos | NamedEase::OnThrees => json!("hold"),
            other => {
                let s = match other {
                    NamedEase::Linear => "linear",
                    NamedEase::Hold => "hold",
                    NamedEase::InQuad => "in_quad",
                    NamedEase::OutQuad => "out_quad",
                    NamedEase::InOutQuad => "in_out_quad",
                    NamedEase::InCubic => "in_cubic",
                    NamedEase::OutCubic => "out_cubic",
                    NamedEase::InOutCubic => "in_out_cubic",
                    NamedEase::InSine => "in_sine",
                    NamedEase::OutSine => "out_sine",
                    NamedEase::InOutSine => "in_out_sine",
                    NamedEase::InExpo => "in_expo",
                    NamedEase::OutExpo => "out_expo",
                    NamedEase::InOutExpo => "in_out_expo",
                    NamedEase::InBack => "in_back",
                    NamedEase::OutBack => "out_back",
                    NamedEase::InOutBack => "in_out_back",
                    NamedEase::OutElastic => "out_elastic",
                    NamedEase::OutBounce => "out_bounce",
                    NamedEase::Spring
                    | NamedEase::Whip
                    | NamedEase::WhipIn
                    | NamedEase::Snappy
                    | NamedEase::SnapOvershoot
                    | NamedEase::HeavySettle
                    | NamedEase::OnTwos
                    | NamedEase::OnThrees => {
                        unreachable!()
                    }
                };
                json!(s)
            }
        },
        Ease::Bezier { bezier } => json!({ "bezier": bezier }),
        Ease::Spring { spring } => json!({ "spring": spring }),
        Ease::Steps { .. } => json!("hold"),
    }
}

fn expand_stepped_f64(keys: &[ResolvedKeyframe<f64>]) -> Vec<Value> {
    let mut out = Vec::new();
    for (idx, k) in keys.iter().enumerate() {
        if let Some(next) = keys.get(idx + 1) {
            let dt = (next.t - k.t).max(0.0);
            if let Some(hz) = k.ease.global_cadence_hz() {
                if dt > 1e-6 {
                    out.push(json!({ "t": k.t, "v": [k.v], "ease": "hold" }));
                    let first_tick = (k.t * hz).floor() as i64 + 1;
                    let last_tick = ((next.t - 1e-6) * hz).floor() as i64;
                    for tick in first_tick..=last_tick {
                        let t = tick as f64 / hz;
                        let u = ((t - k.t) / dt).clamp(0.0, 1.0);
                        let v = k.v + (next.v - k.v) * u;
                        out.push(json!({ "t": t, "v": [v], "ease": "hold" }));
                    }
                    continue;
                }
            }
            if let Ease::Steps { steps } = k.ease {
                let s_count = steps.max(2);
                for s in 0..s_count {
                    let u = s as f64 / s_count as f64;
                    let t = k.t + dt * u;
                    let v = k.v + (next.v - k.v) * u;
                    out.push(json!({ "t": t, "v": [v], "ease": "hold" }));
                }
                continue;
            }
        }
        if idx + 1 < keys.len() {
            out.push(json!({
                "t": k.t,
                "v": [k.v],
                "ease": ease_to_uf(&k.ease),
            }));
        } else {
            out.push(json!({
                "t": k.t,
                "v": [k.v],
            }));
        }
    }
    out
}

fn expand_stepped_vec2(keys: &[ResolvedKeyframe<[f64; 2]>], map_v: impl Fn([f64; 2]) -> [f64; 2]) -> Vec<Value> {
    let mut out = Vec::new();
    for (idx, k) in keys.iter().enumerate() {
        if let Some(next) = keys.get(idx + 1) {
            let dt = (next.t - k.t).max(0.0);
            if let Some(hz) = k.ease.global_cadence_hz() {
                if dt > 1e-6 {
                    out.push(json!({ "t": k.t, "v": map_v(k.v), "ease": "hold" }));
                    let first_tick = (k.t * hz).floor() as i64 + 1;
                    let last_tick = ((next.t - 1e-6) * hz).floor() as i64;
                    for tick in first_tick..=last_tick {
                        let t = tick as f64 / hz;
                        let u = ((t - k.t) / dt).clamp(0.0, 1.0);
                        let v = [
                            k.v[0] + (next.v[0] - k.v[0]) * u,
                            k.v[1] + (next.v[1] - k.v[1]) * u,
                        ];
                        out.push(json!({ "t": t, "v": map_v(v), "ease": "hold" }));
                    }
                    continue;
                }
            }
            if let Ease::Steps { steps } = k.ease {
                let s_count = steps.max(2);
                for s in 0..s_count {
                    let u = s as f64 / s_count as f64;
                    let t = k.t + dt * u;
                    let v = [
                        k.v[0] + (next.v[0] - k.v[0]) * u,
                        k.v[1] + (next.v[1] - k.v[1]) * u,
                    ];
                    out.push(json!({ "t": t, "v": map_v(v), "ease": "hold" }));
                }
                continue;
            }
        }
        if idx + 1 < keys.len() {
            out.push(json!({
                "t": k.t,
                "v": map_v(k.v),
                "ease": ease_to_uf(&k.ease),
            }));
        } else {
            out.push(json!({
                "t": k.t,
                "v": map_v(k.v),
            }));
        }
    }
    out
}

fn anim_f64_to_uf(anim: &ResolvedAnim<f64>) -> Value {
    match anim {
        ResolvedAnim::Static(v) => json!(v),
        ResolvedAnim::Keys(keys) => json!({ "keys": expand_stepped_f64(keys) }),
    }
}

fn anim_f64_negated_to_uf(anim: &ResolvedAnim<f64>) -> Value {
    match anim {
        ResolvedAnim::Static(v) => json!(-*v),
        ResolvedAnim::Keys(keys) => {
            let negated: Vec<ResolvedKeyframe<f64>> = keys
                .iter()
                .map(|k| ResolvedKeyframe {
                    t: k.t,
                    v: -k.v,
                    ease: k.ease.clone(),
                })
                .collect();
            json!({ "keys": expand_stepped_f64(&negated) })
        }
    }
}

fn anim_vec2_to_uf(anim: &ResolvedAnim<[f64; 2]>) -> Value {
    match anim {
        ResolvedAnim::Static(v) => json!(v),
        ResolvedAnim::Keys(keys) => json!({ "keys": expand_stepped_vec2(keys, |v| v) }),
    }
}

fn anim_vec2_shifted_to_uf(anim: &ResolvedAnim<[f64; 2]>, base: [f64; 2]) -> Value {
    match anim {
        ResolvedAnim::Static([dx, dy]) => json!([base[0] + dx, base[1] + dy]),
        ResolvedAnim::Keys(keys) => {
            json!({ "keys": expand_stepped_vec2(keys, |[dx, dy]| [base[0] + dx, base[1] + dy]) })
        }
    }
}

fn anim_vec2_camera_pan_zoom_to_uf(
    pan: &ResolvedAnim<[f64; 2]>,
    zoom: Option<&ResolvedAnim<f64>>,
    center: [f64; 2],
    duration: f64,
    fps: f64,
) -> Value {
    match zoom {
        None => match pan {
            ResolvedAnim::Static([px, py]) => json!([center[0] - px, center[1] - py]),
            ResolvedAnim::Keys(keys) => {
                json!({ "keys": expand_stepped_vec2(keys, |[px, py]| [center[0] - px, center[1] - py]) })
            }
        },
        Some(ResolvedAnim::Static(z)) => {
            let z = *z;
            match pan {
                ResolvedAnim::Static([px, py]) => json!([center[0] - px * z, center[1] - py * z]),
                ResolvedAnim::Keys(keys) => {
                    json!({ "keys": expand_stepped_vec2(keys, |[px, py]| [center[0] - px * z, center[1] - py * z]) })
                }
            }
        }
        Some(zoom_anim) => {
            let mut key_times: Vec<f64> = vec![0.0, duration];
            if let ResolvedAnim::Keys(pks) = pan {
                for k in pks {
                    key_times.push(k.t);
                }
            }
            if let ResolvedAnim::Keys(zks) = zoom_anim {
                for k in zks {
                    key_times.push(k.t);
                }
            }
            key_times.sort_by(|a, b| a.total_cmp(b));
            key_times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);

            let mut samples: Vec<f64> = Vec::new();
            let step = 1.0 / fps.clamp(1.0, 120.0);
            for pair in key_times.windows(2) {
                let t0 = pair[0];
                let t1 = pair[1];
                if t1 <= t0 {
                    continue;
                }
                let p0 = pan.eval(t0);
                let z0 = zoom_anim.eval(t0);
                let p1 = pan.eval(t1);
                let z1 = zoom_anim.eval(t1);
                let tm = (t0 + t1) * 0.5;
                let pm = pan.eval(tm);
                let zm = zoom_anim.eval(tm);
                let pos0 = [center[0] - p0[0] * z0, center[1] - p0[1] * z0];
                let pos1 = [center[0] - p1[0] * z1, center[1] - p1[1] * z1];
                let posm = [center[0] - pm[0] * zm, center[1] - pm[1] * zm];
                let diff = (pos1[0] - pos0[0])
                    .abs()
                    .max((pos1[1] - pos0[1]).abs())
                    .max((posm[0] - pos0[0]).abs())
                    .max((posm[1] - pos0[1]).abs());
                samples.push(t0);
                if diff > 0.25 && (t1 - t0) > step {
                    let is_hold_seg = (posm[0] - pos0[0]).abs() < 1e-4
                        && (posm[1] - pos0[1]).abs() < 1e-4
                        && ((pos1[0] - pos0[0]).abs() > 0.25 || (pos1[1] - pos0[1]).abs() > 0.25);
                    if is_hold_seg {
                        samples.push((t1 - 0.001).max(t0));
                    } else {
                        let n = ((t1 - t0) / step).ceil() as usize;
                        for i in 1..n {
                            samples.push(t0 + (t1 - t0) * (i as f64 / n as f64));
                        }
                    }
                }
                samples.push(t1);
            }
            samples.sort_by(|a, b| a.total_cmp(b));
            samples.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            let sample_len = samples.len();
            let keys: Vec<Value> = samples
                .into_iter()
                .enumerate()
                .map(|(i, t)| {
                    let p = pan.eval(t);
                    let z = zoom_anim.eval(t);
                    let rt = (t * 10000.0).round() / 10000.0;
                    let v = [center[0] - p[0] * z, center[1] - p[1] * z];
                    if i + 1 < sample_len {
                        json!({ "t": rt, "v": v, "ease": "linear" })
                    } else {
                        json!({ "t": rt, "v": v })
                    }
                })
                .collect();
            json!({ "keys": keys })
        }
    }
}

fn anim_vec2_axis_shifted_to_uf(anim: &ResolvedAnim<[f64; 2]>, axis: usize, base: f64) -> Value {
    match anim {
        ResolvedAnim::Static(v) => json!(base + v[axis]),
        ResolvedAnim::Keys(keys) => {
            let scalar: Vec<ResolvedKeyframe<f64>> = keys
                .iter()
                .map(|k| ResolvedKeyframe {
                    t: k.t,
                    v: base + k.v[axis],
                    ease: k.ease.clone(),
                })
                .collect();
            json!({ "keys": expand_stepped_f64(&scalar) })
        }
    }
}

fn anim_reveal_to_uf(anim: &ResolvedAnim<f64>, glyph_count: f64) -> Value {
    let normalized = match anim {
        ResolvedAnim::Static(v) => *v >= 0.0 && *v <= 1.0,
        ResolvedAnim::Keys(ks) => !ks.is_empty() && ks.iter().all(|k| k.v >= 0.0 && k.v <= 1.0),
    };
    if !normalized {
        return anim_f64_to_uf(anim);
    }
    match anim {
        ResolvedAnim::Static(v) => json!(v * glyph_count),
        ResolvedAnim::Keys(keys) => {
            let scaled: Vec<ResolvedKeyframe<f64>> = keys
                .iter()
                .map(|k| ResolvedKeyframe {
                    t: k.t,
                    v: k.v * glyph_count,
                    ease: k.ease.clone(),
                })
                .collect();
            json!({ "keys": expand_stepped_f64(&scaled) })
        }
    }
}

fn anim_vec2_axis_scaled_to_uf(anim: &ResolvedAnim<[f64; 2]>, axis: usize, base: f64) -> Value {
    match anim {
        ResolvedAnim::Static(v) => json!((base * v[axis]).max(2.0)),
        ResolvedAnim::Keys(keys) => {
            let scalar: Vec<ResolvedKeyframe<f64>> = keys
                .iter()
                .map(|k| ResolvedKeyframe {
                    t: k.t,
                    v: (base * k.v[axis]).max(2.0),
                    ease: k.ease.clone(),
                })
                .collect();
            json!({ "keys": expand_stepped_f64(&scalar) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_core::{parse_scene, resolve_scene};

    #[test]
    fn normalized_reveal_scales_to_visible_glyph_count() {
        let raw = r#"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0 },
          "nodes": [
            {
              "id": "outro",
              "type": "text",
              "text": "*Todavía nos escucha.*",
              "size": 48,
              "reveal": [
                { "t": 1.0, "v": 0.0, "ease": "linear" },
                { "t": 2.0, "v": 1.0 }
              ]
            }
          ]
        }"#;
        let scene = parse_scene(raw).unwrap();
        let resolved = resolve_scene(&scene).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let text_node = uf["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["op"] == "text")
            .unwrap();
        let keys = text_node["params"]["reveal"]["keys"].as_array().unwrap();
        assert_eq!(keys[0]["v"][0].as_f64().unwrap(), 0.0);
        assert_eq!(keys[1]["v"][0].as_f64().unwrap(), 20.0);
    }

    #[test]
    fn compiles_global_on_twos_and_safe_default_spring() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 2.0 },
          "nodes": [
            {
              "id": "a",
              "type": "rect",
              "box": { "x": 100, "y": 100, "width": 200, "height": 100 },
              "fill": "#ffffff",
              "opacity": [
                { "t": 0.0, "v": 0.0, "ease": "on_twos" },
                { "t": 1.0, "v": 1.0 }
              ]
            },
            {
              "id": "b",
              "type": "rect",
              "box": { "x": 400, "y": 100, "width": 200, "height": 100 },
              "fill": "#ffffff",
              "opacity": [
                { "t": 0.0, "v": 0.0, "ease": "spring" },
                { "t": 1.0, "v": 1.0 }
              ]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let a_op = nodes
            .iter()
            .find(|(k, v)| k.starts_with("a_op") && v["op"] == "opacity")
            .unwrap()
            .1;
        let a_keys = a_op["params"]["opacity"]["keys"].as_array().unwrap();
        assert!(a_keys.len() >= 12, "expected 12Hz ticks, got {}", a_keys.len());
        assert_eq!(a_keys[0]["ease"].as_str(), Some("hold"));

        let b_op = nodes
            .iter()
            .find(|(k, v)| k.starts_with("b_op") && v["op"] == "opacity")
            .unwrap()
            .1;
        let b_keys = b_op["params"]["opacity"]["keys"].as_array().unwrap();
        assert_eq!(b_keys[0]["ease"], json!({ "spring": [0.72, 2.0] }));
    }

    #[test]
    fn injects_slang_srgb_preamble_once_and_compiles_25d_to_corner_pin() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0 },
          "nodes": [
            {
              "id": "bg_shader",
              "type": "gpu",
              "op": "shader",
              "params": {
                "motion_blur": false,
                "code": "float4 shade(float2 pos, float2 px) { return float4(srgb(0.04, 0.07, 0.1), 1.0); }"
              }
            },
            {
              "id": "card",
              "type": "rect",
              "box": { "x": 460, "y": 240, "width": 1000, "height": 600 },
              "fill": "#F2F4F8",
              "transform": {
                "perspective": 1200,
                "rotate_y": [
                  { "t": 0.0, "v": 0.0, "ease": "whip" },
                  { "t": 1.0, "v": 35.0 }
                ]
              }
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let shader_node = nodes.values().find(|n| n["op"] == "shader").unwrap();
        let code = shader_node["params"]["code"].as_str().unwrap();
        assert!(code.contains("float3 srgb("));
        assert_eq!(code.matches("float3 srgb(").count(), 1);
        assert_eq!(shader_node["params"]["motion_blur"], json!(false));

        let cp_node = nodes.values().find(|n| n["op"] == "corner_pin").unwrap();
        assert_eq!(cp_node["params"]["source_rect"], json!([460.0, 240.0, 1000.0, 600.0]));
        let keys = cp_node["params"]["corners"]["keys"].as_array().unwrap();
        assert!(keys.len() > 5);
        assert_eq!(keys[0]["v"].as_array().unwrap().len(), 8);
    }

    #[test]
    fn expands_srgb_hex_in_slang_and_compiles_svg_code_gpu_inputs_and_scene2d() {
        let raw = r##"{
          "vars": { "fault": "#DC4A4A" },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0, "background": "#0B1219" },
          "camera": {
            "drift": 4.0,
            "focus": 1.0,
            "aperture": 6.0,
            "effects": [
              { "type": "film_look", "halation": 0.6, "grain": 0.04 }
            ]
          },
          "nodes": [
            {
              "id": "src_logo",
              "type": "svg",
              "src": "logo.svg",
              "hidden": true,
              "box": { "x": 100, "y": 100, "width": 300, "height": 120 }
            },
            {
              "id": "fx_shader",
              "type": "gpu",
              "op": "shader",
              "depth": 0.4,
              "inputs": { "in0": "src_logo" },
              "params": {
                "code": "float4 shade(float2 pos, float2 px) { return float4(srgb(\"{{fault}}\"), 1.0); }"
              }
            },
            {
              "id": "snippet",
              "type": "code",
              "depth": 1.2,
              "code": "fn main() {}",
              "language": "rust",
              "theme": "ultrafast",
              "box": { "x": 200, "y": 200, "width": 800, "height": 400 },
              "effects": [
                { "type": "halftone", "cell": 8.0, "color": "#5FBCD3" }
              ]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let shader = nodes.values().find(|n| n["op"] == "shader").unwrap();
        let code = shader["params"]["code"].as_str().unwrap();
        assert!(code.contains("srgb(0.862745, 0.290196, 0.290196)"), "got: {code}");
        assert!(shader["inputs"]["in0"].as_str().unwrap().starts_with("src_logo"));

        let world = nodes.values().find(|n| n["op"] == "scene2d").unwrap();
        let items = world["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[1]["parallax"], json!(0.4));
        assert_eq!(items[2]["parallax"], json!(1.2));

        let cam2d = nodes.values().find(|n| n["op"] == "camera2d").unwrap();
        assert_eq!(cam2d["params"]["drift"], json!(4.0));
        assert_eq!(cam2d["params"]["aperture"], json!(6.0));
        assert!(nodes.values().any(|n| n["op"] == "film_look"));
        assert!(nodes.values().any(|n| n["op"] == "code"));
        assert!(nodes.values().any(|n| n["op"] == "svg"));
        assert!(nodes.values().any(|n| n["op"] == "halftone"));
    }

    #[test]
    fn video_respects_in_time_and_supports_time_remapping() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 15.0 },
          "nodes": [
            {
              "id": "clip_delayed",
              "type": "video",
              "src": "demo.mp4",
              "in": 6.35,
              "out": 10.1,
              "trim_in": 1.0,
              "speed": 2.0
            },
            {
              "id": "clip_remapped",
              "type": "video",
              "src": "demo.mp4",
              "time": [
                { "t": 0.0, "v": 0.0, "ease": "linear" },
                { "t": 2.0, "v": 4.0, "ease": "hold" },
                { "t": 4.0, "v": 4.0 }
              ]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let delayed = nodes
            .iter()
            .find(|(k, _)| k.starts_with("clip_delayed"))
            .unwrap()
            .1;
        let start = delayed["params"]["start"].as_f64().unwrap();
        assert!((start - (1.0 - 6.35 * 2.0)).abs() < 1e-6, "got start={start}");

        let remapped = nodes
            .iter()
            .find(|(k, _)| k.starts_with("clip_remapped"))
            .unwrap()
            .1;
        assert!(remapped["params"].get("start").is_none());
        assert_eq!(remapped["params"]["time"]["keys"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn camera_frame_2d_multiplies_pan_by_zoom_and_respects_inset() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0 },
          "targets": { "orbit": [100, 100, 400, 300] },
          "camera": {
            "frame": [
              { "t": 0.0, "target": "orbit", "padding": 0, "max_zoom": 2.0, "inset": [0, 0, 180, 0] }
            ]
          },
          "nodes": []
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let cam = uf["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["op"] == "transform")
            .unwrap();
        let pos = cam["params"]["position"].as_array().unwrap();
        let z = cam["params"]["scale"].as_f64().unwrap();
        assert!((z - 2.0).abs() < 1e-6);
        let px = pos[0].as_f64().unwrap();
        let py = pos[1].as_f64().unwrap();
        let landed_x = px + z * (300.0 - 960.0);
        let landed_y = py + z * (250.0 - 540.0);
        assert!((landed_x - 960.0).abs() < 1e-3, "landed_x={landed_x}");
        assert!((landed_y - 450.0).abs() < 1e-3, "landed_y={landed_y}");
    }

    #[test]
    fn ui_states_radius_uses_rounded_mask_scene2d_keeps_glass_and_gpu_forward_refs_resolve() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0, "background": "#0B1219" },
          "nodes": [
            {
              "id": "ui",
              "type": "ui_states",
              "depth": 1.0,
              "box": { "x": 100, "y": 100, "width": 800, "height": 500 },
              "radius": 24,
              "states": [{ "at": 0.0, "src": "a.png" }]
            },
            {
              "id": "panel",
              "type": "group",
              "depth": 1.1,
              "box": { "x": 200, "y": 200, "width": 400, "height": 200 },
              "glass": { "frost": 20 },
              "layout": { "display": "flex", "direction": "column", "padding": 24 },
              "children": [
                { "id": "snippet", "type": "code", "code": "fn main() {}", "language": "rust" }
              ]
            },
            {
              "id": "consumer",
              "type": "gpu",
              "op": "shader",
              "inputs": { "in0": "late_source" },
              "params": { "code": "float4 shade(float2 pos, float2 px) { return input(0, px); }" }
            },
            {
              "id": "late_source",
              "type": "rect",
              "hidden": true,
              "box": { "x": 0, "y": 0, "width": 100, "height": 100 },
              "fill": "#ffffff"
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        assert!(nodes.values().any(|n| n["op"] == "mask"), "expected rounded mask for UiStates");
        assert!(!nodes.values().any(|n| n["op"] == "crop"), "UiStates with radius should not use square crop");
        assert!(nodes.values().any(|n| n["op"] == "glass_pane"), "glass_pane must survive scene2d");

        let code_node = nodes.values().find(|n| n["op"] == "code").unwrap();
        let pos = code_node["params"]["position"].as_array().unwrap();
        assert!((pos[0].as_f64().unwrap() - 224.0).abs() < 1.0, "got pos={pos:?}");
        assert!((pos[1].as_f64().unwrap() - 224.0).abs() < 1.0, "got pos={pos:?}");

        let shader_node = nodes.values().find(|n| n["op"] == "shader").unwrap();
        let in0 = shader_node["inputs"]["in0"].as_str().unwrap();
        assert!(in0.starts_with("late_source_"), "forward ref not resolved: {in0}");
        assert!(nodes.contains_key(in0));
    }

    #[test]
    fn vertical_camera_hold_pan_keeps_crisp_step() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0 },
          "camera": {
            "pan": [
              { "t": 0.0, "v": [0.0, 0.0], "ease": "hold" },
              { "t": 2.0, "v": [0.0, 200.0] }
            ],
            "zoom": [
              { "t": 0.0, "v": 1.0, "ease": "hold" },
              { "t": 2.0, "v": 2.0 }
            ]
          },
          "nodes": []
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let cam = uf["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["op"] == "transform")
            .unwrap();
        let keys = cam["params"]["position"]["keys"].as_array().unwrap();
        assert!(keys.len() <= 5, "hold vertical pan should not expand to 30Hz ramp, got {} keys", keys.len());
    }

    #[test]
    fn compiles_shots_sequence_hud_mix_cues_captions_and_procedural_sfx() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 5.0, "background": "#0B0E14" },
          "cues": { "names": { "cta": "1.5s" } },
          "mix": {
            "loudness": -14,
            "true_peak": -1,
            "voice": { "loudness": -14 },
            "music": { "gain_db": -12, "duck": { "under": "voice", "by": 9 } }
          },
          "shots": [
            {
              "id": "intro",
              "duration": 2.0,
              "nodes": [
                { "id": "a", "type": "rect", "box": { "x": 100, "y": 100, "width": 400, "height": 200 }, "fill": "#FF5500" }
              ],
              "audio": [
                { "id": "boom", "sfx": "sub_hit", "in": 0.0, "bus": "sfx", "gain_db": -3 }
              ]
            },
            {
              "id": "outro",
              "duration": 3.0,
              "transition": { "kind": "crossfade", "duration": 0.4, "sfx": "whoosh" },
              "nodes": [
                { "id": "b", "type": "rect", "box": { "x": 300, "y": 200, "width": 400, "height": 200 }, "fill": "#22CC88" }
              ]
            }
          ],
          "hud": [
            {
              "id": "subtitles",
              "type": "captions",
              "words": "0.0 0.6 Build\n0.6 1.2 fast",
              "style": "pop",
              "highlight": "#FFD23F"
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let seq = nodes.values().find(|n| n["op"] == "sequence").expect("sequence op");
        let items = seq["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["transition"].as_str(), Some("crossfade"));
        assert!((items[1]["transition_time"].as_f64().unwrap() - 0.4).abs() < 1e-6);

        assert!(nodes.values().any(|n| n["op"] == "captions"), "captions op missing");
        assert_eq!(uf["mix"]["loudness"].as_f64(), Some(-14.0));
        assert_eq!(uf["mix"]["music"]["duck"]["under"].as_str(), Some("voice"));
        assert_eq!(uf["cues"]["names"]["cta"].as_f64(), Some(1.5));

        let audio_nodes: Vec<&Value> = nodes.values().filter(|n| n["op"] == "audio").collect();
        assert_eq!(audio_nodes.len(), 2);
        for an in audio_nodes {
            let src = an["params"]["src"].as_str().unwrap();
            assert!(src.ends_with(".wav"), "expected materialized wav path, got {src}");
            assert!(std::path::Path::new(src).is_file(), "materialized wav missing: {src}");
        }
    }

    #[test]
    fn omits_ease_on_last_compiled_keyframe() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 2.0 },
          "nodes": [
            {
              "id": "r",
              "type": "rect",
              "box": { "x": 100, "y": 100, "width": 200, "height": 100 },
              "fill": "#ffffff",
              "opacity": [
                { "t": 0.0, "v": 0.0, "ease": "snappy" },
                { "t": 1.0, "v": 1.0, "ease": "heavy_settle" }
              ]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let op = uf["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["op"] == "opacity")
            .unwrap();
        let keys = op["params"]["opacity"]["keys"].as_array().unwrap();
        assert!(keys[0].get("ease").is_some());
        assert!(keys.last().unwrap().get("ease").is_none());
    }

    #[test]
    fn compiles_sculpted_sfx_and_unlocked_path_text_effects_lottie_blends() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 2.5, "background": "#F4F0E8" },
          "nodes": [
            {
              "id": "p",
              "type": "path",
              "kind": "polygon",
              "sides": 6,
              "radius": 90,
              "to": "M 0 -90 L 90 90 L -90 90 Z",
              "morph": [{ "t": 0.0, "v": 0.0 }, { "t": 1.0, "v": 1.0 }],
              "fill": {
                "kind": "linear",
                "space": "linear",
                "steps": 5,
                "stops": [{ "at": 0.0, "color": "#112233" }, { "at": 1.0, "color": "#CC4422" }]
              },
              "dash": [10, 6],
              "rough": [2.0, 12.0],
              "texture": "hatch",
              "blend": "color_dodge",
              "box": { "x": 120, "y": 120, "width": 220, "height": 220 },
              "effects": [
                { "type": "stroke_outline", "width": 3, "color": "#111111" },
                { "type": "repeater", "count": 3, "dx": 20 },
                { "type": "tint", "dark": "#111111", "light": "#CC4422" },
                { "type": "levels", "gamma": 1.1 },
                { "type": "wave", "amplitude": 5, "wavelength": 90 },
                { "type": "twirl", "angle": 30 },
                { "type": "dot_matrix", "cell": 8 },
                { "type": "light_leak", "intensity": 0.25 },
                { "type": "lens_flare", "x": 0.4, "y": 0.4, "intensity": 0.2 },
                { "type": "grade", "look": 1, "amount": 0.6 },
                { "type": "chroma_key", "color": "#00FF00" },
                { "type": "invert", "amount": 0.1 },
                { "type": "threshold", "level": 0.5 }
              ]
            },
            {
              "id": "t",
              "type": "text",
              "text": "Hello *World*",
              "font": "ultrafast:display",
              "style": "italic",
              "size": 72,
              "color": "#111111",
              "stroke": { "color": "#CC4422", "width": 2.0 },
              "axes": { "wght": [{ "t": 0.0, "v": 400.0 }, { "t": 1.0, "v": 700.0 }] },
              "em_draw": [{ "t": 0.2, "v": 0.0 }, { "t": 1.0, "v": 1.0 }],
              "blend": "luminosity",
              "box": { "x": 400, "y": 160, "width": 600, "height": 120 }
            },
            {
              "id": "l",
              "type": "lottie",
              "src": "icon.json",
              "loop": true,
              "box": { "x": 420, "y": 360, "width": 140, "height": 140 }
            }
          ],
          "audio": [
            { "id": "w1", "sfx": "wood_tap", "in": 0.2, "pan": -0.5, "pitch": -2.0, "bus": "sfx" },
            { "id": "w2", "sfx": "wood_tap", "in": 0.6, "pan": 0.5, "pitch": 4.0, "bus": "sfx" },
            {
              "id": "custom",
              "in": 1.0,
              "bus": "sfx",
              "synth": { "wave": "pluck", "note": "A3", "duration": 0.5 }
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let ops: std::collections::HashSet<&str> = nodes
            .values()
            .filter_map(|n| n["op"].as_str())
            .collect();
        for expected in [
            "path",
            "gradient",
            "text",
            "lottie",
            "blend",
            "stroke_outline",
            "repeater",
            "tint",
            "levels",
            "wave",
            "twirl",
            "dot_matrix",
            "light_leak",
            "lens_flare",
            "grade",
            "chroma_key",
            "invert",
            "threshold",
            "audio",
        ] {
            assert!(ops.contains(expected), "missing compiled op `{expected}` in {ops:?}");
        }

        let path_node = nodes.values().find(|n| n["op"] == "path").unwrap();
        assert_eq!(path_node["params"]["kind"].as_str(), Some("polygon"));
        assert_eq!(path_node["params"]["texture"].as_str(), Some("hatch"));
        assert_eq!(path_node["params"]["dash"], json!([10.0, 6.0]));
        assert!(path_node["params"].get("to").is_some());
        assert!(path_node["params"].get("morph").is_some());

        let blends: Vec<&str> = nodes
            .values()
            .filter(|n| n["op"] == "blend")
            .filter_map(|n| n["params"]["mode"].as_str())
            .collect();
        assert!(blends.contains(&"color_dodge"));
        assert!(blends.contains(&"luminosity"));

        let audio_srcs: std::collections::HashSet<&str> = nodes
            .values()
            .filter(|n| n["op"] == "audio")
            .filter_map(|n| n["params"]["src"].as_str())
            .collect();
        assert_eq!(audio_srcs.len(), 3);
        for src in audio_srcs {
            assert!(std::path::Path::new(src).is_file(), "missing wav {src}");
        }
    }

    #[test]
    fn mix_declares_every_bus_that_a_track_uses() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 2 }, "mix": { "loudness": -14 },
            "nodes": [], "audio": [{ "sfx": "pop", "in": 0, "bus": "sfx" }] }"##;
        let scene = kino_core::parse_scene(raw).unwrap();
        let uf = compile_to_ultrafast(&kino_core::resolve_scene(&scene).unwrap());
        assert!(uf["mix"]["sfx"].is_object());
        assert_eq!(uf["mix"]["loudness"].as_f64(), Some(-14.0));
    }

    #[test]
    fn compiles_path_morph_and_splits_caption_pages_with_source_map() {
        let raw = r##"{ "canvas": { "width": 1080, "height": 1920, "duration": 4 }, "nodes": [
            { "id": "morpher", "type": "path", "d": "M 0 0 L 100 0 L 100 100 Z", "to": "M 0 0 L 200 0 L 200 200 Z",
              "morph": [{ "t": 0, "v": 0 }, { "t": 1, "v": 1 }], "fill": "#ffffff" },
            { "id": "cap", "type": "captions", "words": [
                { "word": "First.", "start": 0.2, "end": 0.8 },
                { "word": "Second.", "start": 1.0, "end": 1.6 }
            ], "box": { "x": 90, "y": 1200, "width": 900, "height": 220 } }
        ] }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let (uf, sources) = compile_to_ultrafast_with_sources(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();
        let (morph_id, morph_node) = nodes.iter().find(|(_, v)| v["op"] == "path").unwrap();
        assert_eq!(morph_node["params"]["to"].as_str(), Some("M 0 0 L 200 0 L 200 200 Z"));
        assert!(morph_node["params"]["morph"].is_object());
        assert_eq!(sources.get(morph_id), Some(&("morpher".to_string(), "/nodes/0".to_string())));

        let cap_nodes: Vec<_> = nodes.iter().filter(|(_, v)| v["op"] == "captions").collect();
        assert_eq!(cap_nodes.len(), 2);
        assert_eq!(sources.get(cap_nodes[0].0), Some(&("cap".to_string(), "/nodes/1".to_string())));
    }

    #[test]
    fn gpu_params_translate_kino_eases_and_pin3d_scene_uses_unwrapped_render3d_id() {
        let raw = r##"{
            "canvas": { "width": 1920, "height": 1080, "duration": 4 },
            "markers": { "lock": 1.5 },
            "nodes": [
                {
                    "id": "cam",
                    "type": "gpu",
                    "op": "camera",
                    "hidden": true,
                    "params": {
                        "orbit": [
                            { "t": 0, "v": [35, 22, 6], "ease": "heavy_settle" },
                            { "t": "@lock", "v": [10, 12, 5] }
                        ]
                    }
                },
                {
                    "id": "box_mesh",
                    "type": "gpu",
                    "op": "mesh",
                    "hidden": true,
                    "params": {
                        "primitive": "cube",
                        "position": {
                            "keys": [
                                [0, [0, 2, 0], "snappy"],
                                ["@lock", [0, 0, 0], "strike"]
                            ]
                        }
                    }
                },
                {
                    "id": "scene3d",
                    "type": "gpu",
                    "op": "render3d",
                    "inputs": { "camera": "cam", "m": "box_mesh" },
                    "effects": [{ "type": "bloom", "intensity": 0.4 }],
                    "opacity": 0.95
                },
                {
                    "id": "badge",
                    "type": "text",
                    "hidden": true,
                    "text": "PIN",
                    "size": 24,
                    "color": "#ffffff"
                },
                {
                    "id": "pin",
                    "type": "gpu",
                    "op": "pin3d",
                    "inputs": { "source": "badge", "scene": "scene3d" },
                    "params": { "at": [0, 0, 0] }
                }
            ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let uf = compile_to_ultrafast(&resolved);
        let nodes = uf["nodes"].as_object().unwrap();

        let cam_node = nodes.values().find(|n| n["op"] == "camera").unwrap();
        let orbit_keys = cam_node["params"]["orbit"]["keys"].as_array().unwrap();
        assert_eq!(orbit_keys[0]["ease"], json!({ "bezier": [0.45, 0.0, 0.0, 1.0] }));
        assert_eq!(orbit_keys[1]["t"].as_f64(), Some(1.5));

        let mesh_node = nodes.values().find(|n| n["op"] == "mesh").unwrap();
        let pos_keys = mesh_node["params"]["position"]["keys"].as_array().unwrap();
        assert_eq!(pos_keys[0][2], json!({ "bezier": [0.16, 1.0, 0.3, 1.0] }));
        assert_eq!(pos_keys[1][0].as_f64(), Some(1.5));
        assert_eq!(pos_keys[1][2], json!("strike"));

        let (r3d_id, _) = nodes.iter().find(|(_, n)| n["op"] == "render3d").unwrap();
        let pin_node = nodes.values().find(|n| n["op"] == "pin3d").unwrap();
        assert_eq!(pin_node["inputs"]["scene"].as_str(), Some(r3d_id.as_str()));
    }

    #[test]
    fn nearest_filter_lowers_image_and_video_through_nearest_shader_and_linear_is_unchanged() {
        let raw_lin = r##"{
            "canvas": { "width": 640, "height": 360, "fps": 60, "duration": 2.0 },
            "nodes": [
                { "id": "img_lin", "type": "image", "src": "missing.png", "box": { "x": 0, "y": 0, "width": 640, "height": 360 } },
                { "id": "vid_lin", "type": "video", "src": "missing.mp4", "filter": "linear", "box": { "x": 0, "y": 0, "width": 640, "height": 360 } }
            ]
        }"##;
        let uf_lin = compile_to_ultrafast(&resolve_scene(&parse_scene(raw_lin).unwrap()).unwrap());
        let lin_nodes = uf_lin["nodes"].as_object().unwrap();
        assert!(!lin_nodes.values().any(|n| n["op"] == "shader"));

        let raw_nn = r##"{
            "canvas": { "width": 640, "height": 360, "fps": 60, "duration": 2.0 },
            "nodes": [
                {
                    "id": "img_nn",
                    "type": "image",
                    "src": "sprite.png",
                    "filter": "nearest",
                    "box": { "x": 40, "y": 20, "width": 320, "height": 180 },
                    "transform": { "scale": 4 }
                },
                {
                    "id": "vid_nn",
                    "type": "video",
                    "src": "retro.mp4",
                    "filter": "nearest",
                    "box": { "x": 0, "y": 0, "width": 640, "height": 360 }
                }
            ]
        }"##;
        let mut resolved = resolve_scene(&parse_scene(raw_nn).unwrap()).unwrap();
        resolved.media_dimensions.insert("sprite.png".to_string(), [32, 18]);
        let uf_nn = compile_to_ultrafast(&resolved);
        let nn_nodes = uf_nn["nodes"].as_object().unwrap();

        let (img_id, img_node) = nn_nodes
            .iter()
            .find(|(k, v)| k.starts_with("img_nn_") && v["op"] == "image")
            .unwrap();
        assert_eq!(img_node["params"]["fit"].as_str(), Some("none"));
        assert_eq!(img_node["params"]["rect"], json!([0.0, 0.0, 32.0, 18.0]));

        let (img_shader_id, img_shader) = nn_nodes
            .iter()
            .find(|(k, v)| k.starts_with("img_nn_nearest_") && v["op"] == "shader")
            .unwrap();
        assert_eq!(img_shader["inputs"]["in0"].as_str(), Some(img_id.as_str()));
        assert_eq!(img_shader["params"]["motion_blur"], json!(false));
        let img_code = img_shader["params"]["code"].as_str().unwrap();
        assert!(img_code.contains("floor(") && img_code.contains("input(0, sp)"));
        assert!(img_code.contains("32.000000") && img_code.contains("18.000000"));

        let xf_node = nn_nodes
            .values()
            .find(|v| v["op"] == "transform" && v["inputs"]["source"].as_str() == Some(img_shader_id.as_str()))
            .expect("transform should wrap nearest shader");
        assert_eq!(xf_node["params"]["scale"], json!([4.0, 4.0]));

        let (vid_id, vid_node) = nn_nodes
            .iter()
            .find(|(k, v)| k.starts_with("vid_nn_") && v["op"] == "video")
            .unwrap();
        assert_eq!(vid_node["params"]["fit"].as_str(), Some("contain"));
        let vid_shader = nn_nodes
            .iter()
            .find(|(k, v)| k.starts_with("vid_nn_nearest_") && v["op"] == "shader")
            .unwrap()
            .1;
        assert_eq!(vid_shader["inputs"]["in0"].as_str(), Some(vid_id.as_str()));
        assert!(vid_shader["params"]["code"].as_str().unwrap().contains("floor(pos)"));
    }
}
