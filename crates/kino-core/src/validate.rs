use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownField {
    pub pointer: String,
    pub line: Option<usize>,
    pub field: String,
    pub context: String,
    pub suggestion: Option<String>,
}

#[derive(Debug, Error)]
pub enum SceneParseError {
    #[error("invalid JSON syntax at line {line}, column {column}: {message}")]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("{}", format_schema_error(.pointer, *.line, .message, .hint.as_deref()))]
    Schema {
        pointer: String,
        line: Option<usize>,
        message: String,
        hint: Option<String>,
    },
    #[error("failed to deserialize scene: {0}")]
    Deserialize(#[from] serde_json::Error),
}

fn format_schema_error(
    pointer: &str,
    line: Option<usize>,
    message: &str,
    hint: Option<&str>,
) -> String {
    let loc = match line {
        Some(l) => format!("{pointer} (line {l})"),
        None => pointer.to_string(),
    };
    match hint {
        Some(h) => format!("at {loc}: {message}. Hint: {h}"),
        None => format!("at {loc}: {message}"),
    }
}

pub fn index_json_lines(raw: &str) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    let mut scanner = JsonLineScanner {
        bytes: raw.as_bytes(),
        pos: 0,
        line: 1,
        map: &mut map,
    };
    scanner.skip_ws();
    scanner.scan_value("");
    map
}

struct JsonLineScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    map: &'a mut BTreeMap<String, usize>,
}

impl<'a> JsonLineScanner<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'\n' => {
                    self.line += 1;
                    self.pos += 1;
                }
                _ => break,
            }
        }
    }

    fn scan_string(&mut self) -> Option<String> {
        if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
            return None;
        }
        let start = self.pos;
        self.pos += 1;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'\\' => {
                    self.pos += 1;
                    if self.pos < self.bytes.len() {
                        if self.bytes[self.pos] == b'\n' {
                            self.line += 1;
                        }
                        self.pos += 1;
                    }
                }
                b'"' => {
                    self.pos += 1;
                    let slice = &self.bytes[start..self.pos];
                    return serde_json::from_slice::<String>(slice).ok();
                }
                b'\n' => {
                    self.line += 1;
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        None
    }

    fn scan_value(&mut self, pointer: &str) {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return;
        }
        let start_line = self.line;
        if !pointer.is_empty() {
            self.map.entry(pointer.to_string()).or_insert(start_line);
        }
        match self.bytes[self.pos] {
            b'{' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.pos >= self.bytes.len() {
                        break;
                    }
                    if self.bytes[self.pos] == b'}' {
                        self.pos += 1;
                        break;
                    }
                    let key_line = self.line;
                    let Some(key) = self.scan_string() else {
                        break;
                    };
                    self.skip_ws();
                    if self.pos < self.bytes.len() && self.bytes[self.pos] == b':' {
                        self.pos += 1;
                    }
                    let child_ptr = join_pointer(pointer, &key);
                    self.map.insert(child_ptr.clone(), key_line);
                    self.scan_value(&child_ptr);
                    self.skip_ws();
                    if self.pos < self.bytes.len() && self.bytes[self.pos] == b',' {
                        self.pos += 1;
                    } else if self.pos < self.bytes.len() && self.bytes[self.pos] == b'}' {
                        self.pos += 1;
                        break;
                    } else {
                        break;
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                let mut idx = 0usize;
                loop {
                    self.skip_ws();
                    if self.pos >= self.bytes.len() {
                        break;
                    }
                    if self.bytes[self.pos] == b']' {
                        self.pos += 1;
                        break;
                    }
                    let child_ptr = format!("{pointer}/{idx}");
                    self.scan_value(&child_ptr);
                    idx += 1;
                    self.skip_ws();
                    if self.pos < self.bytes.len() && self.bytes[self.pos] == b',' {
                        self.pos += 1;
                    } else if self.pos < self.bytes.len() && self.bytes[self.pos] == b']' {
                        self.pos += 1;
                        break;
                    } else {
                        break;
                    }
                }
            }
            b'"' => {
                let _ = self.scan_string();
            }
            _ => {
                while self.pos < self.bytes.len() {
                    match self.bytes[self.pos] {
                        b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' => break,
                        _ => self.pos += 1,
                    }
                }
            }
        }
    }
}

fn join_pointer(parent: &str, key: &str) -> String {
    let escaped = key.replace('~', "~0").replace('/', "~1");
    format!("{parent}/{escaped}")
}

const SCENE_KEYS: &[&str] = &[
    "version",
    "meta",
    "sound_seed",
    "canvas",
    "markers",
    "cues",
    "camera",
    "mix",
    "audio",
    "vars",
    "targets",
    "targets_file",
    "events",
    "events_file",
    "defs",
    "shots",
    "nodes",
    "hud",
];

const META_KEYS: &[&str] = &["treatment", "spark"];
const TREATMENT_KEYS: &[&str] = &[
    "subject",
    "tension",
    "verb",
    "material",
    "type_voice",
    "arc",
    "staging",
    "risk",
    "brief",
    "lens",
    "sound",
    "notes",
    "image",
    "anchor",
    "cut",
    "spark",
];
const SPARK_KEYS: &[&str] = &["seed", "ids"];
const CANVAS_KEYS: &[&str] = &["width", "height", "fps", "duration", "background", "motion_blur"];
const MOTION_BLUR_KEYS: &[&str] = &["samples", "shutter"];

const CAMERA_KEYS: &[&str] = &[
    "pan",
    "zoom",
    "rotation",
    "frame",
    "follow",
    "drift",
    "shake",
    "seed",
    "haze",
    "haze_amount",
    "focus",
    "aperture",
    "effects",
];

const CAMERA_FRAME_KEYS: &[&str] = &["t", "target", "padding", "inset", "max_zoom", "clamp_to_canvas", "ease"];
const CAMERA_FOLLOW_KEYS: &[&str] = &[
    "pointer",
    "events",
    "zoom",
    "click_zoom",
    "click_hold",
    "dead_zone",
    "smoothing",
    "inset",
    "clamp_to_canvas",
];

const AUDIO_KEYS: &[&str] = &[
    "id",
    "src",
    "sfx",
    "bus",
    "in",
    "peak_at",
    "out",
    "trim_in",
    "volume",
    "gain_db",
    "fade_in",
    "fade_out",
    "rate",
    "pitch",
    "note",
    "chord",
    "strum",
    "freq",
    "duration",
    "brightness",
    "damping",
    "material",
    "pan",
    "pan_to",
    "space",
    "drive",
    "reverse",
    "seed",
    "vary",
    "bpm",
    "synth",
    "layers",
];
const SFX_PARAMS_KEYS: &[&str] = &[
    "preset",
    "pitch",
    "note",
    "chord",
    "strum",
    "freq",
    "duration",
    "brightness",
    "damping",
    "material",
    "pan",
    "pan_to",
    "space",
    "drive",
    "reverse",
    "seed",
    "vary",
    "bpm",
    "delay",
    "gain",
    "synth",
    "layers",
];
const SYNTH_SPEC_KEYS: &[&str] = &[
    "wave",
    "freq",
    "freq_to",
    "note",
    "note_to",
    "mod_ratio",
    "mod_index",
    "modes",
    "filter",
    "cutoff",
    "cutoff_to",
    "q",
    "attack",
    "decay",
    "sustain",
    "release",
    "detune",
    "duration",
];
const CUES_KEYS: &[&str] = &["src", "names"];
const SHOT_KEYS: &[&str] = &[
    "id",
    "start",
    "duration",
    "end",
    "background",
    "markers",
    "camera",
    "transition",
    "over",
    "audio",
    "nodes",
];
const TRANSITION_KEYS: &[&str] = &[
    "kind",
    "duration",
    "direction",
    "softness",
    "color",
    "sfx",
    "sfx_volume",
    "sfx_offset",
];
const TRANSITION_KINDS: &[&str] = &[
    "cut",
    "crossfade",
    "dip",
    "wipe",
    "push",
    "slide",
    "iris",
    "zoom",
    "dissolve",
    "glitch",
    "blur",
];

const NODE_COMMON_KEYS: &[&str] = &[
    "type",
    "id",
    "in",
    "out",
    "box",
    "opacity",
    "transform",
    "blend",
    "mask",
    "depth",
    "parallax",
    "hidden",
    "effects",
];

const BOX_KEYS: &[&str] = &["x", "y", "width", "height", "flex_grow", "align_self"];
const LAYOUT_KEYS: &[&str] = &[
    "display",
    "direction",
    "gap",
    "padding",
    "align",
    "justify",
    "columns",
    "wrap",
];
const TRANSFORM_KEYS: &[&str] = &[
    "translate",
    "scale",
    "rotation",
    "skew",
    "rotate_x",
    "rotate_y",
    "z",
    "perspective",
    "anchor",
];
const GRADIENT_KEYS: &[&str] = &["kind", "stops", "angle", "center", "radius", "steps", "space"];
const GRADIENT_STOP_KEYS: &[&str] = &["at", "color"];
const STROKE_KEYS: &[&str] = &["color", "width"];
const GLASS_KEYS: &[&str] = &["frost", "bend", "bevel", "lift"];
const MASK_KEYS: &[&str] = &["mode", "node"];
const GLYPH_ANIM_KEYS: &[&str] = &["stagger", "order", "offset", "scale", "opacity", "rotation"];
const POINTER_WAYPOINT_KEYS: &[&str] = &["t", "pos", "target", "offset", "ease"];
const POINTER_CLICK_KEYS: &[&str] = &["t", "ring_color", "ring_radius", "duration", "sfx"];
const POINTER_DRAG_KEYS: &[&str] = &["from", "to"];
const SPOTLIGHT_KEY_KEYS: &[&str] = &["t", "target", "padding", "ease"];
const UI_STATE_KEYS: &[&str] = &["at", "src", "transition"];

const NODE_TYPES: &[&str] = &[
    "group",
    "rect",
    "ellipse",
    "path",
    "text",
    "image",
    "video",
    "pointer",
    "spotlight",
    "ui_states",
    "use",
    "repeat",
    "svg",
    "lottie",
    "code",
    "qr",
    "captions",
    "window_frame",
    "gpu",
];

const NAMED_EASES: &[&str] = &[
    "linear",
    "hold",
    "in_quad",
    "out_quad",
    "in_out_quad",
    "in_cubic",
    "out_cubic",
    "in_out_cubic",
    "in_sine",
    "out_sine",
    "in_out_sine",
    "in_expo",
    "out_expo",
    "in_out_expo",
    "in_back",
    "out_back",
    "in_out_back",
    "out_elastic",
    "out_bounce",
    "spring",
    "whip",
    "whip_in",
    "snappy",
    "snap_overshoot",
    "heavy_settle",
    "on_twos",
    "on_threes",
];

const BLEND_MODES: &[&str] = &[
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color_dodge",
    "color_burn",
    "hard_light",
    "soft_light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "add",
    "subtract",
    "divide",
];

const MASK_MODES: &[&str] = &["alpha", "alpha_inverted", "luma", "luma_inverted"];
const DISPLAY_MODES: &[&str] = &["flex", "grid", "absolute"];
const FLEX_DIRECTIONS: &[&str] = &["column", "row"];
const ALIGNS: &[&str] = &["start", "center", "end", "stretch"];
const JUSTIFIES: &[&str] = &[
    "start",
    "center",
    "end",
    "space_between",
    "space_around",
    "space_evenly",
];
const TEXT_ALIGNS: &[&str] = &["left", "center", "right"];
const IMAGE_FITS: &[&str] = &["contain", "cover", "fill"];
const IMAGE_FILTERS: &[&str] = &["linear", "nearest"];
const POINTER_STYLES: &[&str] = &["arrow", "dot", "ring", "crosshair", "hand", "none"];
const WINDOW_CHROMES: &[&str] = &["macos", "macos_mono", "windows", "minimal", "none"];
const CAPTION_STYLES: &[&str] = &["karaoke", "pop", "reveal", "plain"];
const CAPTION_SAFE_AREAS: &[&str] = &["auto", "social", "margin", "none"];
const GRADIENT_KINDS: &[&str] = &["linear", "radial", "conic"];

const EFFECT_TYPES: &[&str] = &[
    "blur",
    "drop_shadow",
    "grain",
    "bloom",
    "vignette",
    "aberration",
    "glow",
    "film_look",
    "adjust",
    "lut",
    "halftone",
    "engrave",
    "crt",
    "glitch",
    "stroke_outline",
    "repeater",
    "tint",
    "invert",
    "threshold",
    "levels",
    "wave",
    "twirl",
    "chroma_key",
    "dot_matrix",
    "light_leak",
    "lens_flare",
    "grade",
];

pub fn validate_scene_value(
    doc: &Value,
    lines: &BTreeMap<String, usize>,
) -> Result<Vec<UnknownField>, SceneParseError> {
    let mut validator = Validator {
        lines,
        unknowns: Vec::new(),
    };
    validator.validate_scene(doc)?;
    Ok(validator.unknowns)
}

struct Validator<'a> {
    lines: &'a BTreeMap<String, usize>,
    unknowns: Vec<UnknownField>,
}

impl<'a> Validator<'a> {
    fn line_of(&self, pointer: &str) -> Option<usize> {
        self.lines.get(pointer).copied()
    }

    fn err(&self, pointer: &str, message: impl Into<String>, hint: Option<String>) -> SceneParseError {
        SceneParseError::Schema {
            pointer: if pointer.is_empty() {
                "/".to_string()
            } else {
                pointer.to_string()
            },
            line: self.line_of(pointer),
            message: message.into(),
            hint,
        }
    }

    fn check_unknown_keys(
        &mut self,
        obj: &serde_json::Map<String, Value>,
        pointer: &str,
        context: &str,
        allowed: &[&str],
        extra_allowed: &[&str],
        aliases: &[(&str, &str)],
    ) {
        for key in obj.keys() {
            if allowed.contains(&key.as_str()) || extra_allowed.contains(&key.as_str()) {
                continue;
            }
            let suggestion = aliases
                .iter()
                .find(|(alias, _)| *alias == key.as_str())
                .map(|(_, hint)| (*hint).to_string())
                .or_else(|| {
                    let mut pool: Vec<&str> = allowed.to_vec();
                    pool.extend_from_slice(extra_allowed);
                    closest_match(key, &pool).map(|m| format!("did you mean `{m}`?"))
                });
            let ptr = join_pointer(pointer, key);
            self.unknowns.push(UnknownField {
                line: self.line_of(&ptr),
                pointer: ptr,
                field: key.clone(),
                context: context.to_string(),
                suggestion,
            });
        }
    }

    fn validate_scene(&mut self, doc: &Value) -> Result<(), SceneParseError> {
        let Some(obj) = doc.as_object() else {
            return Err(self.err("/", "scene root must be a JSON object", None));
        };
        self.check_unknown_keys(
            obj,
            "",
            "scene root",
            SCENE_KEYS,
            &[],
            &[
                ("duration", "set `duration` inside `canvas`"),
                ("fps", "set `fps` inside `canvas`"),
                ("width", "set `width` inside `canvas`"),
                ("height", "set `height` inside `canvas`"),
                ("background", "set `background` inside `canvas`"),
                ("layers", "did you mean `nodes`?"),
            ],
        );

        let Some(canvas) = obj.get("canvas") else {
            return Err(self.err(
                "/",
                "missing required `canvas` object",
                Some("Add `\"canvas\": { \"width\": 1920, \"height\": 1080, \"fps\": 60, \"duration\": 5.0 }`.".to_string()),
            ));
        };
        self.validate_canvas(canvas, "/canvas")?;

        if let Some(v) = obj.get("version") {
            if !v.is_string() {
                return Err(self.err("/version", "expected string for `version`", None));
            }
        }
        if let Some(meta) = obj.get("meta") {
            if !meta.is_null() {
                self.validate_meta(meta, "/meta")?;
            }
        }
        if let Some(ss) = obj.get("sound_seed") {
            if !ss.is_null() && !ss.is_string() && ss.as_u64().is_none() {
                return Err(self.err(
                    "/sound_seed",
                    "expected non-negative integer or string for `sound_seed`",
                    None,
                ));
            }
        }
        if let Some(markers) = obj.get("markers") {
            let Some(m) = markers.as_object() else {
                return Err(self.err("/markers", "expected object mapping marker names to times", None));
            };
            for (k, v) in m {
                self.validate_time_spec(v, &join_pointer("/markers", k))?;
            }
        }
        if let Some(cues) = obj.get("cues") {
            if !cues.is_null() {
                let Some(cobj) = cues.as_object() else {
                    return Err(self.err("/cues", "expected object for `cues`", None));
                };
                self.check_unknown_keys(cobj, "/cues", "cues", CUES_KEYS, &[], &[]);
                if let Some(names) = cobj.get("names").and_then(Value::as_object) {
                    for (k, v) in names {
                        self.validate_time_spec(v, &join_pointer("/cues/names", k))?;
                    }
                }
            }
        }
        if let Some(cam) = obj.get("camera") {
            if !cam.is_null() {
                self.validate_camera(cam, "/camera")?;
            }
        }
        if let Some(mix) = obj.get("mix") {
            if !mix.is_null() {
                let Some(mobj) = mix.as_object() else {
                    return Err(self.err("/mix", "expected object for `mix`", None));
                };
                for (k, v) in mobj {
                    if matches!(k.as_str(), "loudness" | "true_peak") {
                        if !v.is_number() {
                            return Err(self.err(
                                &join_pointer("/mix", k),
                                format!("expected number for `mix.{k}`"),
                                None,
                            ));
                        }
                    } else {
                        let ptr = join_pointer("/mix", k);
                        let Some(bobj) = v.as_object() else {
                            return Err(self.err(
                                &ptr,
                                format!("expected bus object for `mix.{k}`"),
                                None,
                            ));
                        };
                        self.check_unknown_keys(
                            bobj,
                            &ptr,
                            &format!("mix.{k}"),
                            &["gain_db", "loudness", "duck"],
                            &[],
                            &[],
                        );
                        if let Some(duck) = bobj.get("duck") {
                            let dptr = join_pointer(&ptr, "duck");
                            let Some(dobj) = duck.as_object() else {
                                return Err(self.err(&dptr, "expected object for `duck`", None));
                            };
                            self.check_unknown_keys(
                                dobj,
                                &dptr,
                                "duck",
                                &["under", "by", "attack", "release"],
                                &[],
                                &[],
                            );
                        }
                    }
                }
            }
        }
        if let Some(audio) = obj.get("audio") {
            let Some(arr) = audio.as_array() else {
                return Err(self.err("/audio", "expected array of audio tracks", None));
            };
            for (i, tr) in arr.iter().enumerate() {
                self.validate_audio(tr, &format!("/audio/{i}"))?;
            }
        }
        if let Some(targets) = obj.get("targets") {
            let Some(map) = targets.as_object() else {
                return Err(self.err("/targets", "expected object mapping target names to [x, y, w, h]", None));
            };
            for (k, v) in map {
                self.validate_num_array(v, 4, &join_pointer("/targets", k))?;
            }
        }
        if let Some(tf) = obj.get("targets_file") {
            if !tf.is_null() {
                self.validate_targets_file(tf, "/targets_file")?;
            }
        }
        if let Some(ef) = obj.get("events_file") {
            if !ef.is_null() {
                self.validate_targets_file(ef, "/events_file")?;
            }
        }
        if let Some(shots) = obj.get("shots") {
            let Some(arr) = shots.as_array() else {
                return Err(self.err("/shots", "expected array of shots", None));
            };
            for (i, sh) in arr.iter().enumerate() {
                self.validate_shot(sh, &format!("/shots/{i}"))?;
            }
        }
        if let Some(nodes) = obj.get("nodes") {
            let Some(arr) = nodes.as_array() else {
                return Err(self.err("/nodes", "expected array of nodes", None));
            };
            for (i, n) in arr.iter().enumerate() {
                self.validate_node(n, &format!("/nodes/{i}"))?;
            }
        }
        if let Some(hud) = obj.get("hud") {
            let Some(arr) = hud.as_array() else {
                return Err(self.err("/hud", "expected array of HUD nodes", None));
            };
            for (i, n) in arr.iter().enumerate() {
                self.validate_node(n, &format!("/hud/{i}"))?;
            }
        }
        Ok(())
    }

    fn validate_shot(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "shot must be a JSON object", None));
        };
        self.check_unknown_keys(obj, ptr, "shot", SHOT_KEYS, &[], &[]);
        if let Some(st) = obj.get("start") {
            if !st.is_null() {
                self.validate_time_spec(st, &format!("{ptr}/start"))?;
            }
        }
        if let Some(en) = obj.get("end") {
            if !en.is_null() {
                self.validate_time_spec(en, &format!("{ptr}/end"))?;
            }
        }
        if let Some(bg) = obj.get("background") {
            if !bg.is_null() {
                self.validate_fill_spec(bg, &format!("{ptr}/background"))?;
            }
        }
        if let Some(markers) = obj.get("markers") {
            let Some(m) = markers.as_object() else {
                return Err(self.err(&format!("{ptr}/markers"), "expected object for shot `markers`", None));
            };
            for (k, v) in m {
                self.validate_time_spec(v, &join_pointer(&format!("{ptr}/markers"), k))?;
            }
        }
        if let Some(cam) = obj.get("camera") {
            if !cam.is_null() {
                self.validate_camera(cam, &format!("{ptr}/camera"))?;
            }
        }
        if let Some(tr) = obj.get("transition") {
            if !tr.is_null() {
                let tptr = format!("{ptr}/transition");
                let Some(tobj) = tr.as_object() else {
                    return Err(self.err(&tptr, "expected object for `transition`", None));
                };
                self.check_unknown_keys(tobj, &tptr, "shot.transition", TRANSITION_KEYS, &[], &[("type", "did you mean `kind`?")]);
                if let Some(k) = tobj.get("kind") {
                    if !k.is_null() {
                        self.validate_enum_str(k, TRANSITION_KINDS, "transition kind", &format!("{tptr}/kind"))?;
                    }
                }
                if let Some(sfx) = tobj.get("sfx") {
                    if !sfx.is_null() {
                        self.validate_sfx_spec(sfx, &format!("{tptr}/sfx"))?;
                    }
                }
            }
        }
        if let Some(audio) = obj.get("audio") {
            let Some(arr) = audio.as_array() else {
                return Err(self.err(&format!("{ptr}/audio"), "expected array for shot `audio`", None));
            };
            for (i, a) in arr.iter().enumerate() {
                self.validate_audio(a, &format!("{ptr}/audio/{i}"))?;
            }
        }
        if let Some(nodes) = obj.get("nodes") {
            let Some(arr) = nodes.as_array() else {
                return Err(self.err(&format!("{ptr}/nodes"), "expected array for shot `nodes`", None));
            };
            for (i, n) in arr.iter().enumerate() {
                self.validate_node(n, &format!("{ptr}/nodes/{i}"))?;
            }
        }
        Ok(())
    }

    fn validate_meta(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `meta`", None));
        };
        self.check_unknown_keys(obj, ptr, "meta", META_KEYS, &[], &[]);
        if let Some(tr) = obj.get("treatment") {
            if !tr.is_null() {
                let Some(tobj) = tr.as_object() else {
                    return Err(self.err(&format!("{ptr}/treatment"), "expected object for `treatment`", None));
                };
                self.check_unknown_keys(tobj, &format!("{ptr}/treatment"), "meta.treatment", TREATMENT_KEYS, &[], &[]);
            }
        }
        if let Some(sp) = obj.get("spark") {
            if !sp.is_null() {
                let Some(sobj) = sp.as_object() else {
                    return Err(self.err(&format!("{ptr}/spark"), "expected object for `spark`", None));
                };
                self.check_unknown_keys(sobj, &format!("{ptr}/spark"), "meta.spark", SPARK_KEYS, &[], &[]);
            }
        }
        Ok(())
    }

    fn validate_canvas(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `canvas`", None));
        };
        self.check_unknown_keys(obj, ptr, "canvas", CANVAS_KEYS, &[], &[("bg", "did you mean `background`?")]);
        for req in ["width", "height"] {
            match obj.get(req) {
                Some(v) if v.as_u64().is_some() => {}
                Some(_) => {
                    return Err(self.err(
                        &format!("{ptr}/{req}"),
                        format!("`canvas.{req}` must be a positive integer"),
                        None,
                    ));
                }
                None => {
                    return Err(self.err(ptr, format!("missing required `canvas.{req}`"), None));
                }
            }
        }
        match obj.get("duration") {
            Some(v) if v.as_f64().is_some() => {}
            Some(_) => return Err(self.err(&format!("{ptr}/duration"), "`canvas.duration` must be a number", None)),
            None => return Err(self.err(ptr, "missing required `canvas.duration`", None)),
        }
        if let Some(fps) = obj.get("fps") {
            if fps.as_f64().is_none() {
                return Err(self.err(&format!("{ptr}/fps"), "`canvas.fps` must be a number", None));
            }
        }
        if let Some(bg) = obj.get("background") {
            if !bg.is_null() {
                self.validate_fill_spec(bg, &format!("{ptr}/background"))?;
            }
        }
        if let Some(mb) = obj.get("motion_blur") {
            if !mb.is_null() {
                let Some(mobj) = mb.as_object() else {
                    return Err(self.err(&format!("{ptr}/motion_blur"), "expected object for `motion_blur`", None));
                };
                self.check_unknown_keys(mobj, &format!("{ptr}/motion_blur"), "motion_blur", MOTION_BLUR_KEYS, &[], &[]);
            }
        }
        Ok(())
    }

    fn validate_camera(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `camera`", None));
        };
        self.check_unknown_keys(
            obj,
            ptr,
            "camera",
            CAMERA_KEYS,
            &[],
            &[
                ("frames", "did you mean `frame`?"),
                ("scale", "did you mean `zoom`?"),
                ("position", "did you mean `pan`?"),
                ("roll", "did you mean `rotation`?"),
            ],
        );
        if let Some(p) = obj.get("pan") {
            if !p.is_null() {
                self.validate_anim_vec2(p, &format!("{ptr}/pan"))?;
            }
        }
        for k in ["zoom", "rotation", "shake", "focus", "aperture"] {
            if let Some(v) = obj.get(k) {
                if !v.is_null() {
                    self.validate_anim_f64(v, &format!("{ptr}/{k}"))?;
                }
            }
        }
        if let Some(fr) = obj.get("frame") {
            if !fr.is_null() {
                let Some(arr) = fr.as_array() else {
                    return Err(self.err(&format!("{ptr}/frame"), "expected array of camera frame keys", None));
                };
                for (i, item) in arr.iter().enumerate() {
                    let fptr = format!("{ptr}/frame/{i}");
                    let Some(fobj) = item.as_object() else {
                        return Err(self.err(&fptr, "expected object for camera frame key", None));
                    };
                    self.check_unknown_keys(fobj, &fptr, "camera.frame", CAMERA_FRAME_KEYS, &[], &[]);
                    match fobj.get("t") {
                        Some(t) => self.validate_time_spec(t, &format!("{fptr}/t"))?,
                        None => return Err(self.err(&fptr, "missing required `t` on camera frame key", None)),
                    }
                    match fobj.get("target") {
                        Some(tg) => self.validate_target_rect(tg, &format!("{fptr}/target"))?,
                        None => return Err(self.err(&fptr, "missing required `target` on camera frame key", None)),
                    }
                    if let Some(zoom) = fobj.get("zoom") {
                    if !zoom.is_null() {
                        self.validate_anim_f64(zoom, &format!("{fptr}/zoom"))?;
                    }
                }
                if let Some(ins) = fobj.get("inset") {
                        if !ins.is_null() {
                            self.validate_num_array(ins, 4, &format!("{fptr}/inset"))?;
                        }
                    }
                    if let Some(ease) = fobj.get("ease") {
                        if !ease.is_null() {
                            self.validate_ease(ease, &format!("{fptr}/ease"))?;
                        }
                    }
                }
            }
        }
        if let Some(fl) = obj.get("follow") {
            if !fl.is_null() {
                let fptr = format!("{ptr}/follow");
                let Some(fobj) = fl.as_object() else {
                    return Err(self.err(&fptr, "expected object for `camera.follow`", None));
                };
                self.check_unknown_keys(fobj, &fptr, "camera.follow", CAMERA_FOLLOW_KEYS, &[], &[]);
                if !fobj.get("pointer").map(Value::is_string).unwrap_or(false)
                    && !fobj.get("events").map(Value::is_string).unwrap_or(false)
                {
                    return Err(self.err(&fptr, "`camera.follow` requires string `pointer` (or `events` clip name)", None));
                }
                if let Some(ins) = fobj.get("inset") {
                    if !ins.is_null() {
                        self.validate_num_array(ins, 4, &format!("{fptr}/inset"))?;
                    }
                }
            }
        }
        if let Some(effs) = obj.get("effects") {
            self.validate_effects(effs, &format!("{ptr}/effects"))?;
        }
        Ok(())
    }

    fn validate_audio(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for audio track", None));
        };
        self.check_unknown_keys(
            obj,
            ptr,
            "audio track",
            AUDIO_KEYS,
            &[],
            &[
                ("gain", "did you mean `volume` or `gain_db`?"),
                ("reverb", "did you mean `space`?"),
                ("hit_at", "did you mean `peak_at`?"),
            ],
        );
        let has_src = obj.get("src").map(Value::is_string).unwrap_or(false);
        let has_sfx = obj
            .get("sfx")
            .map(|v| v.is_string() || v.is_object())
            .unwrap_or(false);
        let has_synth = obj.get("synth").map(Value::is_object).unwrap_or(false);
        let has_layers = obj
            .get("layers")
            .and_then(Value::as_array)
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        if !has_src && !has_sfx && !has_synth && !has_layers {
            return Err(self.err(
                ptr,
                "audio track requires `src`, `sfx` (preset string or sculpted object), `synth`, or `layers`",
                Some("Run `kino schema sfx` or `kino sfx --list` for procedural SFX presets, sculpting params, and custom synth.".to_string()),
            ));
        }
        if let Some(sfx) = obj.get("sfx") {
            if !sfx.is_null() {
                self.validate_sfx_spec(sfx, &format!("{ptr}/sfx"))?;
            }
        }
        if let Some(syn) = obj.get("synth") {
            if !syn.is_null() {
                self.validate_synth_spec(syn, &format!("{ptr}/synth"))?;
            }
        }
        if let Some(layers) = obj.get("layers") {
            if !layers.is_null() {
                let Some(arr) = layers.as_array() else {
                    return Err(self.err(&format!("{ptr}/layers"), "expected array for `layers`", None));
                };
                for (i, item) in arr.iter().enumerate() {
                    self.validate_sfx_params_obj(item, &format!("{ptr}/layers/{i}"))?;
                }
            }
        }
        if let Some(ti) = obj.get("in") {
            if !ti.is_null() {
                self.validate_time_spec(ti, &format!("{ptr}/in"))?;
            }
        }
        if let Some(pa) = obj.get("peak_at") {
            if !pa.is_null() {
                self.validate_time_spec(pa, &format!("{ptr}/peak_at"))?;
            }
        }
        if let Some(to) = obj.get("out") {
            if !to.is_null() {
                self.validate_time_spec(to, &format!("{ptr}/out"))?;
            }
        }
        if let Some(vol) = obj.get("volume") {
            if !vol.is_null() {
                self.validate_anim_f64(vol, &format!("{ptr}/volume"))?;
            }
        }
        if let Some(db) = obj.get("gain_db") {
            if !db.is_null() {
                self.validate_anim_f64(db, &format!("{ptr}/gain_db"))?;
            }
        }
        Ok(())
    }

    fn validate_sfx_spec(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.is_string() {
            return Ok(());
        }
        if val.is_object() {
            return self.validate_sfx_params_obj(val, ptr);
        }
        Err(self.err(
            ptr,
            "expected SFX preset name string or sculpted SFX object",
            Some("Example: `\"wood_tap\"` or `{ \"preset\": \"wood_tap\", \"pitch\": -3, \"space\": 0.25 }`.".to_string()),
        ))
    }

    fn validate_sfx_params_obj(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for SFX spec", None));
        };
        self.check_unknown_keys(
            obj,
            ptr,
            "sfx",
            SFX_PARAMS_KEYS,
            &[],
            &[
                ("sfx", "did you mean `preset`?"),
                ("reverb", "did you mean `space`?"),
                ("decay", "did you mean `damping` or `duration`?"),
            ],
        );
        if let Some(syn) = obj.get("synth") {
            if !syn.is_null() {
                self.validate_synth_spec(syn, &format!("{ptr}/synth"))?;
            }
        }
        if let Some(layers) = obj.get("layers") {
            if !layers.is_null() {
                let Some(arr) = layers.as_array() else {
                    return Err(self.err(&format!("{ptr}/layers"), "expected array for `layers`", None));
                };
                for (i, item) in arr.iter().enumerate() {
                    self.validate_sfx_params_obj(item, &format!("{ptr}/layers/{i}"))?;
                }
            }
        }
        Ok(())
    }

    fn validate_synth_spec(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `synth`", None));
        };
        self.check_unknown_keys(obj, ptr, "synth", SYNTH_SPEC_KEYS, &[], &[]);
        if let Some(w) = obj.get("wave") {
            if !w.is_null() {
                self.validate_enum_str(w, crate::sfx::SYNTH_WAVES, "synth wave", &format!("{ptr}/wave"))?;
            }
        }
        if let Some(f) = obj.get("filter") {
            if !f.is_null() {
                self.validate_enum_str(f, crate::sfx::SYNTH_FILTERS, "synth filter", &format!("{ptr}/filter"))?;
            }
        }
        Ok(())
    }

    fn validate_node(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "node must be a JSON object", None));
        };
        let Some(kind) = obj.get("type").and_then(Value::as_str) else {
            return Err(self.err(
                ptr,
                "node is missing required string `type`",
                Some(format!("Valid types: {}", NODE_TYPES.join(", "))),
            ));
        };
        if !NODE_TYPES.contains(&kind) {
            let hint = closest_match(kind, NODE_TYPES)
                .map(|m| format!("did you mean `{m}`?"))
                .unwrap_or_else(|| format!("valid node types: {}", NODE_TYPES.join(", ")));
            return Err(self.err(&format!("{ptr}/type"), format!("unknown node type `{kind}`"), Some(hint)));
        }

        let variant_keys: &[&str] = match kind {
            "group" => &["layout", "fill", "stroke", "radius", "glass", "clip", "children"],
            "rect" => &["fill", "stroke", "radius"],
            "ellipse" => &["fill", "stroke"],
            "path" => &[
                "d",
                "to",
                "morph",
                "kind",
                "sides",
                "radius",
                "inner_radius",
                "points",
                "fill",
                "fill_rule",
                "stroke",
                "dash",
                "dash_offset",
                "trim_start",
                "trim_end",
                "cap",
                "join",
                "rough",
                "boil",
                "feather",
                "texture",
                "texture_amount",
                "texture_scale",
                "texture_angle",
                "texture_color",
            ],
            "text" => &[
                "text",
                "font",
                "size",
                "weight",
                "style",
                "color",
                "stroke",
                "dash",
                "dash_offset",
                "align",
                "line_height",
                "tracking",
                "features",
                "variations",
                "axes",
                "markup",
                "em_color",
                "em_font",
                "em_weight",
                "em_style",
                "em_size",
                "em_highlight",
                "em_underline",
                "em_underline_color",
                "em_rise",
                "em_draw",
                "glyphs",
                "reveal",
                "reveal_softness",
                "reveal_offset",
                "on_path",
                "path_offset",
                "number",
                "decimals",
                "thousands",
                "prefix",
                "suffix",
                "scramble",
                "scramble_chars",
                "skim",
            ],
            "image" => &["src", "fit", "filter"],
            "video" => &["src", "fit", "filter", "trim_in", "speed", "loop", "time"],
            "pointer" => &[
                "style",
                "size",
                "fill",
                "stroke",
                "position",
                "waypoints",
                "clicks",
                "drags",
                "events",
                "click_sfx",
                "key_sfx",
                "click_ring_color",
                "click_ring_radius",
                "click_ring_duration",
                "shadow",
                "constant_screen_size",
            ],
            "spotlight" => &["target", "frames", "dim", "radius", "feather", "padding"],
            "ui_states" => &["states", "fit", "radius"],
            "use" => &["def", "vars", "time_offset"],
            "repeat" => &["def", "template", "count", "items", "stagger"],
            "svg" => &["src", "fit"],
            "lottie" => &["src", "loop"],
            "code" => &[
                "code",
                "language",
                "theme",
                "title",
                "window",
                "background",
                "line_numbers",
                "highlight",
                "highlight_at",
                "type_speed",
                "at",
                "caret",
                "font",
                "size",
                "line_height",
                "padding",
                "radius",
            ],
            "qr" => &["value", "fg", "bg", "quiet_zone", "ecc", "radius"],
            "captions" => &[
                "src",
                "words",
                "style",
                "font",
                "size",
                "weight",
                "color",
                "highlight",
                "spoken",
                "highlight_background",
                "background",
                "uppercase",
                "tracking",
                "max_lines",
                "line_height",
                "align",
                "safe",
                "linger",
            ],
            "window_frame" => &[
                "title",
                "title_font",
                "chrome",
                "bar_height",
                "bar_color",
                "title_color",
                "separator_color",
                "dot_colors",
                "border_color",
                "border_width",
                "radius",
                "shadow",
                "children",
            ],
            "gpu" => &["op", "params", "inputs"],
            _ => &[],
        };

        let aliases: &[(&str, &str)] = &[
            ("border_radius", "did you mean `radius`?"),
            ("corner_radius", "did you mean `radius`?"),
            ("font_size", "did you mean `size`?"),
            ("font_family", "did you mean `font`?"),
            ("font_weight", "did you mean `weight`?"),
            ("letter_spacing", "did you mean `tracking`?"),
            ("background", "did you mean `fill`?"),
            ("bg", "did you mean `fill`?"),
            ("x", "put `x` inside `box: { x, y, width, height }`"),
            ("y", "put `y` inside `box: { x, y, width, height }`"),
            ("width", "put `width` inside `box: { width, height }`"),
            ("height", "put `height` inside `box: { width, height }`"),
            ("scale", "put `scale` inside `transform: { ... }`"),
            ("rotation", "put `rotation` inside `transform: { ... }`"),
            ("translate", "put `translate` inside `transform: { ... }`"),
            ("anchor", "put `anchor` inside `transform: { ... }`"),
            ("blend_mode", "did you mean `blend`?"),
            ("start", "did you mean `in`?"),
            ("end", "did you mean `out`?"),
        ];

        self.check_unknown_keys(
            obj,
            ptr,
            &format!("{kind} node"),
            NODE_COMMON_KEYS,
            variant_keys,
            aliases,
        );

        if let Some(ti) = obj.get("in") {
            if !ti.is_null() {
                self.validate_time_spec(ti, &format!("{ptr}/in"))?;
            }
        }
        if let Some(to) = obj.get("out") {
            if !to.is_null() {
                self.validate_time_spec(to, &format!("{ptr}/out"))?;
            }
        }
        if let Some(bx) = obj.get("box") {
            if !bx.is_null() {
                self.validate_box(bx, &format!("{ptr}/box"))?;
            }
        }
        if let Some(op) = obj.get("opacity") {
            if !op.is_null() {
                self.validate_anim_f64(op, &format!("{ptr}/opacity"))?;
            }
        }
        if let Some(tr) = obj.get("transform") {
            if !tr.is_null() {
                self.validate_transform(tr, &format!("{ptr}/transform"))?;
            }
        }
        if let Some(bl) = obj.get("blend") {
            if !bl.is_null() {
                self.validate_enum_str(bl, BLEND_MODES, "blend mode", &format!("{ptr}/blend"))?;
            }
        }
        if let Some(mask) = obj.get("mask") {
            if !mask.is_null() {
                let mptr = format!("{ptr}/mask");
                let Some(mobj) = mask.as_object() else {
                    return Err(self.err(&mptr, "expected object for `mask`", None));
                };
                self.check_unknown_keys(mobj, &mptr, "mask", MASK_KEYS, &[], &[]);
                if let Some(mode) = mobj.get("mode") {
                    if !mode.is_null() {
                        self.validate_enum_str(mode, MASK_MODES, "mask mode", &format!("{mptr}/mode"))?;
                    }
                }
                match mobj.get("node") {
                    Some(mn) => self.validate_node(mn, &format!("{mptr}/node"))?,
                    None => return Err(self.err(&mptr, "mask requires `node`", None)),
                }
            }
        }
        if let Some(effs) = obj.get("effects") {
            self.validate_effects(effs, &format!("{ptr}/effects"))?;
        }

        self.validate_scalars(kind, obj, ptr)?;

        match kind {
            "group" => {
                if let Some(l) = obj.get("layout") {
                    if !l.is_null() {
                        self.validate_layout(l, &format!("{ptr}/layout"))?;
                    }
                }
                if let Some(f) = obj.get("fill") {
                    if !f.is_null() {
                        self.validate_fill_spec(f, &format!("{ptr}/fill"))?;
                    }
                }
                if let Some(s) = obj.get("stroke") {
                    if !s.is_null() {
                        self.validate_stroke(s, &format!("{ptr}/stroke"))?;
                    }
                }
                if let Some(g) = obj.get("glass") {
                    if !g.is_null() {
                        self.validate_glass(g, &format!("{ptr}/glass"))?;
                    }
                }
                if let Some(ch) = obj.get("children") {
                    let Some(arr) = ch.as_array() else {
                        return Err(self.err(&format!("{ptr}/children"), "expected array for `children`", None));
                    };
                    for (i, c) in arr.iter().enumerate() {
                        self.validate_node(c, &format!("{ptr}/children/{i}"))?;
                    }
                }
            }
            "rect" | "ellipse" => {
                if let Some(f) = obj.get("fill") {
                    if !f.is_null() {
                        self.validate_fill_spec(f, &format!("{ptr}/fill"))?;
                    }
                }
                if let Some(s) = obj.get("stroke") {
                    if !s.is_null() {
                        self.validate_stroke(s, &format!("{ptr}/stroke"))?;
                    }
                }
            }
            "path" => {
                let has_d = obj.get("d").map(Value::is_string).unwrap_or(false);
                let has_kind = obj.get("kind").map(Value::is_string).unwrap_or(false);
                if !has_d && !has_kind {
                    return Err(self.err(
                        ptr,
                        "path node requires SVG path string `d` or preset `kind`",
                        Some("Provide `\"d\": \"M...\"` or `\"kind\": \"star\"|\"polygon\"|\"circle\"|\"line\"|\"polyline\"|\"polygon_points\"`.".to_string()),
                    ));
                }
                if let Some(f) = obj.get("fill") {
                    if !f.is_null() {
                        self.validate_fill_spec(f, &format!("{ptr}/fill"))?;
                    }
                }
                if let Some(s) = obj.get("stroke") {
                    if !s.is_null() {
                        self.validate_stroke(s, &format!("{ptr}/stroke"))?;
                    }
                }
                if let Some(to) = obj.get("to") {
                    if !to.is_null() && !to.is_string() {
                        return Err(self.err(&format!("{ptr}/to"), "`to` on path node must be a string", None));
                    }
                }
                if let Some(r) = obj.get("rough") {
                    if !r.is_null() {
                        self.validate_num_array(r, 2, &format!("{ptr}/rough"))?;
                    }
                }
                for k in ["trim_start", "trim_end", "morph", "dash_offset"] {
                    if let Some(v) = obj.get(k) {
                        if !v.is_null() {
                            self.validate_anim_f64(v, &format!("{ptr}/{k}"))?;
                        }
                    }
                }
            }
            "text" => {
                if let Some(al) = obj.get("align") {
                    if !al.is_null() {
                        self.validate_enum_str(al, TEXT_ALIGNS, "text align", &format!("{ptr}/align"))?;
                    }
                }
                if let Some(s) = obj.get("stroke") {
                    if !s.is_null() {
                        self.validate_stroke(s, &format!("{ptr}/stroke"))?;
                    }
                }
                for k in [
                    "weight",
                    "tracking",
                    "reveal",
                    "path_offset",
                    "number",
                    "scramble",
                    "dash_offset",
                    "em_draw",
                ] {
                    if let Some(v) = obj.get(k) {
                        if !v.is_null() {
                            self.validate_anim_f64(v, &format!("{ptr}/{k}"))?;
                        }
                    }
                }
                if let Some(axes) = obj.get("axes") {
                    if !axes.is_null() {
                        let Some(aobj) = axes.as_object() else {
                            return Err(self.err(&format!("{ptr}/axes"), "expected object mapping axis tag to number/keyframes", None));
                        };
                        for (tag, av) in aobj {
                            self.validate_anim_f64(av, &join_pointer(&format!("{ptr}/axes"), tag))?;
                        }
                    }
                }
                if let Some(ro) = obj.get("reveal_offset") {
                    if !ro.is_null() {
                        self.validate_num_array(ro, 2, &format!("{ptr}/reveal_offset"))?;
                    }
                }
                if let Some(gl) = obj.get("glyphs") {
                    if !gl.is_null() {
                        let gptr = format!("{ptr}/glyphs");
                        let Some(gobj) = gl.as_object() else {
                            return Err(self.err(&gptr, "expected object for `glyphs`", None));
                        };
                        self.check_unknown_keys(gobj, &gptr, "glyphs", GLYPH_ANIM_KEYS, &[], &[]);
                        if gobj.get("stagger").and_then(Value::as_f64).is_none() {
                            return Err(self.err(&gptr, "`glyphs` requires numeric `stagger`", None));
                        }
                        if let Some(off) = gobj.get("offset") {
                            if !off.is_null() {
                                self.validate_anim_vec2(off, &format!("{gptr}/offset"))?;
                            }
                        }
                        if let Some(sc) = gobj.get("scale") {
                            if !sc.is_null() {
                                self.validate_anim_scale(sc, &format!("{gptr}/scale"))?;
                            }
                        }
                        if let Some(op) = gobj.get("opacity") {
                            if !op.is_null() {
                                self.validate_anim_f64(op, &format!("{gptr}/opacity"))?;
                            }
                        }
                        if let Some(rot) = gobj.get("rotation") {
                            if !rot.is_null() {
                                self.validate_anim_f64(rot, &format!("{gptr}/rotation"))?;
                            }
                        }
                    }
                }
            }
            "lottie" => {
                if !obj.get("src").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, "lottie node requires string `src`", None));
                }
            }
            "image" | "svg" => {
                if !obj.get("src").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, format!("{kind} node requires string `src`"), None));
                }
                if let Some(fit) = obj.get("fit") {
                    if !fit.is_null() {
                        self.validate_enum_str(fit, IMAGE_FITS, "image fit", &format!("{ptr}/fit"))?;
                    }
                }
                if kind == "image" {
                    self.validate_optional_enum(obj, "filter", IMAGE_FILTERS, "image filter", ptr)?;
                }
            }
            "video" => {
                if !obj.get("src").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, "video node requires string `src`", None));
                }
                if let Some(fit) = obj.get("fit") {
                    if !fit.is_null() {
                        self.validate_enum_str(fit, IMAGE_FITS, "video fit", &format!("{ptr}/fit"))?;
                    }
                }
                self.validate_optional_enum(obj, "filter", IMAGE_FILTERS, "video filter", ptr)?;
                if let Some(tv) = obj.get("time") {
                    if !tv.is_null() {
                        self.validate_anim_f64(tv, &format!("{ptr}/time"))?;
                    }
                }
            }
            "pointer" => {
                self.validate_optional_enum(obj, "style", POINTER_STYLES, "pointer style", ptr)?;
                if let Some(pos) = obj.get("position") {
                    if !pos.is_null() {
                        self.validate_anim_vec2(pos, &format!("{ptr}/position"))?;
                    }
                }
                if let Some(wps) = obj.get("waypoints") {
                    let Some(arr) = wps.as_array() else {
                        return Err(self.err(&format!("{ptr}/waypoints"), "expected array for `waypoints`", None));
                    };
                    for (i, w) in arr.iter().enumerate() {
                        let wptr = format!("{ptr}/waypoints/{i}");
                        let Some(wobj) = w.as_object() else {
                            return Err(self.err(&wptr, "expected object for pointer waypoint", None));
                        };
                        self.check_unknown_keys(wobj, &wptr, "pointer.waypoint", POINTER_WAYPOINT_KEYS, &[], &[]);
                        match wobj.get("t") {
                            Some(t) => self.validate_time_spec(t, &format!("{wptr}/t"))?,
                            None => return Err(self.err(&wptr, "pointer waypoint requires `t`", None)),
                        }
                        if let Some(p) = wobj.get("pos") {
                            if !p.is_null() {
                                self.validate_num_array(p, 2, &format!("{wptr}/pos"))?;
                            }
                        }
                        if let Some(o) = wobj.get("offset") {
                            if !o.is_null() {
                                self.validate_num_array(o, 2, &format!("{wptr}/offset"))?;
                            }
                        }
                        if let Some(e) = wobj.get("ease") {
                            if !e.is_null() {
                                self.validate_ease(e, &format!("{wptr}/ease"))?;
                            }
                        }
                    }
                }
                if let Some(cls) = obj.get("clicks") {
                    let Some(arr) = cls.as_array() else {
                        return Err(self.err(&format!("{ptr}/clicks"), "expected array for `clicks`", None));
                    };
                    for (i, c) in arr.iter().enumerate() {
                        let cptr = format!("{ptr}/clicks/{i}");
                        let Some(cobj) = c.as_object() else {
                            return Err(self.err(&cptr, "expected object for pointer click", None));
                        };
                        self.check_unknown_keys(cobj, &cptr, "pointer.click", POINTER_CLICK_KEYS, &[], &[]);
                        match cobj.get("t") {
                            Some(t) => self.validate_time_spec(t, &format!("{cptr}/t"))?,
                            None => return Err(self.err(&cptr, "pointer click requires `t`", None)),
                        }
                        if let Some(sfx) = cobj.get("sfx") {
                            if !sfx.is_null() {
                                self.validate_sfx_spec(sfx, &format!("{cptr}/sfx"))?;
                            }
                        }
                    }
                }
                if let Some(csfx) = obj.get("click_sfx") {
                    if !csfx.is_null() {
                        self.validate_sfx_spec(csfx, &format!("{ptr}/click_sfx"))?;
                    }
                }
                if let Some(ksfx) = obj.get("key_sfx") {
                    if !ksfx.is_null() {
                        self.validate_sfx_spec(ksfx, &format!("{ptr}/key_sfx"))?;
                    }
                }
                if let Some(drs) = obj.get("drags") {
                    let Some(arr) = drs.as_array() else {
                        return Err(self.err(&format!("{ptr}/drags"), "expected array for `drags`", None));
                    };
                    for (i, d) in arr.iter().enumerate() {
                        let dptr = format!("{ptr}/drags/{i}");
                        let Some(dobj) = d.as_object() else {
                            return Err(self.err(&dptr, "expected object for pointer drag", None));
                        };
                        self.check_unknown_keys(dobj, &dptr, "pointer.drag", POINTER_DRAG_KEYS, &[], &[]);
                        match dobj.get("from") {
                            Some(t) => self.validate_time_spec(t, &format!("{dptr}/from"))?,
                            None => return Err(self.err(&dptr, "pointer drag requires `from`", None)),
                        }
                        match dobj.get("to") {
                            Some(t) => self.validate_time_spec(t, &format!("{dptr}/to"))?,
                            None => return Err(self.err(&dptr, "pointer drag requires `to`", None)),
                        }
                    }
                }
            }
            "spotlight" => {
                if let Some(tg) = obj.get("target") {
                    if !tg.is_null() {
                        self.validate_target_rect(tg, &format!("{ptr}/target"))?;
                    }
                }
                if let Some(fr) = obj.get("frames") {
                    let Some(arr) = fr.as_array() else {
                        return Err(self.err(&format!("{ptr}/frames"), "expected array for spotlight `frames`", None));
                    };
                    for (i, item) in arr.iter().enumerate() {
                        let fptr = format!("{ptr}/frames/{i}");
                        let Some(fobj) = item.as_object() else {
                            return Err(self.err(&fptr, "expected object for spotlight frame", None));
                        };
                        self.check_unknown_keys(fobj, &fptr, "spotlight.frame", SPOTLIGHT_KEY_KEYS, &[], &[]);
                        match fobj.get("t") {
                            Some(t) => self.validate_time_spec(t, &format!("{fptr}/t"))?,
                            None => return Err(self.err(&fptr, "spotlight frame requires `t`", None)),
                        }
                        match fobj.get("target") {
                            Some(tg) => self.validate_target_rect(tg, &format!("{fptr}/target"))?,
                            None => return Err(self.err(&fptr, "spotlight frame requires `target`", None)),
                        }
                        if let Some(e) = fobj.get("ease") {
                            if !e.is_null() {
                                self.validate_ease(e, &format!("{fptr}/ease"))?;
                            }
                        }
                    }
                }
            }
            "ui_states" => {
                let Some(arr) = obj.get("states").and_then(Value::as_array) else {
                    return Err(self.err(ptr, "ui_states node requires array `states`", None));
                };
                for (i, st) in arr.iter().enumerate() {
                    let sptr = format!("{ptr}/states/{i}");
                    let Some(sobj) = st.as_object() else {
                        return Err(self.err(&sptr, "expected object for ui_states entry", None));
                    };
                    self.check_unknown_keys(sobj, &sptr, "ui_states entry", UI_STATE_KEYS, &[], &[("t", "did you mean `at`?")]);
                    match sobj.get("at") {
                        Some(at) => self.validate_time_spec(at, &format!("{sptr}/at"))?,
                        None => return Err(self.err(&sptr, "ui_states entry requires `at`", None)),
                    }
                    if !sobj.get("src").map(Value::is_string).unwrap_or(false) {
                        return Err(self.err(&sptr, "ui_states entry requires string `src`", None));
                    }
                }
                if let Some(fit) = obj.get("fit") {
                    if !fit.is_null() {
                        self.validate_enum_str(fit, IMAGE_FITS, "ui_states fit", &format!("{ptr}/fit"))?;
                    }
                }
            }
            "use" => {
                if !obj.get("def").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, "use node requires string `def`", None));
                }
            }
            "repeat" => {}
            "code" => {
                if !obj.get("code").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, "code node requires string `code`", None));
                }
                for k in ["highlight_at", "at"] {
                    if let Some(v) = obj.get(k) {
                        if !v.is_null() {
                            self.validate_time_spec(v, &format!("{ptr}/{k}"))?;
                        }
                    }
                }
            }
            "qr" => {
                if !obj.get("value").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, "qr node requires string `value`", None));
                }
            }
            "captions" => {
                let has_src = obj.get("src").map(Value::is_string).unwrap_or(false);
                if let Some(Value::Array(words)) = obj.get("words") {
                    for (i, w) in words.iter().enumerate() {
                        let ok = w.get("word").is_some_and(Value::is_string)
                            && ["start", "end"].iter().all(|k| w.get(*k).is_some_and(Value::is_number));
                        if !ok {
                            return Err(self.err(
                                &format!("{ptr}/words/{i}"),
                                format!("caption word must have `word`, `start` and `end`, got `{w}`"),
                                Some(r#"use {"word": "Why", "start": 0.3, "end": 0.6}"#.to_string()),
                            ));
                        }
                    }
                }
                let has_words = obj.get("words").is_some_and(|w| w.is_string() || w.is_array());
                if !has_src && !has_words {
                    return Err(self.err(ptr, "captions node requires `src` (words JSON/SRT/VTT) or inline `words`", None));
                }
                if let Some(al) = obj.get("align") {
                    if !al.is_null() {
                        self.validate_enum_str(al, TEXT_ALIGNS, "captions align", &format!("{ptr}/align"))?;
                    }
                }
                self.validate_optional_enum(obj, "style", CAPTION_STYLES, "captions style", ptr)?;
                self.validate_optional_enum(obj, "safe", CAPTION_SAFE_AREAS, "captions safe area", ptr)?;
            }
            "window_frame" => {
                self.validate_optional_enum(obj, "chrome", WINDOW_CHROMES, "window chrome", ptr)?;
                if let Some(ch) = obj.get("children") {
                    let Some(arr) = ch.as_array() else {
                        return Err(self.err(&format!("{ptr}/children"), "expected array for `children`", None));
                    };
                    for (i, c) in arr.iter().enumerate() {
                        self.validate_node(c, &format!("{ptr}/children/{i}"))?;
                    }
                }
            }
            "gpu" => {
                if !obj.get("op").map(Value::is_string).unwrap_or(false) {
                    return Err(self.err(ptr, "gpu node requires string `op`", None));
                }
            }
            _ => {}
        }

        Ok(())
    }

    fn validate_box(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `box`", None));
        };
        self.check_unknown_keys(
            obj,
            ptr,
            "box",
            BOX_KEYS,
            &[],
            &[("w", "did you mean `width`?"), ("h", "did you mean `height`?")],
        );
        for k in ["x", "y", "width", "height", "flex_grow"] {
            if let Some(v) = obj.get(k) {
                if !v.is_null() && v.as_f64().is_none() {
                    return Err(self.err(&format!("{ptr}/{k}"), format!("`box.{k}` must be a number"), None));
                }
            }
        }
        if let Some(a) = obj.get("align_self") {
            if !a.is_null() {
                self.validate_enum_str(a, ALIGNS, "align_self", &format!("{ptr}/align_self"))?;
            }
        }
        Ok(())
    }

    fn validate_layout(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `layout`", None));
        };
        self.check_unknown_keys(obj, ptr, "layout", LAYOUT_KEYS, &[], &[]);
        if let Some(d) = obj.get("display") {
            if !d.is_null() {
                self.validate_enum_str(d, DISPLAY_MODES, "layout.display", &format!("{ptr}/display"))?;
            }
        }
        if let Some(d) = obj.get("direction") {
            if !d.is_null() {
                self.validate_enum_str(d, FLEX_DIRECTIONS, "layout.direction", &format!("{ptr}/direction"))?;
            }
        }
        if let Some(a) = obj.get("align") {
            if !a.is_null() {
                self.validate_enum_str(a, ALIGNS, "layout.align", &format!("{ptr}/align"))?;
            }
        }
        if let Some(j) = obj.get("justify") {
            if !j.is_null() {
                self.validate_enum_str(j, JUSTIFIES, "layout.justify", &format!("{ptr}/justify"))?;
            }
        }
        if let Some(p) = obj.get("padding") {
            if !p.is_null() {
                self.validate_padding(p, &format!("{ptr}/padding"))?;
            }
        }
        Ok(())
    }

    fn validate_transform(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `transform`", None));
        };
        self.check_unknown_keys(
            obj,
            ptr,
            "transform",
            TRANSFORM_KEYS,
            &[],
            &[
                ("rotate", "did you mean `rotation`?"),
                ("position", "did you mean `translate`?"),
                ("origin", "did you mean `anchor`?"),
            ],
        );
        if let Some(t) = obj.get("translate") {
            if !t.is_null() {
                self.validate_anim_vec2(t, &format!("{ptr}/translate"))?;
            }
        }
        if let Some(s) = obj.get("scale") {
            if !s.is_null() {
                self.validate_anim_scale(s, &format!("{ptr}/scale"))?;
            }
        }
        for k in ["rotation", "skew", "rotate_x", "rotate_y", "z"] {
            if let Some(v) = obj.get(k) {
                if !v.is_null() {
                    self.validate_anim_f64(v, &format!("{ptr}/{k}"))?;
                }
            }
        }
        if let Some(a) = obj.get("anchor") {
            if !a.is_null() {
                self.validate_num_array(a, 2, &format!("{ptr}/anchor"))?;
            }
        }
        Ok(())
    }

    fn validate_effects(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(arr) = val.as_array() else {
            return Err(self.err(ptr, "expected array for `effects`", None));
        };
        for (i, eff) in arr.iter().enumerate() {
            let eptr = format!("{ptr}/{i}");
            let Some(eobj) = eff.as_object() else {
                return Err(self.err(&eptr, "effect must be a JSON object", None));
            };
            let Some(kind) = eobj.get("type").and_then(Value::as_str) else {
                return Err(self.err(
                    &eptr,
                    "effect is missing string `type`",
                    Some(format!("Valid effect types: {}", EFFECT_TYPES.join(", "))),
                ));
            };
            if !EFFECT_TYPES.contains(&kind) {
                let hint = closest_match(kind, EFFECT_TYPES)
                    .map(|m| format!("did you mean `{m}`?"))
                    .unwrap_or_else(|| format!("valid effect types: {}", EFFECT_TYPES.join(", ")));
                return Err(self.err(&format!("{eptr}/type"), format!("unknown effect type `{kind}`"), Some(hint)));
            }
            let allowed: &[&str] = match kind {
                "blur" => &["type", "radius"],
                "drop_shadow" => &["type", "color", "offset", "opacity", "radius"],
                "grain" => &["type", "amount"],
                "bloom" => &["type", "threshold", "intensity", "radius"],
                "vignette" => &["type", "inner", "outer"],
                "aberration" => &["type", "amount"],
                "glow" => &["type", "intensity", "radius"],
                "film_look" => &["type", "halation", "grain", "grit", "aberration", "lift", "saturation", "softness", "vignette"],
                "adjust" => &["type", "exposure", "contrast", "saturation", "hue", "brightness", "gamma"],
                "lut" => &["type", "src", "amount", "space"],
                "halftone" => &["type", "cell", "angle", "color", "tone"],
                "engrave" => &["type", "spacing", "backdrop", "ink", "paper"],
                "crt" => &["type", "phosphor"],
                "glitch" => &["type", "amount", "roll", "tracking"],
                "stroke_outline" => &["type", "color", "width"],
                "repeater" => &["type", "count", "dx", "dy", "rotate", "scale", "cx", "cy", "fade"],
                "tint" => &["type", "dark", "light"],
                "invert" => &["type", "amount"],
                "threshold" => &["type", "level", "softness"],
                "levels" => &["type", "in_black", "in_white", "gamma", "out_black", "out_white"],
                "wave" => &["type", "amplitude", "wavelength", "phase", "direction"],
                "twirl" => &["type", "center", "radius", "angle"],
                "chroma_key" => &["type", "color", "tolerance", "softness", "spill"],
                "dot_matrix" => &["type", "cell", "color"],
                "light_leak" => &["type", "intensity", "speed", "color"],
                "lens_flare" => &["type", "x", "y", "intensity", "color"],
                "grade" => &["type", "look", "amount"],
                _ => &["type"],
            };
            self.check_unknown_keys(eobj, &eptr, &format!("{kind} effect"), allowed, &[], &[]);
            match kind {
                "blur" => match eobj.get("radius") {
                    Some(r) => self.validate_anim_f64(r, &format!("{eptr}/radius"))?,
                    None => return Err(self.err(&eptr, "blur effect requires `radius`", None)),
                },
                "aberration" | "glitch" => match eobj.get("amount") {
                    Some(a) => self.validate_anim_f64(a, &format!("{eptr}/amount"))?,
                    None => return Err(self.err(&eptr, format!("{kind} effect requires `amount`"), None)),
                },
                "adjust" => {
                    for k in ["exposure", "contrast", "saturation", "hue", "brightness", "gamma"] {
                        if let Some(v) = eobj.get(k) {
                            if !v.is_null() {
                                self.validate_anim_f64(v, &format!("{eptr}/{k}"))?;
                            }
                        }
                    }
                }
                "stroke_outline" => {
                    if let Some(w) = eobj.get("width") {
                        if !w.is_null() {
                            self.validate_anim_f64(w, &format!("{eptr}/width"))?;
                        }
                    }
                }
                "repeater" => {
                    for k in ["dx", "dy", "rotate", "scale"] {
                        if let Some(v) = eobj.get(k) {
                            if !v.is_null() {
                                self.validate_anim_f64(v, &format!("{eptr}/{k}"))?;
                            }
                        }
                    }
                }
                "invert" => {
                    if let Some(a) = eobj.get("amount") {
                        if !a.is_null() {
                            self.validate_anim_f64(a, &format!("{eptr}/amount"))?;
                        }
                    }
                }
                "threshold" => {
                    if let Some(l) = eobj.get("level") {
                        if !l.is_null() {
                            self.validate_anim_f64(l, &format!("{eptr}/level"))?;
                        }
                    }
                }
                "wave" => {
                    for k in ["amplitude", "wavelength", "phase"] {
                        if let Some(v) = eobj.get(k) {
                            if !v.is_null() {
                                self.validate_anim_f64(v, &format!("{eptr}/{k}"))?;
                            }
                        }
                    }
                }
                "twirl" => {
                    if let Some(c) = eobj.get("center") {
                        if !c.is_null() {
                            self.validate_num_array(c, 2, &format!("{eptr}/center"))?;
                        }
                    }
                    if let Some(a) = eobj.get("angle") {
                        if !a.is_null() {
                            self.validate_anim_f64(a, &format!("{eptr}/angle"))?;
                        }
                    }
                }
                "lens_flare" => {
                    for k in ["x", "y"] {
                        if let Some(v) = eobj.get(k) {
                            if !v.is_null() {
                                self.validate_anim_f64(v, &format!("{eptr}/{k}"))?;
                            }
                        }
                    }
                }
                "lut" => {
                    if !eobj.get("src").map(Value::is_string).unwrap_or(false) {
                        return Err(self.err(&eptr, "lut effect requires string `src`", None));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn validate_fill_spec(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.is_string() {
            return Ok(());
        }
        let Some(obj) = val.as_object() else {
            return Err(self.err(
                ptr,
                "expected color string (e.g. `#ffffff`) or gradient object",
                None,
            ));
        };
        self.check_unknown_keys(obj, ptr, "gradient", GRADIENT_KEYS, &[], &[]);
        if let Some(k) = obj.get("kind") {
            if !k.is_null() {
                self.validate_enum_str(k, GRADIENT_KINDS, "gradient.kind", &format!("{ptr}/kind"))?;
            }
        }
        if let Some(sp) = obj.get("space") {
            if !sp.is_null() {
                self.validate_enum_str(sp, &["linear", "srgb"], "gradient.space", &format!("{ptr}/space"))?;
            }
        }
        let Some(stops) = obj.get("stops").and_then(Value::as_array) else {
            return Err(self.err(ptr, "gradient requires array `stops`", None));
        };
        for (i, st) in stops.iter().enumerate() {
            let sptr = format!("{ptr}/stops/{i}");
            let Some(sobj) = st.as_object() else {
                return Err(self.err(&sptr, "gradient stop must be an object", None));
            };
            self.check_unknown_keys(sobj, &sptr, "gradient stop", GRADIENT_STOP_KEYS, &[], &[]);
            if sobj.get("at").and_then(Value::as_f64).is_none() {
                return Err(self.err(&sptr, "gradient stop requires numeric `at`", None));
            }
            if !sobj.get("color").map(Value::is_string).unwrap_or(false) {
                return Err(self.err(&sptr, "gradient stop requires string `color`", None));
            }
        }
        Ok(())
    }

    fn validate_stroke(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object `{ color, width }` for `stroke`", None));
        };
        self.check_unknown_keys(obj, ptr, "stroke", STROKE_KEYS, &[], &[]);
        if !obj.get("color").map(Value::is_string).unwrap_or(false) {
            return Err(self.err(ptr, "stroke requires string `color`", None));
        }
        if obj.get("width").and_then(Value::as_f64).is_none() {
            return Err(self.err(ptr, "stroke requires numeric `width`", None));
        }
        Ok(())
    }

    fn validate_glass(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        let Some(obj) = val.as_object() else {
            return Err(self.err(ptr, "expected object for `glass`", None));
        };
        self.check_unknown_keys(obj, ptr, "glass", GLASS_KEYS, &[], &[]);
        Ok(())
    }

    fn validate_padding(&self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.as_f64().is_some() {
            return Ok(());
        }
        if let Some(arr) = val.as_array() {
            if (arr.len() == 2 || arr.len() == 4) && arr.iter().all(|x| x.as_f64().is_some()) {
                return Ok(());
            }
        }
        Err(self.err(
            ptr,
            "invalid `padding` value",
            Some("Use a number (`24`), `[vertical, horizontal]`, or `[top, right, bottom, left]`.".to_string()),
        ))
    }

    fn validate_targets_file(&self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.is_string() {
            return Ok(());
        }
        if let Some(arr) = val.as_array() {
            if arr.iter().all(Value::is_string) {
                return Ok(());
            }
        }
        Err(self.err(
            ptr,
            "invalid `targets_file`",
            Some("Use a path string or an array of path strings.".to_string()),
        ))
    }

    fn validate_target_rect(&self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.is_string() {
            return Ok(());
        }
        if let Some(arr) = val.as_array() {
            if arr.len() == 4 && arr.iter().all(|x| x.as_f64().is_some()) {
                return Ok(());
            }
        }
        Err(self.err(
            ptr,
            "invalid target rect",
            Some("Use a named target string (e.g. `\"canvas\"`, `\"row\"`) or `[x, y, width, height]`.".to_string()),
        ))
    }

    fn validate_time_spec(&self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.as_f64().is_some() || val.is_string() {
            return Ok(());
        }
        Err(self.err(
            ptr,
            format!("invalid time value `{val}`"),
            Some("Use a number in seconds (`1.5`) or a time/marker string (`\"1.5s\"`, `\"@intro + 0.2s\"`).".to_string()),
        ))
    }

    fn validate_num_array(&self, val: &Value, len: usize, ptr: &str) -> Result<(), SceneParseError> {
        if let Some(arr) = val.as_array() {
            if arr.len() == len && arr.iter().all(|x| x.as_f64().is_some()) {
                return Ok(());
            }
        }
        Err(self.err(ptr, format!("expected array of {len} numbers"), None))
    }

    fn validate_enum_str(
        &self,
        val: &Value,
        allowed: &[&str],
        label: &str,
        ptr: &str,
    ) -> Result<(), SceneParseError> {
        let Some(s) = val.as_str() else {
            return Err(self.err(
                ptr,
                format!("expected string for {label}"),
                Some(format!("Valid values: {}", allowed.join(", "))),
            ));
        };
        if allowed.contains(&s) {
            return Ok(());
        }
        let hint = closest_match(s, allowed)
            .map(|m| format!("did you mean `{m}`?"))
            .unwrap_or_else(|| format!("valid values: {}", allowed.join(", ")));
        Err(self.err(ptr, format!("unknown {label} `{s}`"), Some(hint)))
    }

    fn validate_optional_enum(
        &self,
        obj: &serde_json::Map<String, Value>,
        key: &str,
        allowed: &[&str],
        label: &str,
        ptr: &str,
    ) -> Result<(), SceneParseError> {
        match obj.get(key) {
            Some(v) if !v.is_null() && !is_placeholder(v) => {
                self.validate_enum_str(v, allowed, label, &format!("{ptr}/{key}"))
            }
            _ => Ok(()),
        }
    }

    fn validate_scalars(
        &self,
        kind: &str,
        obj: &serde_json::Map<String, Value>,
        ptr: &str,
    ) -> Result<(), SceneParseError> {
        let (numbers, strings, bools): (&[&str], &[&str], &[&str]) = match kind {
            "group" => (&["radius"], &[], &["clip"]),
            "rect" => (&["radius"], &[], &[]),
            "path" => (&[], &["cap", "join"], &[]),
            "text" => (
                &["size", "line_height", "decimals"],
                &["text", "font", "color", "em_color", "em_font", "on_path", "prefix", "suffix"],
                &["skim"],
            ),
            "video" => (&["trim_in", "speed"], &[], &["loop"]),
            "pointer" => (
                &["size"],
                &["fill", "stroke", "events"],
                &["constant_screen_size"],
            ),
            "spotlight" => (&["radius", "feather", "padding"], &["dim"], &[]),
            "ui_states" => (&["radius"], &[], &[]),
            "use" => (&["time_offset"], &["def"], &[]),
            "repeat" => (&["count", "stagger"], &["def"], &[]),
            "code" => (
                &["type_speed", "size", "line_height", "padding", "radius"],
                &["code", "language", "theme", "title", "highlight", "font"],
                &["window", "background", "line_numbers", "caret"],
            ),
            "qr" => (&["quiet_zone", "radius"], &["fg", "bg", "ecc"], &[]),
            "captions" => (
                &["size", "weight", "tracking", "max_lines", "line_height", "linger"],
                &[
                    "src",
                    "font",
                    "color",
                    "highlight",
                    "spoken",
                    "highlight_background",
                    "background",
                ],
                &["uppercase"],
            ),
            "window_frame" => (
                &["bar_height", "border_width", "radius"],
                &["title", "bar_color", "title_color", "border_color"],
                &["shadow"],
            ),
            _ => (&[], &[], &[]),
        };
        for (keys, expected) in [(numbers, "a number"), (strings, "a string"), (bools, "true or false")] {
            for key in keys {
                let Some(v) = obj.get(*key) else { continue };
                let ok = v.is_null()
                    || is_placeholder(v)
                    || match expected {
                        "a number" => v.is_number(),
                        "a string" => v.is_string(),
                        _ => v.is_boolean(),
                    };
                if ok {
                    continue;
                }
                return Err(self.err(
                    &format!("{ptr}/{key}"),
                    format!("`{key}` on {kind} node must be {expected}, got `{v}`"),
                    scalar_hint(key, expected, v),
                ));
            }
        }
        let colors: &[&str] = match kind {
            "text" => &["color", "em_color"],
            "pointer" => &["fill", "stroke"],
            "qr" => &["fg", "bg"],
            "spotlight" => &["dim"],
            "captions" => &["color", "highlight", "spoken", "highlight_background", "background"],
            "window_frame" => &["bar_color", "title_color", "border_color"],
            _ => &[],
        };
        for key in colors {
            let Some(c) = obj.get(*key).and_then(Value::as_str) else {
                continue;
            };
            if c.contains("{{") || is_hex_color(c) {
                continue;
            }
            return Err(self.err(
                &format!("{ptr}/{key}"),
                format!("`{key}` on {kind} node is not a color: `{c}`"),
                Some("use #rgb, #rrggbb or #rrggbbaa".to_string()),
            ));
        }
        for key in ["font", "em_font"] {
            let Some(id) = obj.get(key).and_then(Value::as_str) else {
                continue;
            };
            let bundled = crate::layout::BUNDLED_FONT_IDS;
            if id.starts_with("ultrafast:") && !id.contains("{{") && !bundled.contains(&id) {
                let hint = closest_match(id, bundled)
                    .map(|m| format!("did you mean `{m}`?"))
                    .unwrap_or_else(|| format!("bundled fonts: {}", bundled.join(", ")));
                return Err(self.err(
                    &format!("{ptr}/{key}"),
                    format!("unknown bundled font `{id}`"),
                    Some(hint),
                ));
            }
        }
        Ok(())
    }

    fn validate_ease(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if let Some(s) = val.as_str() {
            if NAMED_EASES.contains(&s) {
                return Ok(());
            }
            let suggestion = match s {
                "ease_out" | "easeOut" => Some("did you mean `out_cubic`, `out_quad`, or `snappy`?".to_string()),
                "ease_in" | "easeIn" => Some("did you mean `in_cubic`, `in_quad`, or `whip_in`?".to_string()),
                "ease_in_out" | "easeInOut" | "ease" => Some("did you mean `in_out_cubic` or `in_out_quad`?".to_string()),
                "step" | "stepped" => Some("did you mean `hold`, `on_twos`, or `{ \"steps\": 4 }`?".to_string()),
                _ => closest_match(s, NAMED_EASES).map(|m| format!("did you mean `{m}`?")),
            };
            let hint = suggestion.unwrap_or_else(|| format!("valid eases: {}", NAMED_EASES.join(", ")));
            return Err(self.err(ptr, format!("unknown ease `{s}`"), Some(hint)));
        }
        if let Some(obj) = val.as_object() {
            if let Some(b) = obj.get("bezier") {
                return self.validate_num_array(b, 4, &format!("{ptr}/bezier"));
            }
            if let Some(s) = obj.get("spring") {
                return self.validate_num_array(s, 2, &format!("{ptr}/spring"));
            }
            if let Some(st) = obj.get("steps") {
                if st.as_u64().is_some() {
                    return Ok(());
                }
                return Err(self.err(&format!("{ptr}/steps"), "`steps` must be a positive integer", None));
            }
        }
        Err(self.err(
            ptr,
            format!("invalid ease `{val}`"),
            Some("Use a named ease (`\"snappy\"`, `\"heavy_settle\"`, `\"hold\"`), `{ \"bezier\": [x1,y1,x2,y2] }`, `{ \"spring\": [zeta, cycles] }`, or `{ \"steps\": N }`.".to_string()),
        ))
    }

    fn validate_anim_f64(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.as_f64().is_some() {
            return Ok(());
        }
        if let Some(arr) = val.as_array() {
            for (i, item) in arr.iter().enumerate() {
                self.validate_keyframe(item, &format!("{ptr}/{i}"), |v, vptr, s| {
                    if v.as_f64().is_some() {
                        Ok(())
                    } else {
                        Err(s.err(vptr, format!("keyframe `v` must be a number, got `{v}`"), None))
                    }
                })?;
            }
            return Ok(());
        }
        Err(self.err(
            ptr,
            format!("expected number or keyframe array, got `{val}`"),
            Some("Use a number (`1.0`) or `[{\"t\": 0, \"v\": 0, \"ease\": \"snappy\"}, {\"t\": 1, \"v\": 1}]`.".to_string()),
        ))
    }

    fn validate_anim_vec2(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if let Some(arr) = val.as_array() {
            if arr.len() == 2 && arr.iter().all(|x| x.as_f64().is_some()) {
                return Ok(());
            }
            if arr.iter().all(Value::is_object) {
                for (i, item) in arr.iter().enumerate() {
                    self.validate_keyframe(item, &format!("{ptr}/{i}"), |v, vptr, s| {
                        s.validate_num_array(v, 2, vptr)
                    })?;
                }
                return Ok(());
            }
        }
        Err(self.err(
            ptr,
            format!("expected `[x, y]` or keyframe array, got `{val}`"),
            Some("Use `[x, y]` or `[{\"t\": 0, \"v\": [0, 40]}, {\"t\": 1, \"v\": [0, 0]}]`.".to_string()),
        ))
    }

    fn validate_anim_scale(&mut self, val: &Value, ptr: &str) -> Result<(), SceneParseError> {
        if val.as_f64().is_some() {
            return Ok(());
        }
        if let Some(arr) = val.as_array() {
            if arr.len() == 2 && arr.iter().all(|x| x.as_f64().is_some()) {
                return Ok(());
            }
            if arr.iter().all(Value::is_object) {
                for (i, item) in arr.iter().enumerate() {
                    self.validate_keyframe(item, &format!("{ptr}/{i}"), |v, vptr, s| {
                        if v.as_f64().is_some() {
                            return Ok(());
                        }
                        if let Some(a) = v.as_array() {
                            if a.len() == 2 && a.iter().all(|x| x.as_f64().is_some()) {
                                return Ok(());
                            }
                        }
                        Err(s.err(vptr, format!("scale keyframe `v` must be a number or `[sx, sy]`, got `{v}`"), None))
                    })?;
                }
                return Ok(());
            }
        }
        Err(self.err(
            ptr,
            format!("expected number, `[sx, sy]`, or keyframe array for `scale`, got `{val}`"),
            None,
        ))
    }

    fn validate_keyframe<F>(
        &mut self,
        item: &Value,
        ptr: &str,
        check_v: F,
    ) -> Result<(), SceneParseError>
    where
        F: Fn(&Value, &str, &Self) -> Result<(), SceneParseError>,
    {
        let Some(obj) = item.as_object() else {
            return Err(self.err(ptr, "keyframe must be an object `{ \"t\": ..., \"v\": ... }`", None));
        };
        self.check_unknown_keys(
            obj,
            ptr,
            "keyframe",
            &["t", "v", "ease"],
            &[],
            &[
                ("time", "did you mean `t`?"),
                ("value", "did you mean `v`?"),
                ("easing", "did you mean `ease`?"),
            ],
        );
        match obj.get("t") {
            Some(t) => self.validate_time_spec(t, &format!("{ptr}/t"))?,
            None => return Err(self.err(ptr, "keyframe is missing required `t`", None)),
        }
        match obj.get("v") {
            Some(v) => check_v(v, &format!("{ptr}/v"), self)?,
            None => return Err(self.err(ptr, "keyframe is missing required `v`", None)),
        }
        if let Some(ease) = obj.get("ease") {
            if !ease.is_null() {
                self.validate_ease(ease, &format!("{ptr}/ease"))?;
            }
        }
        Ok(())
    }
}

fn is_hex_color(c: &str) -> bool {
    c.strip_prefix('#')
        .is_some_and(|h| matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|d| d.is_ascii_hexdigit()))
}

fn is_placeholder(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.contains("{{"))
}

fn scalar_hint(key: &str, expected: &str, v: &Value) -> Option<String> {
    if v.is_array() && expected == "a number" {
        return Some(format!("`{key}` can't be animated; animate `transform.scale` or `opacity` instead"));
    }
    if expected == "a number" {
        let digits: String = v
            .as_str()?
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if !digits.is_empty() {
            return Some(format!("write `\"{key}\": {digits}`"));
        }
    }
    None
}

fn closest_match<'a>(needle: &str, candidates: &[&'a str]) -> Option<&'a str> {
    let mut best: Option<(&'a str, usize)> = None;
    let n_low = needle.to_ascii_lowercase();
    for &cand in candidates {
        let d = levenshtein(&n_low, &cand.to_ascii_lowercase());
        let max_dist = (cand.len().max(n_low.len()) / 2).clamp(1, 3);
        if d <= max_dist && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((cand, d));
        }
    }
    best.map(|(c, _)| c)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ac) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}
