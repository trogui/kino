use kino_core::curve::{Ease, NamedEase, ResolvedAnim, ResolvedKeyframe};
use kino_core::layout::{compute_layout, project_25d_corners, strip_text_markup, LayoutMap, RectBox};
use kino_core::scene::{
    BlendMode, FillSpec, GradientKind, GradientSpec, ImageFit, MaskMode, ResolvedContent,
    ResolvedEffect, ResolvedNode, ResolvedScene, StrokeSpec, TextAlign,
};
use serde_json::{json, Map, Value};

pub fn compile_to_ultrafast(scene: &ResolvedScene) -> Value {
    let layout = compute_layout(scene);
    let mut compiler = Compiler {
        scene,
        layout: &layout,
        nodes: Map::new(),
        seq: 0,
    };
    compiler.compile()
}

struct Compiler<'a> {
    scene: &'a ResolvedScene,
    layout: &'a LayoutMap,
    nodes: Map<String, Value>,
    seq: usize,
}

impl<'a> Compiler<'a> {
    fn fresh(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}_{}", self.seq)
    }

    fn insert(&mut self, id: String, node: Value) -> String {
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

        let canvas_box = RectBox {
            x: 0.0,
            y: 0.0,
            width: self.scene.canvas.width as f64,
            height: self.scene.canvas.height as f64,
        };

        let mut acc = match &self.scene.canvas.background {
            Some(FillSpec::Color(c)) => self.insert(
                "bg".to_string(),
                json!({ "op": "solid", "params": { "color": c } }),
            ),
            Some(FillSpec::Gradient(g)) => self.emit_gradient("bg", g, canvas_box),
            None => self.insert(
                "bg".to_string(),
                json!({ "op": "solid", "params": { "color": "#000000" } }),
            ),
        };

        for node in &self.scene.nodes {
            acc = self.compile_and_composite_node(node, acc);
        }

        if let Some(cam) = &self.scene.camera {
            let cx = self.scene.canvas.width as f64 * 0.5;
            let cy = self.scene.canvas.height as f64 * 0.5;
            if cam.pan.is_some() || cam.zoom.is_some() || cam.rotation.is_some() {
                let mut params = Map::new();
                params.insert("anchor".to_string(), json!([cx, cy]));
                let pos = match &cam.pan {
                    Some(p) => anim_vec2_camera_pan_to_uf(p, [cx, cy]),
                    None => json!([cx, cy]),
                };
                params.insert("position".to_string(), pos);
                if let Some(z) = &cam.zoom {
                    params.insert("scale".to_string(), anim_f64_to_uf(z));
                }
                if let Some(r) = &cam.rotation {
                    params.insert("rotation".to_string(), anim_f64_negated_to_uf(r));
                }
                let cam_id = self.fresh("camera_xf");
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
                acc = self.apply_effect(&acc, eff, "camera");
            }
        }

        for track in &self.scene.audio {
            let mut params = Map::new();
            params.insert("src".to_string(), json!(track.src));
            params.insert("from".to_string(), json!(track.time_in));
            if let Some(dur) = track.duration {
                params.insert("duration".to_string(), json!(dur));
            }
            if track.trim_in > 0.0 {
                params.insert("start".to_string(), json!(track.trim_in));
            }
            params.insert("gain".to_string(), anim_f64_to_uf(&track.volume));
            if track.fade_in > 0.0 {
                params.insert("fade_in".to_string(), json!(track.fade_in));
            }
            if track.fade_out > 0.0 {
                params.insert("fade_out".to_string(), json!(track.fade_out));
            }
            if (track.rate - 1.0).abs() > 1e-4 {
                params.insert("rate".to_string(), json!(track.rate));
            }
            let aid = self.fresh(&track.id);
            self.insert(aid, json!({ "op": "audio", "params": Value::Object(params) }));
        }

        json!({
            "version": 1,
            "format": format,
            "output": acc,
            "nodes": Value::Object(self.nodes.clone()),
        })
    }

    fn compile_and_composite_node(&mut self, node: &ResolvedNode, mut acc: String) -> String {
        if let ResolvedContent::Group {
            glass: Some(glass),
            radius,
            ..
        } = &node.content
        {
            let rect = self.node_rect(node);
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
                "inputs": { "source": acc },
                "params": Value::Object(gp_params)
            });
            let gp = self.insert(gp_id, gp_node);
            let needs_opacity = match &node.opacity {
                ResolvedAnim::Static(v) => (*v - 1.0).abs() > 1e-4,
                ResolvedAnim::Keys(_) => true,
            };
            let full_window =
                node.time_in <= 1e-6 && node.time_out >= self.scene.canvas.duration - 1e-6;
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
            acc = self.composite_over(
                &acc,
                &layer,
                node.blend,
                node.time_in,
                node.time_out,
                &node.id,
            );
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
                fill,
                stroke,
                trim_start,
                trim_end,
                cap,
                join,
            } => {
                let mut params = Map::new();
                params.insert("d".to_string(), json!(d));
                params.insert("position".to_string(), json!([rect.x, rect.y]));
                match (fill, stroke) {
                    (Some(f), Some(s)) => {
                        params.insert("color".to_string(), json!(f));
                        params.insert("stroke".to_string(), json!(s.width));
                        params.insert("stroke_color".to_string(), json!(s.color));
                    }
                    (Some(f), None) => {
                        params.insert("color".to_string(), json!(f));
                    }
                    (None, Some(s)) => {
                        params.insert("color".to_string(), json!(s.color));
                        params.insert("stroke".to_string(), json!(s.width));
                    }
                    (None, None) => {
                        params.insert("color".to_string(), json!("#ffffff"));
                    }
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
                let id = self.fresh(&node.id);
                self.insert(id, json!({ "op": "path", "params": Value::Object(params) }))
            }
            ResolvedContent::Text {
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

                let (align_str, px) = match align {
                    TextAlign::Left => ("left", rect.x),
                    TextAlign::Center => ("center", rect.x + rect.width * 0.5),
                    TextAlign::Right => ("right", rect.x + rect.width),
                };
                params.insert("align".to_string(), json!(align_str));
                if on_path.is_none() {
                    params.insert("position".to_string(), json!([px, rect.y]));
                    if rect.width > 0.0 && number.is_none() {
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
                if let Some(ec) = em_color {
                    params.insert("em_color".to_string(), json!(ec));
                }
                if let Some(ef) = em_font {
                    params.insert("em_font".to_string(), json!(ef));
                }
                if let Some(g) = glyphs {
                    params.insert("stagger".to_string(), json!(g.stagger));
                    params.insert("stagger_order".to_string(), json!(g.order));
                    if let Some(off) = &g.offset {
                        params.insert("glyph_offset".to_string(), anim_vec2_to_uf(off));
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
                    if let Some(pre) = prefix {
                        params.insert("prefix".to_string(), json!(pre));
                    }
                    if let Some(suf) = suffix {
                        params.insert("suffix".to_string(), json!(suf));
                    }
                }
                if let Some(sc) = scramble {
                    params.insert("scramble".to_string(), anim_f64_to_uf(sc));
                }

                let id = self.fresh(&node.id);
                self.insert(id, json!({ "op": "text", "params": Value::Object(params) }))
            }
            ResolvedContent::Image { src, fit } => {
                let fit_str = match fit {
                    ImageFit::Contain => "contain",
                    ImageFit::Cover => "cover",
                    ImageFit::Fill => "fill",
                };
                let id = self.fresh(&node.id);
                self.insert(
                    id,
                    json!({
                        "op": "image",
                        "params": {
                            "src": src,
                            "fit": fit_str,
                            "rect": [rect.x, rect.y, rect.width, rect.height],
                            "space": "srgb",
                        }
                    }),
                )
            }
            ResolvedContent::Video {
                src,
                fit,
                trim_in,
                speed,
                loop_video,
            } => {
                let fit_str = match fit {
                    ImageFit::Contain => "contain",
                    ImageFit::Cover => "cover",
                    ImageFit::Fill => "fill",
                };
                let id = self.fresh(&node.id);
                self.insert(
                    id,
                    json!({
                        "op": "video",
                        "params": {
                            "src": src,
                            "fit": fit_str,
                            "rect": [rect.x, rect.y, rect.width, rect.height],
                            "space": "srgb",
                            "start": trim_in,
                            "speed": speed,
                            "loop": loop_video,
                        }
                    }),
                )
            }
            ResolvedContent::Gpu { op, params } => {
                let id = self.fresh(&node.id);
                let mut compiled_params = params.clone();
                if matches!(op.as_str(), "shader" | "feedback") {
                    inject_slang_srgb_preamble(&mut compiled_params, "code");
                } else if op == "raymarch" {
                    inject_slang_srgb_preamble(&mut compiled_params, "scene");
                }
                let mut node_obj = json!({ "op": op, "params": compiled_params });
                if matches!(op.as_str(), "glass_pane" | "film_look") {
                    node_obj["inputs"] = json!({ "source": backdrop_ref });
                }
                self.insert(id, node_obj)
            }
        };

        if let Some(tr) = &node.transform {
            if tr.has_perspective_3d() && rect.width > 0.5 && rect.height > 0.5 {
                let corners_val = compile_25d_corners(rect, tr, node.time_in, node.time_out);
                let cp_id = self.fresh(&format!("{}_cp", node.id));
                current = self.insert(
                    cp_id,
                    json!({
                        "op": "corner_pin",
                        "inputs": { "source": current },
                        "params": {
                            "source_rect": [rect.x, rect.y, rect.width, rect.height],
                            "corners": corners_val,
                        },
                    }),
                );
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
                let xf_id = self.fresh(&format!("{}_xf", node.id));
                current = self.insert(
                    xf_id,
                    json!({
                        "op": "transform",
                        "inputs": { "source": current },
                        "params": Value::Object(params),
                    }),
                );
            }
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
        params.insert("space".to_string(), json!("srgb"));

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
                let mode = match other {
                    BlendMode::Normal => "normal",
                    BlendMode::Multiply => "multiply",
                    BlendMode::Screen => "screen",
                    BlendMode::Overlay => "overlay",
                    BlendMode::Darken => "darken",
                    BlendMode::Lighten => "lighten",
                    BlendMode::HardLight => "hard_light",
                    BlendMode::SoftLight => "soft_light",
                    BlendMode::Difference => "difference",
                    BlendMode::Add => "add",
                };
                json!({
                    "op": "blend",
                    "inputs": { "fg": fg, "bg": bg },
                    "params": { "mode": mode, "space": "srgb" }
                })
            }
        };

        let full_window = t_in <= 1e-6 && t_out >= self.scene.canvas.duration - 1e-6;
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

fn inject_slang_srgb_preamble(params: &mut std::collections::BTreeMap<String, Value>, key: &str) {
    let Some(code) = params.get(key).and_then(Value::as_str) else {
        return;
    };
    if code.contains("srgb_ch(") || code.contains("float3 srgb(") || code.contains("float3 srgb3(") {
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
    let step = 1.0 / 30.0;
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

    let keys: Vec<Value> = samples
        .into_iter()
        .map(|t| {
            let c = project_25d_corners(rect, tr, t);
            json!({ "t": (t * 10000.0).round() / 10000.0, "v": c, "ease": "linear" })
        })
        .collect();
    json!({ "keys": keys })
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
        out.push(json!({
            "t": k.t,
            "v": [k.v],
            "ease": ease_to_uf(&k.ease),
        }));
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
        out.push(json!({
            "t": k.t,
            "v": map_v(k.v),
            "ease": ease_to_uf(&k.ease),
        }));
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

fn anim_vec2_camera_pan_to_uf(anim: &ResolvedAnim<[f64; 2]>, center: [f64; 2]) -> Value {
    match anim {
        ResolvedAnim::Static([px, py]) => json!([center[0] - px, center[1] - py]),
        ResolvedAnim::Keys(keys) => {
            json!({ "keys": expand_stepped_vec2(keys, |[px, py]| [center[0] - px, center[1] - py]) })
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
}
