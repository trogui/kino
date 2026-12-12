use crate::curve::{Anim, Ease, ResolvedAnim};
use crate::sfx::{SfxParams, SfxSpec, SynthSpec};
use crate::time::TimeSpec;
use crate::validate::{index_json_lines, validate_scene_value, SceneParseError, UnknownField};
use anyhow::Context;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TreatmentMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staging: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spark: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SparkMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SceneMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub treatment: Option<TreatmentMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spark: Option<SparkMeta>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TargetsFileSpec {
    Single(String),
    Multiple(Vec<String>),
}

impl TargetsFileSpec {
    pub fn paths(&self) -> Vec<&str> {
        match self {
            Self::Single(s) => vec![s.as_str()],
            Self::Multiple(v) => v.iter().map(String::as_str).collect(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioDuckSpec {
    pub under: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioBusSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duck: Option<AudioDuckSpec>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioMixSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub true_peak: Option<f64>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub buses: BTreeMap<String, AudioBusSpec>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CuesSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, TimeSpec>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ResolvedCues {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    #[default]
    Cut,
    Crossfade,
    Dip,
    Wipe,
    Push,
    Slide,
    Iris,
    Zoom,
    Dissolve,
    Glitch,
    Blur,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShotTransition {
    #[serde(default)]
    pub kind: TransitionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub softness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx: Option<SfxSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx_volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx_offset: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShotSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<TimeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<TimeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<FillSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub markers: BTreeMap<String, TimeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<ShotTransition>,
    #[serde(default)]
    pub over: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioTrack>,
    #[serde(default)]
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedShot {
    pub id: String,
    pub start: f64,
    pub duration: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<FillSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<ResolvedCamera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<ShotTransition>,
    #[serde(default)]
    pub over: bool,
    pub nodes: Vec<ResolvedNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EventWaypoint {
    pub t: f64,
    pub pos: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EventClick {
    pub t: f64,
    pub pos: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(rename = "box", default, skip_serializing_if = "Option::is_none")]
    pub box_rect: Option<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "DragTiming")]
pub struct EventDrag {
    pub from: f64,
    pub to: f64,
}

// Capture stores coordinates in from/to. Inline event data uses those keys for times.
#[derive(Deserialize)]
#[serde(untagged)]
enum DragTiming {
    Captured { from_t: f64, to_t: f64 },
    Inline { from: f64, to: f64 },
}

impl From<DragTiming> for EventDrag {
    fn from(value: DragTiming) -> Self {
        match value {
            DragTiming::Captured { from_t, to_t } => Self {
                from: from_t,
                to: to_t,
            },
            DragTiming::Inline { from, to } => Self { from, to },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EventKey {
    pub t: f64,
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ClipEvents {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub boxes: BTreeMap<String, [f64; 4]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<EventWaypoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clicks: Vec<EventClick>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drags: Vec<EventDrag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<EventKey>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CameraFollowSpec {
    #[serde(alias = "events")]
    pub pointer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_zoom: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_hold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dead_zone: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clamp_to_canvas: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SoundSeed {
    Int(u64),
    Text(String),
}

impl SoundSeed {
    pub fn to_u64(&self) -> u64 {
        match self {
            SoundSeed::Int(n) => crate::sfx::mix64(*n ^ 0x50A7_D5EE_D123_4567),
            SoundSeed::Text(s) => crate::sfx::mix64(crate::sfx::fnv1a_64(s.as_bytes())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Scene {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<SceneMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_seed: Option<SoundSeed>,
    pub canvas: Canvas,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub markers: BTreeMap<String, TimeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cues: Option<CuesSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<AudioMixSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioTrack>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub targets: BTreeMap<String, [f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets_file: Option<TargetsFileSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, ClipEvents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events_file: Option<TargetsFileSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub defs: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<ShotSpec>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hud: Vec<Node>,
    #[serde(skip)]
    #[schemars(skip)]
    pub unknown_fields: Vec<UnknownField>,
    #[serde(skip)]
    #[schemars(skip)]
    pub caption_sources: BTreeMap<String, String>,
    #[serde(skip)]
    #[schemars(skip)]
    pub media_dimensions: BTreeMap<String, [u32; 2]>,
}

pub fn parse_scene(raw: &str) -> Result<Scene, SceneParseError> {
    let mut doc: Value = serde_json::from_str(raw).map_err(|e| SceneParseError::Syntax {
        line: e.line(),
        column: e.column(),
        message: e.to_string(),
    })?;
    let lines = index_json_lines(raw);
    let vars_value = doc.as_object_mut().and_then(|obj| obj.remove("vars"));
    if let Some(Value::Object(map)) = &vars_value {
        let mut vars: BTreeMap<String, Value> =
            map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for _ in 0..4 {
            let snapshot = vars.clone();
            let mut changed = false;
            for (key, val) in vars.iter_mut() {
                let mut scoped = snapshot.clone();
                scoped.remove(key);
                let before = val.clone();
                crate::expand::substitute_value(val, &scoped);
                changed |= *val != before;
            }
            if !changed {
                break;
            }
        }
        crate::expand::substitute_value(&mut doc, &vars);
    }
    if let (Some(obj), Some(v)) = (doc.as_object_mut(), vars_value) {
        obj.insert("vars".to_string(), v);
    }
    let unknown_fields = validate_scene_value(&doc, &lines)?;
    let mut scene: Scene = serde_json::from_value(doc)?;
    scene.unknown_fields = unknown_fields;
    Ok(scene)
}

pub fn hydrate_targets(scene: &mut Scene, base_dir: &Path) -> anyhow::Result<()> {
    let Some(tf) = scene.targets_file.clone() else {
        return Ok(());
    };
    for rel in tf.paths() {
        let tpath = if Path::new(rel).is_absolute() {
            PathBuf::from(rel)
        } else {
            base_dir.join(rel)
        };
        let raw_t = std::fs::read_to_string(&tpath)
            .with_context(|| format!("failed to read targets_file {}", tpath.display()))?;
        let val: Value = serde_json::from_str(&raw_t)
            .with_context(|| format!("failed to parse targets_file {}", tpath.display()))?;
        let map = val
            .get("boxes")
            .and_then(Value::as_object)
            .or_else(|| val.as_object());
        if let Some(obj) = map {
            for (k, v) in obj {
                if let Some(arr) = v.as_array() {
                    if arr.len() == 4 {
                        if let (Some(x), Some(y), Some(w), Some(h)) = (
                            arr[0].as_f64(),
                            arr[1].as_f64(),
                            arr[2].as_f64(),
                            arr[3].as_f64(),
                        ) {
                            scene.targets.entry(k.clone()).or_insert([x, y, w, h]);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn hydrate_events(scene: &mut Scene, base_dir: &Path) -> anyhow::Result<()> {
    let Some(ef) = scene.events_file.clone() else {
        return Ok(());
    };
    for rel in ef.paths() {
        let epath = if Path::new(rel).is_absolute() {
            PathBuf::from(rel)
        } else {
            base_dir.join(rel)
        };
        let raw_e = std::fs::read_to_string(&epath)
            .with_context(|| format!("failed to read events_file {}", epath.display()))?;
        let val: Value = serde_json::from_str(&raw_e)
            .with_context(|| format!("failed to parse events_file {}", epath.display()))?;
        if let Some(top_boxes) = val.get("boxes").and_then(Value::as_object) {
            for (k, v) in top_boxes {
                if let Some(arr) = parse_rect4(v) {
                    scene.targets.entry(k.clone()).or_insert(arr);
                }
            }
        }
        if let Some(clips) = val.get("clips").and_then(Value::as_object) {
            for (clip_name, clip_val) in clips {
                if let Ok(clip) = serde_json::from_value::<ClipEvents>(clip_val.clone()) {
                    for (bk, brect) in &clip.boxes {
                        scene.targets.entry(bk.clone()).or_insert(*brect);
                        scene
                            .targets
                            .entry(format!("{clip_name}.{bk}"))
                            .or_insert(*brect);
                    }
                    scene.events.entry(clip_name.clone()).or_insert(clip);
                }
            }
        } else if let Ok(clip) = serde_json::from_value::<ClipEvents>(val) {
            for (bk, brect) in &clip.boxes {
                scene.targets.entry(bk.clone()).or_insert(*brect);
            }
            scene.events.entry("default".to_string()).or_insert(clip);
        }
    }
    Ok(())
}

fn parse_rect4(v: &Value) -> Option<[f64; 4]> {
    let arr = v.as_array()?;
    if arr.len() != 4 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?, arr[3].as_f64()?])
}

pub fn hydrate_caption_sources(scene: &mut Scene, base_dir: &Path) {
    fn collect_nodes(nodes: &[Node], base_dir: &Path, out: &mut BTreeMap<String, String>) {
        for n in nodes {
            match &n.content {
                NodeContent::Captions { src: Some(s), .. } => {
                    if !out.contains_key(s) && !s.contains("{{") {
                        let p = Path::new(s);
                        let full = if p.is_absolute() {
                            p.to_path_buf()
                        } else {
                            base_dir.join(p)
                        };
                        if let Ok(text) = std::fs::read_to_string(&full) {
                            out.insert(s.clone(), text);
                        }
                    }
                }
                NodeContent::Group { children, .. }
                | NodeContent::WindowFrame { children, .. } => {
                    collect_nodes(children, base_dir, out);
                }
                _ => {}
            }
        }
    }
    let mut out = std::mem::take(&mut scene.caption_sources);
    collect_nodes(&scene.nodes, base_dir, &mut out);
    for shot in &scene.shots {
        collect_nodes(&shot.nodes, base_dir, &mut out);
    }
    collect_nodes(&scene.hud, base_dir, &mut out);
    scene.caption_sources = out;
}

pub fn probe_media_dimensions(path: &Path) -> Option<[u32; 2]> {
    if let Some((w, h)) = probe_image_dimensions(path) {
        if w > 0 && h > 0 {
            return Some([w, h]);
        }
    }
    let output = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    let (ws, hs) = line.split_once('x')?;
    let w = ws.trim().parse::<u32>().ok()?;
    let h = hs.trim().parse::<u32>().ok()?;
    if w > 0 && h > 0 {
        Some([w, h])
    } else {
        None
    }
}

fn probe_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(4096);
    file.take(65536).read_to_end(&mut bytes).ok()?;
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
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

pub fn hydrate_media_dimensions(scene: &mut Scene, base_dir: &Path) {
    fn collect_nodes(nodes: &[Node], base_dir: &Path, out: &mut BTreeMap<String, [u32; 2]>) {
        for n in nodes {
            if let Some(mask) = &n.mask {
                collect_nodes(std::slice::from_ref(&mask.node), base_dir, out);
            }
            match &n.content {
                NodeContent::Image {
                    src,
                    filter: Some(ImageFilter::Nearest),
                    ..
                }
                | NodeContent::Video {
                    src,
                    filter: Some(ImageFilter::Nearest),
                    ..
                } => {
                    if !out.contains_key(src) && !src.contains("{{") {
                        let p = Path::new(src);
                        let full = if p.is_absolute() {
                            p.to_path_buf()
                        } else {
                            base_dir.join(p)
                        };
                        if let Some(dims) = probe_media_dimensions(&full) {
                            out.insert(src.clone(), dims);
                        }
                    }
                }
                NodeContent::Group { children, .. }
                | NodeContent::WindowFrame { children, .. } => {
                    collect_nodes(children, base_dir, out);
                }
                _ => {}
            }
        }
    }
    let mut out = std::mem::take(&mut scene.media_dimensions);
    collect_nodes(&scene.nodes, base_dir, &mut out);
    for shot in &scene.shots {
        collect_nodes(&shot.nodes, base_dir, &mut out);
    }
    collect_nodes(&scene.hud, base_dir, &mut out);
    scene.media_dimensions = out;
}

pub fn load_scene_from_path(path: &Path) -> anyhow::Result<Scene> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let mut scene = parse_scene(&text)
        .with_context(|| format!("failed to parse kino scene {}", path.display()))?;
    let base = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    hydrate_targets(&mut scene, base)?;
    hydrate_events(&mut scene, base)?;
    hydrate_caption_sources(&mut scene, base);
    hydrate_media_dimensions(&mut scene, base);
    Ok(scene)
}

fn default_version() -> String {
    "0.1".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: f64,
    pub duration: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<FillSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_blur: Option<MotionBlurSpec>,
}

fn default_fps() -> f64 {
    60.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MotionBlurSpec {
    #[serde(default = "default_mb_samples")]
    pub samples: u32,
    #[serde(default = "default_mb_shutter")]
    pub shutter: f64,
}

fn default_mb_samples() -> u32 {
    6
}

fn default_mb_shutter() -> f64 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TargetRect {
    Named(String),
    Box([f64; 4]),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CameraFrameKey {
    pub t: TimeSpec,
    pub target: TargetRect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_zoom: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clamp_to_canvas: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PointerDrag {
    pub from: TimeSpec,
    pub to: TimeSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PointerWaypoint {
    pub t: TimeSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PointerClick {
    pub t: TimeSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx: Option<SfxSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpotlightKey {
    pub t: TimeSpec,
    pub target: TargetRect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UiStateEntry {
    pub at: TimeSpec,
    pub src: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CameraSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan: Option<Anim<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Vec<CameraFrameKey>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<CameraFollowSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shake: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haze: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haze_amount: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aperture: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<EffectSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioTrack {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx: Option<SfxSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<String>,
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub time_in: Option<TimeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_at: Option<TimeSpec>,
    #[serde(rename = "out", default, skip_serializing_if = "Option::is_none")]
    pub time_out: Option<TimeSpec>,
    #[serde(default)]
    pub trim_in: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_db: Option<Anim<f64>>,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default = "default_rate")]
    pub rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chord: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strum: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damping: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan_to: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vary: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synth: Option<SynthSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<SfxParams>,
}

impl AudioTrack {
    pub fn sfx_params(&self) -> Option<SfxParams> {
        if self.sfx.is_none() && self.synth.is_none() && self.layers.is_empty() {
            return None;
        }
        let mut p = self.sfx.as_ref().map(SfxSpec::to_params).unwrap_or_default();
        if self.pitch.is_some() {
            p.pitch = self.pitch;
        }
        if self.note.is_some() {
            p.note = self.note.clone();
        }
        if !self.chord.is_empty() {
            p.chord = self.chord.clone();
        }
        if self.strum.is_some() {
            p.strum = self.strum;
        }
        if self.freq.is_some() {
            p.freq = self.freq;
        }
        if self.duration.is_some() {
            p.duration = self.duration;
        }
        if self.brightness.is_some() {
            p.brightness = self.brightness;
        }
        if self.damping.is_some() {
            p.damping = self.damping;
        }
        if self.material.is_some() {
            p.material = self.material.clone();
        }
        if self.pan.is_some() {
            p.pan = self.pan;
        }
        if self.pan_to.is_some() {
            p.pan_to = self.pan_to;
        }
        if self.space.is_some() {
            p.space = self.space;
        }
        if self.drive.is_some() {
            p.drive = self.drive;
        }
        if self.reverse {
            p.reverse = true;
        }
        if self.seed.is_some() {
            p.seed = self.seed;
        }
        if self.vary.is_some() {
            p.vary = self.vary;
        }
        if self.bpm.is_some() {
            p.bpm = self.bpm;
        }
        if self.synth.is_some() {
            p.synth = self.synth.clone();
        }
        if !self.layers.is_empty() {
            p.layers = self.layers.clone();
        }
        Some(p)
    }
}

fn default_rate() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum FillSpec {
    Color(String),
    Gradient(GradientSpec),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GradientSpec {
    #[serde(default)]
    pub kind: GradientKind,
    pub stops: Vec<GradientStop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
    Conic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GradientStop {
    pub at: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StrokeSpec {
    pub color: String,
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GlassSpec {
    #[serde(default = "default_glass_frost")]
    pub frost: f64,
    #[serde(default = "default_glass_bend")]
    pub bend: f64,
    #[serde(default = "default_glass_bevel")]
    pub bevel: f64,
    #[serde(default = "default_glass_lift")]
    pub lift: f64,
}

fn default_glass_frost() -> f64 {
    24.0
}
fn default_glass_bend() -> f64 {
    32.0
}
fn default_glass_bevel() -> f64 {
    30.0
}
fn default_glass_lift() -> f64 {
    0.06
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoxSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex_grow: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_self: Option<Align>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutSpec {
    #[serde(default)]
    pub display: DisplayMode,
    #[serde(default)]
    pub direction: FlexDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<PaddingSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify: Option<Justify>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    #[default]
    Flex,
    Grid,
    Absolute,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlexDirection {
    #[default]
    Column,
    Row,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PaddingSpec {
    Uniform(f64),
    Axes([f64; 2]),
    Sides([f64; 4]),
}

impl PaddingSpec {
    pub fn to_sides(&self) -> [f64; 4] {
        match self {
            PaddingSpec::Uniform(v) => [*v, *v, *v, *v],
            PaddingSpec::Axes([v, h]) => [*v, *h, *v, *h],
            PaddingSpec::Sides(s) => *s,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ScaleValue {
    Uniform(f64),
    XY([f64; 2]),
}

impl ScaleValue {
    pub fn to_xy(self) -> [f64; 2] {
        match self {
            ScaleValue::Uniform(v) => [v, v],
            ScaleValue::XY(xy) => xy,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TransformSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translate: Option<Anim<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Anim<ScaleValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_x: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_y: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    Add,
    Subtract,
    Divide,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MaskMode {
    #[default]
    Alpha,
    AlphaInverted,
    Luma,
    LumaInverted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MaskSpec {
    #[serde(default)]
    pub mode: MaskMode,
    pub node: Node,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EffectSpec {
    Blur {
        radius: Anim<f64>,
    },
    DropShadow {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_shadow_offset")]
        offset: [f64; 2],
        #[serde(default = "default_shadow_opacity")]
        opacity: f64,
        #[serde(default = "default_shadow_radius")]
        radius: f64,
    },
    Grain {
        #[serde(default = "default_grain_amount")]
        amount: f64,
    },
    Bloom {
        #[serde(default = "default_bloom_threshold")]
        threshold: f64,
        #[serde(default = "default_bloom_intensity")]
        intensity: f64,
        #[serde(default = "default_bloom_radius")]
        radius: f64,
    },
    Vignette {
        #[serde(default = "default_vignette_inner")]
        inner: String,
        #[serde(default = "default_vignette_outer")]
        outer: String,
    },
    Aberration {
        amount: Anim<f64>,
    },
    Glow {
        #[serde(default = "default_glow_intensity")]
        intensity: f64,
        #[serde(default = "default_glow_radius")]
        radius: f64,
    },
    FilmLook {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        halation: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grain: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grit: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aberration: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lift: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saturation: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        softness: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vignette: Option<String>,
    },
    Adjust {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exposure: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contrast: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saturation: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hue: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brightness: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gamma: Option<Anim<f64>>,
    },
    Lut {
        src: String,
        #[serde(default = "default_one")]
        amount: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        space: Option<String>,
    },
    Halftone {
        #[serde(default = "default_halftone_cell")]
        cell: f64,
        #[serde(default = "default_halftone_angle")]
        angle: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default)]
        tone: f64,
    },
    Engrave {
        #[serde(default = "default_engrave_spacing")]
        spacing: f64,
        #[serde(default = "default_engrave_backdrop")]
        backdrop: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ink: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paper: Option<String>,
    },
    Crt {
        #[serde(default = "default_crt_phosphor")]
        phosphor: f64,
    },
    Glitch {
        amount: Anim<f64>,
        #[serde(default = "default_glitch_roll")]
        roll: f64,
        #[serde(default = "default_glitch_tracking")]
        tracking: f64,
    },
    StrokeOutline {
        #[serde(default = "default_text_color")]
        color: String,
        #[serde(default = "default_outline_width")]
        width: Anim<f64>,
    },
    Repeater {
        #[serde(default = "default_repeater_count")]
        count: u32,
        #[serde(default)]
        dx: Anim<f64>,
        #[serde(default)]
        dy: Anim<f64>,
        #[serde(default)]
        rotate: Anim<f64>,
        #[serde(default = "default_anim_one")]
        scale: Anim<f64>,
        #[serde(default)]
        cx: f64,
        #[serde(default)]
        cy: f64,
        #[serde(default = "default_one")]
        fade: f64,
    },
    Tint {
        #[serde(default = "default_shadow_color")]
        dark: String,
        #[serde(default = "default_text_color")]
        light: String,
    },
    Invert {
        #[serde(default = "default_anim_one")]
        amount: Anim<f64>,
    },
    Threshold {
        #[serde(default = "default_threshold_level")]
        level: Anim<f64>,
        #[serde(default = "default_threshold_softness")]
        softness: f64,
    },
    Levels {
        #[serde(default)]
        in_black: f64,
        #[serde(default = "default_one")]
        in_white: f64,
        #[serde(default = "default_one")]
        gamma: f64,
        #[serde(default)]
        out_black: f64,
        #[serde(default = "default_one")]
        out_white: f64,
    },
    Wave {
        #[serde(default = "default_wave_amp")]
        amplitude: Anim<f64>,
        #[serde(default = "default_wave_len")]
        wavelength: Anim<f64>,
        #[serde(default)]
        phase: Anim<f64>,
        #[serde(default)]
        direction: f64,
    },
    Twirl {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        center: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
        #[serde(default = "default_twirl_angle")]
        angle: Anim<f64>,
    },
    ChromaKey {
        #[serde(default = "default_chroma_color")]
        color: String,
        #[serde(default = "default_chroma_tolerance")]
        tolerance: f64,
        #[serde(default = "default_chroma_softness")]
        softness: f64,
        #[serde(default = "default_chroma_spill")]
        spill: f64,
    },
    DotMatrix {
        #[serde(default = "default_dot_cell")]
        cell: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    LightLeak {
        #[serde(default = "default_leak_intensity")]
        intensity: f64,
        #[serde(default = "default_one")]
        speed: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    LensFlare {
        #[serde(default = "default_flare_x")]
        x: Anim<f64>,
        #[serde(default = "default_flare_y")]
        y: Anim<f64>,
        #[serde(default = "default_one")]
        intensity: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Grade {
        #[serde(default)]
        look: u32,
        #[serde(default = "default_one")]
        amount: f64,
    },
}

fn default_anim_one() -> Anim<f64> {
    Anim::Static(1.0)
}
fn default_outline_width() -> Anim<f64> {
    Anim::Static(4.0)
}
fn default_repeater_count() -> u32 {
    6
}
fn default_threshold_level() -> Anim<f64> {
    Anim::Static(0.5)
}
fn default_threshold_softness() -> f64 {
    0.01
}
fn default_wave_amp() -> Anim<f64> {
    Anim::Static(10.0)
}
fn default_wave_len() -> Anim<f64> {
    Anim::Static(100.0)
}
fn default_twirl_angle() -> Anim<f64> {
    Anim::Static(90.0)
}
fn default_chroma_color() -> String {
    "#00B040".to_string()
}
fn default_chroma_tolerance() -> f64 {
    0.12
}
fn default_chroma_softness() -> f64 {
    0.08
}
fn default_chroma_spill() -> f64 {
    0.8
}
fn default_dot_cell() -> f64 {
    11.0
}
fn default_leak_intensity() -> f64 {
    0.6
}
fn default_flare_x() -> Anim<f64> {
    Anim::Static(1400.0)
}
fn default_flare_y() -> Anim<f64> {
    Anim::Static(300.0)
}

fn default_one() -> f64 {
    1.0
}
fn default_halftone_cell() -> f64 {
    9.0
}
fn default_halftone_angle() -> f64 {
    15.0
}
fn default_engrave_spacing() -> f64 {
    6.0
}
fn default_engrave_backdrop() -> f64 {
    0.3
}
fn default_crt_phosphor() -> f64 {
    0.9
}
fn default_glitch_roll() -> f64 {
    0.35
}
fn default_glitch_tracking() -> f64 {
    0.3
}

fn default_shadow_color() -> String {
    "#000000".to_string()
}
fn default_shadow_offset() -> [f64; 2] {
    [0.0, 12.0]
}
fn default_shadow_opacity() -> f64 {
    0.45
}
fn default_shadow_radius() -> f64 {
    24.0
}
fn default_grain_amount() -> f64 {
    0.05
}
fn default_bloom_threshold() -> f64 {
    0.72
}
fn default_bloom_intensity() -> f64 {
    0.55
}
fn default_bloom_radius() -> f64 {
    32.0
}
fn default_vignette_inner() -> String {
    "#00000000".to_string()
}
fn default_vignette_outer() -> String {
    "#000000b0".to_string()
}
fn default_glow_intensity() -> f64 {
    1.0
}
fn default_glow_radius() -> f64 {
    18.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
    Fill,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageFilter {
    #[default]
    Linear,
    Nearest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GlyphAnimSpec {
    pub stagger: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Anim<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Anim<ScaleValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Anim<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub time_in: Option<TimeSpec>,
    #[serde(rename = "out", default, skip_serializing_if = "Option::is_none")]
    pub time_out: Option<TimeSpec>,
    #[serde(rename = "box", default, skip_serializing_if = "Option::is_none")]
    pub box_spec: Option<BoxSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<Anim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<TransformSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<BlendMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Box<MaskSpec>>,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "parallax")]
    pub depth: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<EffectSpec>,
    #[serde(flatten)]
    pub content: NodeContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeContent {
    Group {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layout: Option<LayoutSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<FillSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        glass: Option<GlassSpec>,
        #[serde(default)]
        clip: bool,
        #[serde(default)]
        children: Vec<Node>,
    },
    Rect {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<FillSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
    },
    Ellipse {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<FillSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
    },
    Path {
        #[serde(default)]
        d: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        morph: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sides: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inner_radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        points: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<FillSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_rule: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash_offset: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trim_start: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trim_end: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cap: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        join: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rough: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        boil: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feather: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_amount: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_scale: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_angle: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_color: Option<String>,
    },
    Text {
        #[serde(default)]
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font: Option<String>,
        #[serde(default = "default_font_size")]
        size: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weight: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<String>,
        #[serde(default = "default_text_color")]
        color: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash_offset: Option<Anim<f64>>,
        #[serde(default)]
        align: TextAlign,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_height: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tracking: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        features: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variations: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        axes: BTreeMap<String, Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        markup: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_weight: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_style: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_size: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_highlight: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_underline: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_underline_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_rise: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_draw: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        glyphs: Option<GlyphAnimSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reveal: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reveal_softness: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reveal_offset: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path_offset: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decimals: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thousands: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prefix: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suffix: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scramble: Option<Anim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scramble_chars: Option<String>,
        #[serde(default)]
        skim: bool,
    },
    Image {
        src: String,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<ImageFilter>,
    },
    Video {
        src: String,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<ImageFilter>,
        #[serde(default)]
        trim_in: f64,
        #[serde(default = "default_rate")]
        speed: f64,
        #[serde(rename = "loop", default)]
        loop_video: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time: Option<Anim<f64>>,
    },
    Pointer {
        #[serde(default = "default_pointer_style")]
        style: String,
        #[serde(default = "default_pointer_size")]
        size: f64,
        #[serde(default = "default_pointer_fill")]
        fill: String,
        #[serde(default = "default_pointer_stroke")]
        stroke: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<Anim<[f64; 2]>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        waypoints: Vec<PointerWaypoint>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        clicks: Vec<PointerClick>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        drags: Vec<PointerDrag>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        events: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        click_sfx: Option<SfxSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key_sfx: Option<SfxSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        click_ring_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        click_ring_radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        click_ring_duration: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<bool>,
        #[serde(default = "default_true")]
        constant_screen_size: bool,
    },
    Spotlight {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<TargetRect>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        frames: Vec<SpotlightKey>,
        #[serde(default = "default_spotlight_dim")]
        dim: String,
        #[serde(default = "default_spotlight_radius")]
        radius: f64,
        #[serde(default = "default_spotlight_feather")]
        feather: f64,
        #[serde(default = "default_spotlight_padding")]
        padding: f64,
    },
    UiStates {
        states: Vec<UiStateEntry>,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
    },
    Use {
        def: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        vars: BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time_offset: Option<f64>,
    },
    Repeat {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        def: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        template: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<usize>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<Value>,
        #[serde(default)]
        stagger: f64,
    },
    Svg {
        src: String,
        #[serde(default)]
        fit: ImageFit,
    },
    Lottie {
        src: String,
        #[serde(rename = "loop", default = "default_true")]
        loop_anim: bool,
    },
    Code {
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_numbers: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight_at: Option<TimeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        type_speed: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<TimeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caret: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_height: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        padding: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
    },
    Qr {
        value: String,
        #[serde(default = "default_qr_fg")]
        fg: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bg: Option<String>,
        #[serde(default = "default_qr_quiet_zone")]
        quiet_zone: u8,
        #[serde(default = "default_qr_ecc")]
        ecc: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
    },
    Captions {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        src: Option<String>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "caption_words"
        )]
        words: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weight: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spoken: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight_background: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uppercase: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tracking: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_lines: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_height: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<TextAlign>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        safe: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        linger: Option<f64>,
    },
    WindowFrame {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title_font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chrome: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bar_height: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bar_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        separator_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dot_colors: Option<[String; 3]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border_width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<bool>,
        #[serde(default)]
        children: Vec<Node>,
    },
    Gpu {
        op: String,
        #[serde(default)]
        params: BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        inputs: BTreeMap<String, String>,
    },
}

fn caption_words<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    Ok(match Option::<Value>::deserialize(de)? {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s),
        Some(other) => Some(other.to_string()),
    })
}

fn default_qr_fg() -> String {
    "#000000".to_string()
}

fn default_qr_quiet_zone() -> u8 {
    2
}

fn default_qr_ecc() -> String {
    "M".to_string()
}

fn default_pointer_style() -> String {
    "arrow".to_string()
}

fn default_pointer_size() -> f64 {
    34.0
}

fn default_pointer_fill() -> String {
    "#111827".to_string()
}

fn default_pointer_stroke() -> String {
    "#FFFFFF".to_string()
}

fn default_true() -> bool {
    true
}

fn default_spotlight_dim() -> String {
    "#0B1219B8".to_string()
}

fn default_spotlight_radius() -> f64 {
    12.0
}

fn default_spotlight_feather() -> f64 {
    16.0
}

fn default_spotlight_padding() -> f64 {
    12.0
}

fn default_font_size() -> f64 {
    48.0
}

fn default_text_color() -> String {
    "#ffffff".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedCamera {
    pub pan: Option<ResolvedAnim<[f64; 2]>>,
    pub zoom: Option<ResolvedAnim<f64>>,
    pub rotation: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shake: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haze: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haze_amount: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aperture: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synthetic_motion: bool,
    pub effects: Vec<ResolvedEffect>,
}

impl ResolvedCamera {
    pub fn uses_camera2d(&self) -> bool {
        self.drift.is_some()
            || self.shake.is_some()
            || self.haze.is_some()
            || self.focus.is_some()
            || self.aperture.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedAudioTrack {
    pub id: String,
    pub src: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx_params: Option<SfxParams>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<String>,
    pub time_in: f64,
    pub duration: Option<f64>,
    pub trim_in: f64,
    pub volume: ResolvedAnim<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_db: Option<ResolvedAnim<f64>>,
    pub fade_in: f64,
    pub fade_out: f64,
    pub rate: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pointer_event: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedTransform {
    pub translate: Option<ResolvedAnim<[f64; 2]>>,
    pub scale: Option<ResolvedAnim<[f64; 2]>>,
    pub rotation: Option<ResolvedAnim<f64>>,
    pub skew: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_x: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_y: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<ResolvedAnim<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective: Option<f64>,
    pub anchor: [f64; 2],
}

impl ResolvedTransform {
    pub fn has_perspective_3d(&self) -> bool {
        self.rotate_x.is_some() || self.rotate_y.is_some() || self.z.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ResolvedEffect {
    Blur {
        radius: ResolvedAnim<f64>,
    },
    DropShadow {
        color: String,
        offset: [f64; 2],
        opacity: f64,
        radius: f64,
    },
    Grain {
        amount: f64,
    },
    Bloom {
        threshold: f64,
        intensity: f64,
        radius: f64,
    },
    Vignette {
        inner: String,
        outer: String,
    },
    Aberration {
        amount: ResolvedAnim<f64>,
    },
    Glow {
        intensity: f64,
        radius: f64,
    },
    FilmLook {
        halation: Option<f64>,
        grain: Option<f64>,
        grit: Option<f64>,
        aberration: Option<f64>,
        lift: Option<f64>,
        saturation: Option<f64>,
        softness: Option<f64>,
        vignette: Option<String>,
    },
    Adjust {
        exposure: Option<ResolvedAnim<f64>>,
        contrast: Option<ResolvedAnim<f64>>,
        saturation: Option<ResolvedAnim<f64>>,
        hue: Option<ResolvedAnim<f64>>,
        brightness: Option<ResolvedAnim<f64>>,
        gamma: Option<ResolvedAnim<f64>>,
    },
    Lut {
        src: String,
        amount: f64,
        space: Option<String>,
    },
    Halftone {
        cell: f64,
        angle: f64,
        color: Option<String>,
        tone: f64,
    },
    Engrave {
        spacing: f64,
        backdrop: f64,
        ink: Option<String>,
        paper: Option<String>,
    },
    Crt {
        phosphor: f64,
    },
    Glitch {
        amount: ResolvedAnim<f64>,
        roll: f64,
        tracking: f64,
    },
    StrokeOutline {
        color: String,
        width: ResolvedAnim<f64>,
    },
    Repeater {
        count: u32,
        dx: ResolvedAnim<f64>,
        dy: ResolvedAnim<f64>,
        rotate: ResolvedAnim<f64>,
        scale: ResolvedAnim<f64>,
        cx: f64,
        cy: f64,
        fade: f64,
    },
    Tint {
        dark: String,
        light: String,
    },
    Invert {
        amount: ResolvedAnim<f64>,
    },
    Threshold {
        level: ResolvedAnim<f64>,
        softness: f64,
    },
    Levels {
        in_black: f64,
        in_white: f64,
        gamma: f64,
        out_black: f64,
        out_white: f64,
    },
    Wave {
        amplitude: ResolvedAnim<f64>,
        wavelength: ResolvedAnim<f64>,
        phase: ResolvedAnim<f64>,
        direction: f64,
    },
    Twirl {
        center: Option<[f64; 2]>,
        radius: Option<f64>,
        angle: ResolvedAnim<f64>,
    },
    ChromaKey {
        color: String,
        tolerance: f64,
        softness: f64,
        spill: f64,
    },
    DotMatrix {
        cell: f64,
        color: Option<String>,
    },
    LightLeak {
        intensity: f64,
        speed: f64,
        color: Option<String>,
    },
    LensFlare {
        x: ResolvedAnim<f64>,
        y: ResolvedAnim<f64>,
        intensity: f64,
        color: Option<String>,
    },
    Grade {
        look: u32,
        amount: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedGlyphAnim {
    pub stagger: f64,
    pub order: String,
    pub offset: Option<ResolvedAnim<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<ResolvedAnim<[f64; 2]>>,
    pub opacity: Option<ResolvedAnim<f64>>,
    pub rotation: Option<ResolvedAnim<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedMask {
    pub mode: MaskMode,
    pub node: Box<ResolvedNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedNode {
    pub id: String,
    pub pointer: String,
    pub time_in: f64,
    pub time_out: f64,
    pub box_spec: BoxSpec,
    pub opacity: ResolvedAnim<f64>,
    pub transform: Option<ResolvedTransform>,
    pub blend: BlendMode,
    pub mask: Option<ResolvedMask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synthetic_scale: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fill_parent: bool,
    pub effects: Vec<ResolvedEffect>,
    pub content: ResolvedContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ResolvedContent {
    Group {
        layout: Option<LayoutSpec>,
        fill: Option<FillSpec>,
        stroke: Option<StrokeSpec>,
        radius: Option<f64>,
        glass: Option<GlassSpec>,
        clip: bool,
        children: Vec<ResolvedNode>,
    },
    Rect {
        fill: Option<FillSpec>,
        stroke: Option<StrokeSpec>,
        radius: Option<f64>,
    },
    Ellipse {
        fill: Option<FillSpec>,
        stroke: Option<StrokeSpec>,
    },
    Path {
        d: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        morph: Option<ResolvedAnim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sides: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inner_radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        points: Option<Vec<f64>>,
        fill: Option<FillSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_rule: Option<String>,
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash_offset: Option<ResolvedAnim<f64>>,
        trim_start: Option<ResolvedAnim<f64>>,
        trim_end: Option<ResolvedAnim<f64>>,
        cap: Option<String>,
        join: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rough: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        boil: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feather: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_amount: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_scale: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_angle: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture_color: Option<String>,
    },
    Text {
        text: String,
        font: Option<String>,
        size: f64,
        weight: Option<ResolvedAnim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<String>,
        color: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash_offset: Option<ResolvedAnim<f64>>,
        align: TextAlign,
        line_height: f64,
        tracking: Option<ResolvedAnim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        features: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variations: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        axes: BTreeMap<String, ResolvedAnim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        markup: Option<bool>,
        em_color: Option<String>,
        em_font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_weight: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_style: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_size: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_highlight: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_underline: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_underline_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_rise: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        em_draw: Option<ResolvedAnim<f64>>,
        glyphs: Option<ResolvedGlyphAnim>,
        reveal: Option<ResolvedAnim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reveal_softness: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reveal_offset: Option<[f64; 2]>,
        on_path: Option<String>,
        path_offset: Option<ResolvedAnim<f64>>,
        number: Option<ResolvedAnim<f64>>,
        decimals: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thousands: Option<String>,
        prefix: Option<String>,
        suffix: Option<String>,
        scramble: Option<ResolvedAnim<f64>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scramble_chars: Option<String>,
        skim: bool,
    },
    Image {
        src: String,
        fit: ImageFit,
        #[serde(default)]
        filter: ImageFilter,
    },
    Video {
        src: String,
        fit: ImageFit,
        #[serde(default)]
        filter: ImageFilter,
        trim_in: f64,
        speed: f64,
        loop_video: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time: Option<ResolvedAnim<f64>>,
    },
    Svg {
        src: String,
        fit: ImageFit,
    },
    Lottie {
        src: String,
        loop_anim: bool,
    },
    Code {
        code: String,
        language: Option<String>,
        theme: Option<String>,
        title: Option<String>,
        window: Option<bool>,
        background: Option<bool>,
        line_numbers: Option<bool>,
        highlight: Option<String>,
        highlight_at: Option<f64>,
        type_speed: Option<f64>,
        at: Option<f64>,
        caret: Option<bool>,
        font: Option<String>,
        size: Option<f64>,
        line_height: Option<f64>,
        padding: Option<f64>,
        radius: Option<f64>,
    },
    Captions {
        src: Option<String>,
        words: Option<String>,
        style: Option<String>,
        font: Option<String>,
        size: Option<f64>,
        weight: Option<f64>,
        color: Option<String>,
        highlight: Option<String>,
        spoken: Option<String>,
        highlight_background: Option<String>,
        background: Option<String>,
        uppercase: Option<bool>,
        tracking: Option<f64>,
        max_lines: Option<u32>,
        line_height: Option<f64>,
        align: Option<TextAlign>,
        safe: Option<String>,
        linger: Option<f64>,
    },
    Gpu {
        op: String,
        params: BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        inputs: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedScene {
    pub version: String,
    pub meta: Option<SceneMeta>,
    pub canvas: Canvas,
    pub markers: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cues: Option<ResolvedCues>,
    pub camera: Option<ResolvedCamera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<AudioMixSpec>,
    pub audio: Vec<ResolvedAudioTrack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<ResolvedShot>,
    pub nodes: Vec<ResolvedNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hud: Vec<ResolvedNode>,
    pub requires_gpu: bool,
    /// Visible pointer clicks in seconds on the composition timeline.
    #[serde(skip)]
    pub click_times: Vec<f64>,
    #[serde(skip)]
    pub caption_sources: BTreeMap<String, String>,
    #[serde(skip)]
    pub media_dimensions: BTreeMap<String, [u32; 2]>,
}
