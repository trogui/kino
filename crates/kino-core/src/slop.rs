use crate::check::{Diagnostic, Severity};
use crate::fingerprint::{fingerprint_scene_with, hex_to_oklab, OklabColor, SceneFingerprint};
use crate::layout::{compute_layout, LayoutMap};
use crate::rhythm::{analyze_rhythm_with_layout, RhythmReport};
use crate::scene::{
    FillSpec, ResolvedContent, ResolvedEffect, ResolvedNode, ResolvedScene, TextAlign,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlopReport {
    pub count: usize,
    pub findings: Vec<Diagnostic>,
}

pub fn analyze_slop(scene: &ResolvedScene) -> SlopReport {
    let layout = compute_layout(scene);
    let rhythm = analyze_rhythm_with_layout(scene, &layout);
    let fp = fingerprint_scene_with(scene, &layout, &rhythm);
    analyze_slop_with(scene, &layout, &rhythm, &fp)
}

pub fn analyze_slop_with(
    scene: &ResolvedScene,
    layout: &LayoutMap,
    rhythm: &RhythmReport,
    fp: &SceneFingerprint,
) -> SlopReport {
    let mut findings = Vec::new();

    let canvas_area = (scene.canvas.width as f64 * scene.canvas.height as f64).max(1.0);
    let mut stats = SceneScan::default();
    for n in &scene.nodes {
        scan_node(n, &layout.boxes, canvas_area, 0.0, &mut stats);
    }
    for shot in &scene.shots {
        for n in &shot.nodes {
            scan_node(n, &layout.boxes, canvas_area, shot.start, &mut stats);
        }
    }
    for n in &scene.hud {
        scan_node(n, &layout.boxes, canvas_area, 0.0, &mut stats);
    }

    let bg = fp.background_oklab;
    let has_purple_or_cyan = fp.palette_oklab.iter().any(|&c| is_purple_or_cyan(c));
    if bg.l < 0.22 && has_purple_or_cyan && !stats.has_light_surface {
        push_info(
            &mut findings,
            "V1",
            "Dark slate ground paired with purple/cyan accent matches the generic AI-slop palette.",
            "/canvas/background",
            "Shift polarity or pick a grounded non-neon palette via `kino spark`.",
        );
    }

    let root_ptr = if scene.nodes.is_empty() && !scene.shots.is_empty() {
        "/shots"
    } else {
        "/nodes"
    };

    if stats.translucent_dark_cards >= 2 {
        push_info(
            &mut findings,
            "V2",
            format!(
                "Found {} translucent dark rounded cards; consider borderless typography or crisp structural rules.",
                stats.translucent_dark_cards
            ),
            root_ptr,
            "Remove card chrome or replace with hairline dividers and asymmetric staging.",
        );
    }

    if stats.rounded_rects >= 4 && stats.sharp_rects == 0 {
        push_info(
            &mut findings,
            "V4",
            "Every rectangle uses uniform rounded corners; mixing sharp and soft geometry sharpens visual identity.",
            "/nodes",
            "Use sharp corners or edge-bleeding bars to break pill-card uniformity.",
        );
    }

    if stats.blur_or_bloom_count >= 3 {
        push_info(
            &mut findings,
            "V5",
            "Multiple stacked blur/bloom filters risk washing out crisp typography.",
            "/nodes",
            "Reserve blur/bloom for one focal plane and keep text razor sharp.",
        );
    }

    if stats.ambient_glow_ellipses >= 2 {
        push_info(
            &mut findings,
            "V8",
            format!(
                "Found {} decorative radial glow ellipses; overuse creates generic SaaS backdrop blur.",
                stats.ambient_glow_ellipses
            ),
            "/nodes",
            "Replace decorative glow blobs with deliberate lighting, texture, or clean negative space.",
        );
    }

    let has_vermilion_terracotta = fp.palette_oklab.iter().any(|&c| is_warm_vermilion(c));
    let uses_serif = fp
        .font_families
        .iter()
        .any(|f| f.contains("display") || f.contains("serif"));
    if is_warm_cream(bg) && uses_serif && has_vermilion_terracotta {
        push_info(
            &mut findings,
            "V10",
            "Warm cream paper + serif + vermilion/terracotta accent matches the Swiss-editorial second-wave cliché.",
            "/canvas/background",
            "Break the second mean: try a mid-tone colored ground, duotone cool inks, or a non-serif voice.",
        );
    }

    let has_acid_green = fp.palette_oklab.iter().any(|&c| is_acid_green(c));
    let mono_only = !fp.font_families.is_empty()
        && fp.font_families.iter().all(|f| f.contains("mono"));
    if bg.l < 0.16 && has_acid_green && mono_only {
        push_info(
            &mut findings,
            "V10",
            "Black ground + acid-green + monospace matches the brutalist-HUD second-wave cliché.",
            "/canvas/background",
            "Vary color polarity or typographic voice so HUD work does not collapse into one template.",
        );
    }

    let mut peak_cov = 0.0_f64;
    let samples = 16usize;
    let dur = scene.canvas.duration.max(0.1);
    let mut covs = Vec::with_capacity(samples);
    for i in 0..samples {
        let t = (i as f64 + 0.5) / samples as f64 * dur;
        let area: f64 = stats
            .fg_leaves
            .iter()
            .filter(|&&(t_in, t_out, _)| t >= t_in && t <= t_out)
            .map(|&(_, _, a)| a)
            .sum();
        let c = (area / canvas_area).min(2.0);
        peak_cov = peak_cov.max(c);
        covs.push(c);
    }
    covs.sort_by(|a, b| a.total_cmp(b));
    let p75_cov = covs.get((samples * 3) / 4).copied().unwrap_or(peak_cov);
    if p75_cov > 0.92 && stats.fg_leaves.len() >= 6 {
        push_info(
            &mut findings,
            "V11",
            "Very dense canvas coverage with minimal negative space.",
            "/nodes",
            "Trim secondary elements or open at least 30% clean breathing margin.",
        );
    }

    if fp.palette_oklab.len() <= 2 && stats.leaf_count >= 5 {
        push_info(
            &mut findings,
            "V12",
            "Very narrow 2-tone palette across many elements may flatten hierarchy.",
            "/nodes",
            "Introduce a clear tonal step or single narrow-hue focal accent.",
        );
    }

    let max_l_diff = fp
        .palette_oklab
        .iter()
        .map(|c| (c.l - bg.l).abs())
        .fold(0.0_f64, f64::max);
    if max_l_diff < 0.35 && !fp.palette_oklab.is_empty() {
        push_info(
            &mut findings,
            "V13",
            "Weak lightness separation between ground and foreground colors.",
            "/canvas/background",
            "Increase OKLab lightness contrast between primary ink and substrate.",
        );
    }

    if stats.text_count >= 2 && fp.type_scale_ratio < 1.8 {
        push_info(
            &mut findings,
            "T2",
            format!(
                "Weak typographic scale contrast ({:.2}:1); medium-on-medium sizing flattens hierarchy.",
                fp.type_scale_ratio
            ),
            "/nodes",
            "Push headline-to-label scale contrast to at least 2.5:1 or 4:1.",
        );
    }

    if fp.word_count > 45 && scene.canvas.duration <= 8.0 {
        push_info(
            &mut findings,
            "T6",
            format!(
                "Dense copy ({} words in {:.1}s) risks feeling like a slide deck.",
                fp.word_count, scene.canvas.duration
            ),
            "/nodes",
            "Cut copy to punchy phrases (<25 words for a 6-8s spot).",
        );
    }

    if stats.text_count >= 3 && stats.centered_text_count == stats.text_count {
        push_info(
            &mut findings,
            "T7",
            "Every text node is center-aligned.",
            "/nodes",
            "Anchor headlines or metadata left/right on a strong grid axis.",
        );
    }

    if fp.font_families.len() > 3 {
        push_info(
            &mut findings,
            "T8",
            format!("{} different font families dilute typographic coherence.", fp.font_families.len()),
            "/nodes",
            "Limit scenes to 1-2 complementary font families.",
        );
    }

    if !stats.tiny_text_ids.is_empty() {
        push_info(
            &mut findings,
            "T9",
            format!(
                "{} text node(s) sit below 19px ({}) and may blur on social compression.",
                stats.tiny_text_ids.len(),
                stats.tiny_text_ids.join(", ")
            ),
            root_ptr,
            "Keep secondary labels at 20px+ on 1080p canvases.",
        );
    }

    if stats.text_count >= 3 && stats.text_colors.len() == 1 && fp.type_scale_ratio < 2.2 {
        push_info(
            &mut findings,
            "T10",
            "All text shares one color and narrow scale range.",
            "/nodes",
            "Differentiate hierarchy with scale, weight, italic emphasis, or a tonal step.",
        );
    }

    if rhythm.animated_segments >= 4 && rhythm.dominant_duration_share > 0.75 {
        push_info(
            &mut findings,
            "R1",
            format!(
                "Uniform timing: {:.0}% of segments share ~{}ms duration.",
                rhythm.dominant_duration_share * 100.0,
                rhythm.dominant_duration_ms.unwrap_or(0)
            ),
            "/nodes",
            "Contrast fast hits (180-280ms) against slow settles (700-1200ms).",
        );
    }

    if rhythm.animated_segments >= 4 && rhythm.dominant_ease_share > 0.75 {
        push_info(
            &mut findings,
            "R2",
            format!(
                "Monotonous easing: {:.0}% of segments use `{}`.",
                rhythm.dominant_ease_share * 100.0,
                rhythm.dominant_ease.as_deref().unwrap_or("unknown")
            ),
            "/nodes",
            "Mix sharp arrivals (`whip`, `snappy`) with weighted settles (`heavy_settle`, `spring`).",
        );
    }

    if rhythm.animated_segments >= 2 && rhythm.rest_ratio < 0.15 {
        push_info(
            &mut findings,
            "R5",
            "Less than 15% of frames are at rest; motion never breathes.",
            "/nodes",
            "Insert deliberate still holds (0.8s+) around hero beats.",
        );
    }

    if rhythm.animated_segments >= 3 && rhythm.crest_factor > 0.0 && rhythm.crest_factor < 1.6 {
        push_info(
            &mut findings,
            "R6",
            format!("Flat energy envelope (crest_factor={:.2}).", rhythm.crest_factor),
            "/nodes",
            "Concentrate kinetic energy into crisp beats separated by calm holds.",
        );
    }

    if !rhythm.shader_driven && rhythm.longest_hold_s > scene.canvas.duration * 0.55 && scene.canvas.duration >= 4.0 {
        push_info(
            &mut findings,
            "R9",
            format!(
                "Single static stretch lasts {:.2}s (>{:.0}% of video).",
                rhythm.longest_hold_s,
                (rhythm.longest_hold_s / scene.canvas.duration) * 100.0
            ),
            "/nodes",
            "Add a secondary micro-beat, camera drift, or closing tag to keep the frame alive.",
        );
    }

    if rhythm.cut_count as f64 / scene.canvas.duration.max(1.0) > 6.0 {
        push_info(
            &mut findings,
            "R10",
            "Very high cut density (>6 hard entrances/exits per second).",
            "/nodes",
            "Consolidate simultaneous elements into groups or slow the cut cadence.",
        );
    }

    if rhythm.camera_mean_energy > 0.4 && rhythm.mean_energy > 0.4 {
        push_info(
            &mut findings,
            "R11",
            "Continuous camera motion competes with constant foreground animation.",
            "/camera",
            "Lock the camera during dense foreground choreography or reserve camera push for holds.",
        );
    }

    if rhythm.slide_syndrome_risk == "high" {
        push_info(
            &mut findings,
            "M0",
            "Slide-syndrome pattern: heavy center-axis weight combined with uniform cadence.",
            "/nodes",
            "Break symmetry with asymmetric staging, edge bleed, or contrasting curves.",
        );
    }

    if stats.entry_times.len() >= 4 {
        let min_t = stats.entry_times.iter().copied().fold(f64::INFINITY, f64::min);
        let max_t = stats.entry_times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if max_t - min_t <= 0.2 {
            push_info(
                &mut findings,
                "N4",
                "All elements enter within a 0.2s burst with no staging hierarchy.",
                "/nodes",
                "Stagger entrances across named `@markers` so the eye reads one beat at a time.",
            );
        }
    }

    if rhythm.animated_segments >= 3 && rhythm.energy_concentration_20pct < 0.28 {
        push_info(
            &mut findings,
            "N5",
            format!(
                "Weak focal peak (top 20% of frames carry only {:.0}% of energy).",
                rhythm.energy_concentration_20pct * 100.0
            ),
            "/nodes",
            "Create one unmistakable kinetic peak instead of spreading equal motion everywhere.",
        );
    }

    if !rhythm.shader_driven {
        if let (Some(arc), Some(score)) = (&rhythm.arc_declared, rhythm.arc_match) {
            if score < 0.45 {
                push_info(
                    &mut findings,
                    "N5",
                    format!("Declared narrative arc `{arc}` mismatches measured energy curve (score {:.2}).", score),
                    "/meta/treatment/arc",
                    "Reshape keyframe timing to match the declared arc or update `meta.treatment.arc`.",
                );
            }
        }
    }

    let sfx_tracks: Vec<&crate::scene::ResolvedAudioTrack> = scene
        .audio
        .iter()
        .filter(|a| a.sfx_params.is_some() || a.src.starts_with("sfx:"))
        .collect();
    if sfx_tracks.len() >= 3 {
        let mut presets: HashSet<&str> = HashSet::new();
        let mut sculpted = false;
        for tr in &sfx_tracks {
            if let Some(p) = &tr.sfx_params {
                if let Some(name) = p.preset.as_deref() {
                    presets.insert(name);
                }
                if p.pitch.is_some()
                    || p.note.is_some()
                    || !p.chord.is_empty()
                    || p.freq.is_some()
                    || p.material.is_some()
                    || p.space.is_some()
                    || p.pan.is_some()
                    || p.pan_to.is_some()
                    || p.synth.is_some()
                    || !p.layers.is_empty()
                {
                    sculpted = true;
                }
            } else if let Some(name) = tr.src.strip_prefix("sfx:") {
                presets.insert(name);
            }
        }
        let has_riser = presets.contains("riser");
        let has_boom = presets.contains("sub_hit") || presets.contains("boom");
        let has_chime = presets.contains("chime");
        if has_riser && has_boom && has_chime && !sculpted {
            push_info(
                &mut findings,
                "S3",
                "Default sound-kit cliché: unvaried `riser` + `sub_hit`/`boom` + `chime` with zero material, pitch, or synth sculpting.",
                "/audio",
                "Match the subject's physical material world (wood, glass, paper, metal, water, stone), tune `note`/`chord`/`pitch`, or shape `brightness`/`space`/`pan`.",
            );
        }
    }

    let count = findings.len();
    SlopReport { count, findings }
}

#[derive(Default)]
struct SceneScan {
    translucent_dark_cards: usize,
    ambient_glow_ellipses: usize,
    has_light_surface: bool,
    fg_leaves: Vec<(f64, f64, f64)>,
    leaf_count: usize,
    blur_or_bloom_count: usize,
    rounded_rects: usize,
    sharp_rects: usize,
    text_count: usize,
    centered_text_count: usize,
    tiny_text_ids: Vec<String>,
    text_colors: HashSet<String>,
    entry_times: Vec<f64>,
}

fn scan_node(
    node: &ResolvedNode,
    boxes: &std::collections::BTreeMap<String, crate::layout::RectBox>,
    canvas_area: f64,
    time_offset: f64,
    stats: &mut SceneScan,
) {
    if node.hidden {
        return;
    }
    for eff in &node.effects {
        if matches!(eff, ResolvedEffect::Blur { .. } | ResolvedEffect::Bloom { .. }) {
            stats.blur_or_bloom_count += 1;
        }
    }

    let node_area = boxes
        .get(&node.id)
        .map(|b| (b.width * b.height).max(0.0))
        .unwrap_or(0.0);

    if !matches!(node.content, ResolvedContent::Group { .. }) {
        stats.leaf_count += 1;
        stats.entry_times.push(time_offset + node.time_in);
        let is_backdrop = matches!(node.content, ResolvedContent::Gpu { .. })
            || node_area >= canvas_area * 0.85;
        if !is_backdrop && node_area > 0.0 {
            stats
                .fg_leaves
                .push((time_offset + node.time_in, time_offset + node.time_out, node_area));
        }
    }

    match &node.content {
        ResolvedContent::Group {
            fill,
            radius,
            children,
            ..
        } => {
            if let Some(FillSpec::Color(c)) = fill {
                if node_area >= canvas_area * 0.25 && hex_to_oklab(c).map(|o| o.l > 0.78).unwrap_or(false) {
                    stats.has_light_surface = true;
                }
            }
            if let (Some(FillSpec::Color(c)), Some(r)) = (fill, radius) {
                if *r >= 12.0 && is_translucent_dark(c) {
                    stats.translucent_dark_cards += 1;
                }
            }
            for c in children {
                scan_node(c, boxes, canvas_area, time_offset, stats);
            }
        }
        ResolvedContent::Rect { fill, radius, .. } => {
            if let Some(FillSpec::Color(c)) = fill {
                if node_area >= canvas_area * 0.25 && hex_to_oklab(c).map(|o| o.l > 0.78).unwrap_or(false) {
                    stats.has_light_surface = true;
                }
            }
            let r = radius.unwrap_or(0.0);
            if r >= 10.0 {
                stats.rounded_rects += 1;
                if let Some(FillSpec::Color(c)) = fill {
                    if is_translucent_dark(c) {
                        stats.translucent_dark_cards += 1;
                    }
                }
            } else {
                stats.sharp_rects += 1;
            }
        }
        ResolvedContent::Ellipse { fill, .. } => {
            if matches!(fill, Some(FillSpec::Gradient(_))) {
                stats.ambient_glow_ellipses += 1;
            }
        }
        ResolvedContent::Text {
            size,
            color,
            align,
            ..
        } => {
            stats.text_count += 1;
            if matches!(align, TextAlign::Center) {
                stats.centered_text_count += 1;
            }
            if *size < 19.0 {
                stats.tiny_text_ids.push(node.id.clone());
            }
            stats.text_colors.insert(color.to_ascii_lowercase());
        }
        _ => {}
    }
}

fn push_info(
    out: &mut Vec<Diagnostic>,
    code: &str,
    message: impl Into<String>,
    pointer: &str,
    hint: &str,
) {
    out.push(Diagnostic {
        severity: Severity::Info,
        code: code.to_string(),
        message: message.into(),
        json_pointer: pointer.to_string(),
        node_id: None,
        time: None,
        fix_hint: Some(hint.to_string()),
    });
}

fn is_translucent_dark(hex: &str) -> bool {
    let s = hex.trim().strip_prefix('#').unwrap_or("");
    if s.len() != 8 {
        return false;
    }
    let alpha = u8::from_str_radix(&s[6..8], 16).unwrap_or(255);
    if alpha >= 245 {
        return false;
    }
    hex_to_oklab(hex).map(|c| c.l < 0.35).unwrap_or(false)
}

fn is_purple_or_cyan(c: OklabColor) -> bool {
    let chroma = c.a.hypot(c.b);
    if chroma < 0.08 {
        return false;
    }
    let is_purple = c.a > 0.04 && c.b < -0.06;
    let is_cyan = c.a < -0.04 && c.b < -0.04 && c.l > 0.5;
    is_purple || is_cyan
}

fn is_warm_cream(c: OklabColor) -> bool {
    c.l >= 0.84 && c.l <= 0.985 && c.a >= -0.02 && c.a <= 0.035 && c.b >= 0.004 && c.b <= 0.065
}

fn is_warm_vermilion(c: OklabColor) -> bool {
    c.l >= 0.42 && c.l <= 0.75 && c.a >= 0.10 && c.b >= 0.06
}

fn is_acid_green(c: OklabColor) -> bool {
    c.l >= 0.78 && c.a <= -0.08 && c.b >= 0.12
}
