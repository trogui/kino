use crate::check::parse_hex_rgb;
use crate::layout::{compute_layout, strip_text_markup, LayoutMap, RectBox};
use crate::rhythm::{analyze_rhythm_with_layout, sample_energy_bins_from_report, RhythmReport};
use crate::scene::{FillSpec, ResolvedContent, ResolvedNode, ResolvedScene};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OklabColor {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneFingerprint {
    pub canvas: [u32; 2],
    pub duration: f64,
    pub background_oklab: OklabColor,
    pub palette_oklab: Vec<OklabColor>,
    pub palette_hex: Vec<String>,
    pub mean_luminance: f64,
    pub polarity: String,
    pub centroid: [f64; 2],
    pub centered_share: f64,
    pub type_scale_ratio: f64,
    pub font_families: Vec<String>,
    pub word_count: usize,
    pub energy_32: Vec<f64>,
    pub ease_families: BTreeMap<String, usize>,
    pub dominant_duration_ms: Option<u64>,
    pub cut_count: usize,
    pub camera_motion: f64,
    pub spark_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sfx_kinds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: u64,
    pub scene_path: String,
    pub fingerprint: SceneFingerprint,
}

pub fn rgb_to_oklab([r, g, b]: [f64; 3]) -> OklabColor {
    let lin = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let rl = lin(r);
    let gl = lin(g);
    let bl = lin(b);

    let l = 0.4122214708 * rl + 0.5363325363 * gl + 0.0514459929 * bl;
    let m = 0.2119034982 * rl + 0.6806995451 * gl + 0.1073969566 * bl;
    let s = 0.0883024619 * rl + 0.2817188376 * gl + 0.6299787005 * bl;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    OklabColor {
        l: round4(0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_),
        a: round4(1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_),
        b: round4(0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_),
    }
}

pub fn hex_to_oklab(hex: &str) -> Option<OklabColor> {
    parse_hex_rgb(hex).map(rgb_to_oklab)
}

pub fn oklab_distance(x: OklabColor, y: OklabColor) -> f64 {
    ((x.l - y.l).powi(2) + (x.a - y.a).powi(2) + (x.b - y.b).powi(2)).sqrt()
}

pub fn fingerprint_scene(scene: &ResolvedScene) -> SceneFingerprint {
    let layout = compute_layout(scene);
    let rhythm = analyze_rhythm_with_layout(scene, &layout);
    fingerprint_scene_with(scene, &layout, &rhythm)
}

pub fn fingerprint_scene_with(
    scene: &ResolvedScene,
    layout: &LayoutMap,
    rhythm: &RhythmReport,
) -> SceneFingerprint {
    let energy_32 = sample_energy_bins_from_report(rhythm, 32);

    let bg_hex = scene
        .canvas
        .background
        .as_ref()
        .and_then(fill_first_hex)
        .unwrap_or_else(|| "#000000".to_string());
    let background_oklab = hex_to_oklab(&bg_hex).unwrap_or(OklabColor {
        l: 0.0,
        a: 0.0,
        b: 0.0,
    });

    let mut hex_counts: BTreeMap<String, usize> = BTreeMap::new();
    *hex_counts.entry(bg_hex.to_ascii_lowercase()).or_insert(0) += 3;

    let mut fonts: HashSet<String> = HashSet::new();
    let mut min_font = f64::INFINITY;
    let mut max_font = 0.0_f64;
    let mut word_count = 0usize;

    let canvas_w = scene.canvas.width.max(1) as f64;
    let canvas_h = scene.canvas.height.max(1) as f64;
    let canvas_area = canvas_w * canvas_h;
    let mut sum_wx = 0.0;
    let mut sum_wy = 0.0;
    let mut sum_w = 0.0;

    for n in &scene.nodes {
        collect_fp_data(
            n,
            &layout.boxes,
            canvas_w,
            canvas_h,
            canvas_area,
            &mut hex_counts,
            &mut fonts,
            &mut min_font,
            &mut max_font,
            &mut word_count,
            &mut sum_wx,
            &mut sum_wy,
            &mut sum_w,
        );
    }
    for shot in &scene.shots {
        record_fill(shot.background.as_ref(), &mut hex_counts);
        for n in &shot.nodes {
            collect_fp_data(
                n,
                &layout.boxes,
                canvas_w,
                canvas_h,
                canvas_area,
                &mut hex_counts,
                &mut fonts,
                &mut min_font,
                &mut max_font,
                &mut word_count,
                &mut sum_wx,
                &mut sum_wy,
                &mut sum_w,
            );
        }
    }
    for n in &scene.hud {
        collect_fp_data(
            n,
            &layout.boxes,
            canvas_w,
            canvas_h,
            canvas_area,
            &mut hex_counts,
            &mut fonts,
            &mut min_font,
            &mut max_font,
            &mut word_count,
            &mut sum_wx,
            &mut sum_wy,
            &mut sum_w,
        );
    }

    let mut sorted_hex: Vec<(String, usize)> = hex_counts.into_iter().collect();
    sorted_hex.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut palette_hex = Vec::new();
    let mut palette_oklab = Vec::new();
    for (hex, _) in sorted_hex {
        if let Some(lab) = hex_to_oklab(&hex) {
            if palette_oklab.iter().all(|&p| oklab_distance(p, lab) > 0.04) {
                palette_hex.push(hex);
                palette_oklab.push(lab);
                if palette_oklab.len() >= 5 {
                    break;
                }
            }
        }
    }

    let mean_luminance = if palette_oklab.is_empty() {
        background_oklab.l
    } else {
        palette_oklab.iter().map(|c| c.l).sum::<f64>() / palette_oklab.len() as f64
    };
    let polarity = if background_oklab.l >= 0.72 {
        "light"
    } else if background_oklab.l <= 0.28 {
        "dark"
    } else {
        "mid"
    };

    let centroid = if sum_w > 1e-6 {
        [round3(sum_wx / sum_w), round3(sum_wy / sum_w)]
    } else {
        [0.5, 0.5]
    };

    let type_scale_ratio = if min_font.is_finite() && min_font > 0.0 && max_font > 0.0 {
        round3(max_font / min_font)
    } else {
        1.0
    };

    let mut font_families: Vec<String> = fonts.into_iter().collect();
    font_families.sort();

    let spark_ids = scene
        .meta
        .as_ref()
        .and_then(|m| m.spark.as_ref())
        .map(|s| s.ids.clone())
        .unwrap_or_default();

    let mut sfx_set: HashSet<String> = HashSet::new();
    for tr in &scene.audio {
        if tr.src.starts_with("sfx:") {
            sfx_set.insert(tr.src.trim_start_matches("sfx:").to_string());
        } else if !tr.src.is_empty() {
            sfx_set.insert("file".to_string());
        }
    }
    let mut sfx_kinds: Vec<String> = sfx_set.into_iter().collect();
    sfx_kinds.sort();

    SceneFingerprint {
        canvas: [scene.canvas.width, scene.canvas.height],
        duration: scene.canvas.duration,
        background_oklab,
        palette_oklab,
        palette_hex,
        mean_luminance: round3(mean_luminance),
        polarity: polarity.to_string(),
        centroid,
        centered_share: rhythm.centered_share,
        type_scale_ratio,
        font_families,
        word_count,
        energy_32,
        ease_families: rhythm.ease_families.clone(),
        dominant_duration_ms: rhythm.dominant_duration_ms,
        cut_count: rhythm.cut_count,
        camera_motion: round3(rhythm.camera_mean_energy + rhythm.camera_peak_energy * 0.25),
        spark_ids,
        sfx_kinds,
    }
}

pub fn fingerprint_distance(a: &SceneFingerprint, b: &SceneFingerprint) -> f64 {
    let bg_d = (oklab_distance(a.background_oklab, b.background_oklab) / 1.0).clamp(0.0, 1.0);
    let pal_d = palette_distance(&a.palette_oklab, &b.palette_oklab);
    let color_d = 0.5 * bg_d + 0.5 * pal_d;

    let cent_d = ((a.centroid[0] - b.centroid[0]).hypot(a.centroid[1] - b.centroid[1]) * 2.0).clamp(0.0, 1.0);
    let centered_d = (a.centered_share - b.centered_share).abs().clamp(0.0, 1.0);
    let layout_d = 0.5 * cent_d + 0.5 * centered_d;

    let scale_d = ((a.type_scale_ratio.ln() - b.type_scale_ratio.ln()).abs() / 2.0).clamp(0.0, 1.0);
    let word_d = ((a.word_count as f64 - b.word_count as f64).abs() / 40.0).clamp(0.0, 1.0);
    let type_d = 0.6 * scale_d + 0.4 * word_d;

    let energy_d = if a.energy_32.len() == b.energy_32.len() && !a.energy_32.is_empty() {
        let l1: f64 = a
            .energy_32
            .iter()
            .zip(b.energy_32.iter())
            .map(|(x, y)| (x - y).abs())
            .sum();
        (l1 / a.energy_32.len() as f64).clamp(0.0, 1.0)
    } else {
        0.5
    };

    let ease_d = map_l1_distance(&a.ease_families, &b.ease_families);
    let motion_d = 0.55 * energy_d + 0.45 * ease_d;

    let combined = 0.30 * color_d + 0.25 * layout_d + 0.20 * type_d + 0.25 * motion_d;
    round3(combined.clamp(0.0, 1.0))
}

pub fn structural_distance(a: &SceneFingerprint, b: &SceneFingerprint) -> f64 {
    let cent_d = ((a.centroid[0] - b.centroid[0]).hypot(a.centroid[1] - b.centroid[1]) * 2.0).clamp(0.0, 1.0);
    let centered_d = (a.centered_share - b.centered_share).abs().clamp(0.0, 1.0);
    let scale_d = ((a.type_scale_ratio.ln() - b.type_scale_ratio.ln()).abs() / 2.0).clamp(0.0, 1.0);
    let energy_d = if a.energy_32.len() == b.energy_32.len() && !a.energy_32.is_empty() {
        let l1: f64 = a
            .energy_32
            .iter()
            .zip(b.energy_32.iter())
            .map(|(x, y)| (x - y).abs())
            .sum();
        (l1 / a.energy_32.len() as f64).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let ease_d = map_l1_distance(&a.ease_families, &b.ease_families);
    round3((0.25 * cent_d + 0.20 * centered_d + 0.20 * scale_d + 0.20 * energy_d + 0.15 * ease_d).clamp(0.0, 1.0))
}

pub fn append_history(path: &Path, scene_path: &str, fp: &SceneFingerprint) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let entry = HistoryEntry {
        timestamp,
        scene_path: fs::canonicalize(scene_path)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| scene_path.to_string()),
        fingerprint: fp.clone(),
    };
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{}", serde_json::to_string(&entry)?)?;
    Ok(())
}

pub fn load_history(path: &Path) -> Vec<HistoryEntry> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<HistoryEntry>(line).ok())
        .collect()
}

pub fn history_spark_stats(entries: &[HistoryEntry]) -> (HashSet<String>, HashMap<String, usize>) {
    let recent_ids: HashSet<String> = entries
        .last()
        .map(|e| e.fingerprint.spark_ids.iter().cloned().collect())
        .unwrap_or_default();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for entry in entries {
        for id in &entry.fingerprint.spark_ids {
            *counts.entry(id.clone()).or_insert(0) += 1;
        }
    }
    (recent_ids, counts)
}

#[allow(clippy::too_many_arguments)]
fn collect_fp_data(
    node: &ResolvedNode,
    boxes: &BTreeMap<String, RectBox>,
    canvas_w: f64,
    canvas_h: f64,
    canvas_area: f64,
    hex_counts: &mut BTreeMap<String, usize>,
    fonts: &mut HashSet<String>,
    min_font: &mut f64,
    max_font: &mut f64,
    word_count: &mut usize,
    sum_wx: &mut f64,
    sum_wy: &mut f64,
    sum_w: &mut f64,
) {
    if node.hidden {
        return;
    }
    if let Some(b) = boxes.get(&node.id) {
        if !matches!(node.content, ResolvedContent::Group { .. }) && b.width > 1.0 && b.height > 1.0
        {
            let w = ((b.width * b.height) / canvas_area).clamp(0.0, 1.0).sqrt();
            let c = b.center();
            *sum_wx += (c[0] / canvas_w) * w;
            *sum_wy += (c[1] / canvas_h) * w;
            *sum_w += w;
        }
    }

    match &node.content {
        ResolvedContent::Group {
            fill,
            stroke,
            children,
            ..
        } => {
            record_fill(fill.as_ref(), hex_counts);
            if let Some(s) = stroke {
                *hex_counts.entry(s.color.to_ascii_lowercase()).or_insert(0) += 1;
            }
            for c in children {
                collect_fp_data(
                    c,
                    boxes,
                    canvas_w,
                    canvas_h,
                    canvas_area,
                    hex_counts,
                    fonts,
                    min_font,
                    max_font,
                    word_count,
                    sum_wx,
                    sum_wy,
                    sum_w,
                );
            }
        }
        ResolvedContent::Rect { fill, stroke, .. } | ResolvedContent::Ellipse { fill, stroke } => {
            record_fill(fill.as_ref(), hex_counts);
            if let Some(s) = stroke {
                *hex_counts.entry(s.color.to_ascii_lowercase()).or_insert(0) += 1;
            }
        }
        ResolvedContent::Path { fill, stroke, .. } => {
            record_fill(fill.as_ref(), hex_counts);
            if let Some(s) = stroke {
                *hex_counts.entry(s.color.to_ascii_lowercase()).or_insert(0) += 1;
            }
        }
        ResolvedContent::Text {
            text,
            font,
            size,
            color,
            em_color,
            ..
        } => {
            *hex_counts.entry(color.to_ascii_lowercase()).or_insert(0) += 2;
            if let Some(ec) = em_color {
                *hex_counts.entry(ec.to_ascii_lowercase()).or_insert(0) += 1;
            }
            fonts.insert(font.clone().unwrap_or_else(|| "ultrafast:sans".to_string()));
            *min_font = min_font.min(*size);
            *max_font = max_font.max(*size);
            *word_count += strip_text_markup(text).split_whitespace().count();
        }
        ResolvedContent::Captions {
            font,
            color,
            highlight,
            ..
        } => {
            if let Some(c) = color {
                *hex_counts.entry(c.to_ascii_lowercase()).or_insert(0) += 1;
            }
            if let Some(h) = highlight {
                *hex_counts.entry(h.to_ascii_lowercase()).or_insert(0) += 1;
            }
            if let Some(f) = font {
                fonts.insert(f.clone());
            }
        }
        _ => {}
    }
}

fn record_fill(fill: Option<&FillSpec>, hex_counts: &mut BTreeMap<String, usize>) {
    match fill {
        Some(FillSpec::Color(c)) => {
            *hex_counts.entry(c.to_ascii_lowercase()).or_insert(0) += 2;
        }
        Some(FillSpec::Gradient(g)) => {
            for s in &g.stops {
                *hex_counts.entry(s.color.to_ascii_lowercase()).or_insert(0) += 1;
            }
        }
        None => {}
    }
}

fn fill_first_hex(fill: &FillSpec) -> Option<String> {
    match fill {
        FillSpec::Color(c) => Some(c.clone()),
        FillSpec::Gradient(g) => g.stops.first().map(|s| s.color.clone()),
    }
}

fn palette_distance(a: &[OklabColor], b: &[OklabColor]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.5;
    }
    let dir = |src: &[OklabColor], dst: &[OklabColor]| -> f64 {
        let sum: f64 = src
            .iter()
            .map(|c| {
                dst.iter()
                    .map(|o| oklab_distance(*c, *o))
                    .fold(f64::INFINITY, f64::min)
            })
            .sum();
        sum / src.len() as f64
    };
    (0.5 * (dir(a, b) + dir(b, a))).clamp(0.0, 1.0)
}

fn map_l1_distance(a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>) -> f64 {
    let sa: f64 = a.values().sum::<usize>() as f64;
    let sb: f64 = b.values().sum::<usize>() as f64;
    if sa <= 0.0 && sb <= 0.0 {
        return 0.0;
    }
    let mut keys: HashSet<&String> = HashSet::new();
    keys.extend(a.keys());
    keys.extend(b.keys());
    let l1: f64 = keys
        .into_iter()
        .map(|k| {
            let pa = if sa > 0.0 { *a.get(k).unwrap_or(&0) as f64 / sa } else { 0.0 };
            let pb = if sb > 0.0 { *b.get(k).unwrap_or(&0) as f64 / sb } else { 0.0 };
            (pa - pb).abs()
        })
        .sum();
    (l1 * 0.5).clamp(0.0, 1.0)
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}
