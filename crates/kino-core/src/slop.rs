use crate::check::{Diagnostic, Severity};
use crate::fingerprint::{fingerprint_scene_with, hex_to_oklab, OklabColor, SceneFingerprint};
use crate::geometry_check::caption_span;
use crate::layout::{
    apply_ancestor_transforms, apply_transform_to_box, compute_layout, path_ink_box,
    text_measured_ink_box, LayoutMap, RectBox,
};
use crate::rhythm::{analyze_rhythm_with_layout, RhythmReport};
use crate::scene::{
    FillSpec, ResolvedContent, ResolvedEffect, ResolvedNode, ResolvedScene, ResolvedTransform,
    TextAlign,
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

    let cw = scene.canvas.width.max(1) as f64;
    let ch = scene.canvas.height.max(1) as f64;
    let canvas_area = (cw * ch).max(1.0);
    let mut stats = SceneScan::default();
    let empty_anc: Vec<(&ResolvedTransform, RectBox)> = Vec::new();
    for n in &scene.nodes {
        scan_node(n, &layout.boxes, cw, ch, canvas_area, 0.0, scene.canvas.duration, &empty_anc, &mut stats);
    }
    for shot in &scene.shots {
        for n in &shot.nodes {
            scan_node(n, &layout.boxes, cw, ch, canvas_area, shot.start, shot.duration, &empty_anc, &mut stats);
        }
    }
    for n in &scene.hud {
        scan_node(n, &layout.boxes, cw, ch, canvas_area, 0.0, scene.canvas.duration, &empty_anc, &mut stats);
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

    let samples = 16usize;
    let dur = scene.canvas.duration.max(0.1);
    let mut covs: Vec<(f64, usize)> = Vec::with_capacity(samples);
    const GRID: usize = 48;
    for i in 0..samples {
        let t = (i as f64 + 0.5) / samples as f64 * dur;
        let mut cells = [false; GRID * GRID];
        let mut active_count = 0usize;
        for item in &stats.fg_items {
            let lt = t - item.offset;
            if lt < 0.0 || lt > item.stage_dur || lt < item.node.time_in || lt > item.node.time_out {
                continue;
            }
            if item.node.opacity.eval(lt) <= 0.1 {
                continue;
            }
            if let ResolvedContent::Captions {
                src,
                words,
                linger,
                ..
            } = &item.node.content
            {
                let raw = words
                    .as_deref()
                    .or_else(|| src.as_deref().and_then(|s| scene.caption_sources.get(s).map(String::as_str)));
                if let Some((first, last)) = raw.and_then(caption_span) {
                    let until = last + linger.unwrap_or(0.6);
                    if lt < first || lt > until {
                        continue;
                    }
                }
            }
            let b = apply_ancestor_transforms(
                apply_transform_to_box(item.base_box, item.node.transform.as_ref(), lt),
                &item.ancestors,
                lt,
            );
            if b.width <= 0.5 || b.height <= 0.5 {
                continue;
            }
            let x0 = ((b.x / cw) * GRID as f64).floor().clamp(0.0, GRID as f64) as usize;
            let x1 = ((b.right() / cw) * GRID as f64).ceil().clamp(0.0, GRID as f64) as usize;
            let y0 = ((b.y / ch) * GRID as f64).floor().clamp(0.0, GRID as f64) as usize;
            let y1 = ((b.bottom() / ch) * GRID as f64).ceil().clamp(0.0, GRID as f64) as usize;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            active_count += 1;
            for gy in y0..y1 {
                for gx in x0..x1 {
                    cells[gy * GRID + gx] = true;
                }
            }
        }
        let filled = cells.iter().filter(|&&c| c).count();
        covs.push((filled as f64 / (GRID * GRID) as f64, active_count));
    }
    covs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (p75_cov, p75_count) = covs.get((samples * 3) / 4).copied().unwrap_or((0.0, 0));
    if p75_cov > 0.85 && p75_count >= 6 {
        push_info(
            &mut findings,
            "V11",
            "Very dense canvas coverage with minimal negative space.",
            "/nodes",
            "Trim secondary elements or open at least 30% clean breathing margin.",
        );
    }

    if !stats.has_visual_media && fp.palette_oklab.len() <= 2 && stats.leaf_count >= 5 {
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
    if max_l_diff < 0.35
        && !fp.palette_oklab.is_empty()
        && !(stats.has_visual_media && fp.palette_oklab.len() <= 1)
    {
        push_info(
            &mut findings,
            "V13",
            "Weak lightness separation between ground and foreground colors.",
            "/canvas/background",
            "Increase OKLab lightness contrast between primary ink and substrate.",
        );
    }

    let minimal_media_labels = stats.has_visual_media && stats.max_text_size <= 36.0;

    if stats.text_count >= 2 && fp.type_scale_ratio < 1.8 && !minimal_media_labels {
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

    if stats.text_count >= 3
        && stats.text_colors.len() == 1
        && fp.type_scale_ratio < 2.2
        && !minimal_media_labels
    {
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

    let motion_in_media = rhythm.shader_driven || stats.has_motion_media;

    if !motion_in_media && rhythm.longest_hold_s > scene.canvas.duration * 0.55 && scene.canvas.duration >= 4.0 {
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

    if !motion_in_media {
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
                    || p.brightness.is_some()
                    || p.damping.is_some()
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
                "Remove the kit and stay silent, or keep a few sounds from the subject's physical material world (wood, glass, paper, metal, water, stone) with shaped `pitch`/`brightness`/`space`/`pan`.",
            );
        }
    }

    findings.extend(crate::sound_check::sound_restraint(scene, "S4", "S5"));

    let count = findings.len();
    SlopReport { count, findings }
}

struct FgItem<'a> {
    node: &'a ResolvedNode,
    base_box: RectBox,
    offset: f64,
    stage_dur: f64,
    ancestors: Vec<(&'a ResolvedTransform, RectBox)>,
}

struct SkimSlot {
    x: i64,
    y: i64,
    intervals: Vec<(f64, f64)>,
}

#[derive(Default)]
struct SceneScan<'a> {
    translucent_dark_cards: usize,
    ambient_glow_ellipses: usize,
    has_light_surface: bool,
    has_visual_media: bool,
    has_motion_media: bool,
    fg_items: Vec<FgItem<'a>>,
    leaf_count: usize,
    blur_or_bloom_count: usize,
    rounded_rects: usize,
    sharp_rects: usize,
    text_count: usize,
    centered_text_count: usize,
    max_text_size: f64,
    skim_slots: Vec<SkimSlot>,
    tiny_text_ids: Vec<String>,
    text_colors: HashSet<String>,
    entry_times: Vec<f64>,
}

#[allow(clippy::too_many_arguments)]
fn scan_node<'a>(
    node: &'a ResolvedNode,
    boxes: &std::collections::BTreeMap<String, RectBox>,
    cw: f64,
    ch: f64,
    canvas_area: f64,
    time_offset: f64,
    stage_dur: f64,
    ancestors: &[(&'a ResolvedTransform, RectBox)],
    stats: &mut SceneScan<'a>,
) {
    if node.hidden {
        return;
    }
    for eff in &node.effects {
        if matches!(eff, ResolvedEffect::Blur { .. } | ResolvedEffect::Bloom { .. }) {
            stats.blur_or_bloom_count += 1;
        }
    }

    let raw_box = boxes.get(&node.id).copied();
    let eff_box = match (&node.content, raw_box) {
        (
            ResolvedContent::Text {
                text,
                font,
                size,
                weight,
                line_height,
                tracking,
                align,
                ..
            },
            Some(r),
        ) => {
            let w_val = weight.as_ref().map(|a| a.eval(node.time_in)).unwrap_or(400.0);
            let tr_val = tracking.as_ref().map(|a| a.eval(node.time_in)).unwrap_or(0.0);
            Some(text_measured_ink_box(
                r,
                text,
                font.as_deref(),
                *size,
                w_val,
                *line_height,
                tr_val,
                *align,
            ))
        }
        (ResolvedContent::Path { d, stroke, .. }, Some(r)) => {
            let sw = stroke.as_ref().map(|s| s.width).unwrap_or(0.0);
            path_ink_box(r, d, sw).or(Some(r))
        }
        _ => raw_box,
    };
    let node_area = eff_box
        .map(|b| (b.width * b.height).max(0.0))
        .unwrap_or(0.0);

    if !matches!(node.content, ResolvedContent::Group { .. }) {
        stats.leaf_count += 1;
        stats.entry_times.push(time_offset + node.time_in);
        let full_bleed_band = matches!(
            node.content,
            ResolvedContent::Rect { .. } | ResolvedContent::Path { .. }
        ) && eff_box
            .map(|b| b.width >= cw * 0.92 || b.height >= ch * 0.92)
            .unwrap_or(false);
        let stroke_only = match &node.content {
            ResolvedContent::Path { fill, .. } => fill.is_none(),
            ResolvedContent::Rect { fill, .. } | ResolvedContent::Ellipse { fill, .. } => fill.is_none(),
            _ => false,
        };
        let is_backdrop = matches!(node.content, ResolvedContent::Gpu { .. })
            || stroke_only
            || node_area >= canvas_area * 0.85
            || full_bleed_band;
        if !is_backdrop {
            if let Some(b) = eff_box.filter(|b| b.width > 0.5 && b.height > 0.5) {
                stats.fg_items.push(FgItem {
                    node,
                    base_box: b,
                    offset: time_offset,
                    stage_dur,
                    ancestors: ancestors.to_vec(),
                });
            }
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
            let mut next_anc = ancestors.to_vec();
            if let (Some(tr), Some(r)) = (&node.transform, raw_box) {
                next_anc.push((tr, r));
            }
            for c in children {
                scan_node(c, boxes, cw, ch, canvas_area, time_offset, stage_dur, &next_anc, stats);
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
        ResolvedContent::Video { .. } => {
            stats.has_visual_media = true;
            stats.has_motion_media = true;
        }
        ResolvedContent::Lottie { .. } => {
            stats.has_motion_media = true;
            if node_area >= canvas_area * 0.15 {
                stats.has_visual_media = true;
            }
        }
        ResolvedContent::Image { .. } | ResolvedContent::Svg { .. } => {
            if node_area >= canvas_area * 0.15 {
                stats.has_visual_media = true;
            }
        }
        ResolvedContent::Gpu { op, .. } => {
            if matches!(op.as_str(), "shader" | "raymarch" | "feedback" | "render3d") {
                stats.has_visual_media = true;
                stats.has_motion_media = true;
            } else if matches!(op.as_str(), "noise" | "marble" | "starfield" | "gradient") {
                stats.has_visual_media = true;
            }
        }
        ResolvedContent::Text {
            size,
            color,
            align,
            skim,
            ..
        } => {
            stats.max_text_size = stats.max_text_size.max(*size);
            let mut merged_skim = false;
            if *skim {
                if let Some(b) = raw_box {
                    let x = b.x.round() as i64;
                    let y = b.y.round() as i64;
                    let abs_in = time_offset + node.time_in;
                    let abs_out = time_offset + node.time_out;
                    if let Some(slot) = stats.skim_slots.iter_mut().find(|s| {
                        (s.x - x).abs() <= 2
                            && (s.y - y).abs() <= 2
                            && s.intervals
                                .iter()
                                .all(|&(a, b_end)| abs_out <= a + 0.05 || abs_in >= b_end - 0.05)
                    }) {
                        slot.intervals.push((abs_in, abs_out));
                        merged_skim = true;
                    } else {
                        stats.skim_slots.push(SkimSlot {
                            x,
                            y,
                            intervals: vec![(abs_in, abs_out)],
                        });
                    }
                }
            }
            if !merged_skim {
                stats.text_count += 1;
                if matches!(align, TextAlign::Center) {
                    stats.centered_text_count += 1;
                }
            }
            if *size < 19.0 && !node.pointer.ends_with("/title") {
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

#[cfg(test)]
mod tests {
    use super::analyze_slop;
    use crate::{parse_scene, resolve_scene};

    fn slop_codes(raw: &str) -> Vec<String> {
        let scene = parse_scene(raw).unwrap();
        let resolved = resolve_scene(&scene).unwrap();
        analyze_slop(&resolved)
            .findings
            .into_iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn v12_and_v13_skip_rich_visual_media_but_catch_pure_2d_monochrome() {
        let seq_scene = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 8, "background": "#03050b" },
          "nodes": [
            { "id": "s1", "type": "video", "src": "p1.mp4", "in": 0, "out": 2, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 } },
            { "id": "s2", "type": "video", "src": "p2.mp4", "in": 2, "out": 4, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 } },
            { "id": "s3", "type": "video", "src": "p3.mp4", "in": 4, "out": 6, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 } },
            { "id": "s4", "type": "video", "src": "p4.mp4", "in": 6, "out": 8, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 } },
            { "id": "t1", "type": "text", "text": "ASTRA", "size": 140, "color": "#f5f6fa", "box": { "x": 120, "y": 460 } },
            { "id": "t2", "type": "text", "text": "6.3", "size": 420, "color": "#f5f6fa", "in": 2, "out": 5, "box": { "x": 120, "y": 240 } }
          ]
        }"##;
        let seq_codes = slop_codes(seq_scene);
        assert!(!seq_codes.iter().any(|c| c == "V12"), "{seq_codes:?}");
        assert!(!seq_codes.iter().any(|c| c == "R9"), "{seq_codes:?}");

        let pure_shader = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6, "background": "#04070e" },
          "nodes": [
            { "id": "sh", "type": "gpu", "op": "shader", "params": { "code": "float4 shade(float2 p, float px) { return float4(1,0.5,0.2,1); }" } }
          ]
        }"##;
        let shader_codes = slop_codes(pure_shader);
        assert!(!shader_codes.iter().any(|c| c == "V12" || c == "V13"), "{shader_codes:?}");

        let low_contrast_shader_text = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6, "background": "#04070e" },
          "nodes": [
            { "id": "sh", "type": "gpu", "op": "shader", "params": { "code": "float4 shade(float2 p, float px) { return float4(1,0.5,0.2,1); }" } },
            { "id": "t", "type": "text", "text": "DIM", "size": 48, "color": "#141820", "box": { "x": 100, "y": 100 } }
          ]
        }"##;
        assert!(slop_codes(low_contrast_shader_text).iter().any(|c| c == "V13"));

        let pure_2d_monochrome = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6, "background": "#111111" },
          "nodes": [
            { "id": "icon", "type": "image", "src": "logo.png", "box": { "x": 40, "y": 40, "width": 32, "height": 32 } },
            { "id": "r1", "type": "rect", "fill": "#ffffff", "box": { "x": 100, "y": 100, "width": 200, "height": 20 } },
            { "id": "r2", "type": "rect", "fill": "#ffffff", "box": { "x": 100, "y": 200, "width": 200, "height": 20 } },
            { "id": "r3", "type": "rect", "fill": "#ffffff", "box": { "x": 100, "y": 300, "width": 200, "height": 20 } },
            { "id": "t1", "type": "text", "text": "Headline", "size": 96, "color": "#ffffff", "box": { "x": 100, "y": 420 } },
            { "id": "t2", "type": "text", "text": "Caption", "size": 24, "color": "#ffffff", "box": { "x": 100, "y": 560 } }
          ]
        }"##;
        assert!(slop_codes(pure_2d_monochrome).iter().any(|c| c == "V12"));
    }

    #[test]
    fn minimal_media_labels_and_sequential_skim_readouts_avoid_t2_t10_false_positives() {
        let resonance_like = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 10, "background": "#04070e" },
          "nodes": [
            { "id": "wire", "type": "gpu", "op": "shader", "params": { "code": "float4 shade(float2 p, float px) { return float4(1,0.5,0.2,1); }" } },
            { "id": "name", "type": "text", "font": "ultrafast:mono", "size": 26, "color": "#d4e4e6", "text": "RESONANCE", "box": { "x": 86, "y": 65 } },
            { "id": "hz1", "type": "text", "font": "ultrafast:mono", "size": 26, "color": "#d4e4e6", "in": 0, "out": 2, "skim": true, "text": "110 Hz", "box": { "x": 1720, "y": 979 } },
            { "id": "hz2", "type": "text", "font": "ultrafast:mono", "size": 26, "color": "#d4e4e6", "in": 2, "out": 4, "skim": true, "text": "220 Hz", "box": { "x": 1720, "y": 979 } },
            { "id": "hz3", "type": "text", "font": "ultrafast:mono", "size": 26, "color": "#d4e4e6", "in": 4, "out": 6, "skim": true, "text": "330 Hz", "box": { "x": 1720, "y": 979 } },
            { "id": "hz4", "type": "text", "font": "ultrafast:mono", "size": 26, "color": "#d4e4e6", "in": 6, "out": 8, "skim": true, "text": "440 Hz", "box": { "x": 1720, "y": 979 } },
            { "id": "hz5", "type": "text", "font": "ultrafast:mono", "size": 26, "color": "#d4e4e6", "in": 8, "out": 10, "skim": true, "text": "110 Hz", "box": { "x": 1720, "y": 979 } }
          ]
        }"##;
        let res_codes = slop_codes(resonance_like);
        assert!(
            !res_codes
                .iter()
                .any(|c| matches!(c.as_str(), "V12" | "V13" | "T2" | "T10")),
            "{res_codes:?}"
        );

        let shader_flat_headline = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6, "background": "#04070e" },
          "nodes": [
            { "id": "wire", "type": "gpu", "op": "shader", "params": { "code": "float4 shade(float2 p, float px) { return float4(1,0.5,0.2,1); }" } },
            { "id": "h", "type": "text", "size": 64, "color": "#ffffff", "text": "Headline", "box": { "x": 100, "y": 200 } },
            { "id": "s", "type": "text", "size": 48, "color": "#ffffff", "text": "Subtitle", "box": { "x": 100, "y": 300 } }
          ]
        }"##;
        assert!(slop_codes(shader_flat_headline).iter().any(|c| c == "T2"));

        let pure_2d_flat = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6, "background": "#111111" },
          "nodes": [
            { "id": "a", "type": "text", "size": 26, "color": "#ffffff", "text": "ONE", "box": { "x": 100, "y": 100 } },
            { "id": "b", "type": "text", "size": 26, "color": "#ffffff", "text": "TWO", "box": { "x": 100, "y": 200 } },
            { "id": "c", "type": "text", "size": 26, "color": "#ffffff", "text": "THREE", "box": { "x": 100, "y": 300 } }
          ]
        }"##;
        let flat_codes = slop_codes(pure_2d_flat);
        assert!(flat_codes.iter().any(|c| c == "T2"), "{flat_codes:?}");
        assert!(flat_codes.iter().any(|c| c == "T10"), "{flat_codes:?}");
    }

    #[test]
    fn s3_catches_unsculpted_kit_but_allows_brightness_or_synth() {
        let cliche = r##"{
          "canvas": { "width": 1920, "height": 1080, "duration": 6 },
          "nodes": [],
          "audio": [
            { "sfx": "riser", "in": 0.5 },
            { "sfx": "boom", "in": 1.6 },
            { "sfx": "chime", "in": 2.2 }
          ]
        }"##;
        assert!(slop_codes(cliche).iter().any(|c| c == "S3"));

        let sculpted_brightness = r##"{
          "canvas": { "width": 1920, "height": 1080, "duration": 6 },
          "nodes": [],
          "audio": [
            { "sfx": "riser", "in": 0.5, "brightness": 0.2 },
            { "sfx": "boom", "in": 1.6 },
            { "sfx": "chime", "in": 2.2 }
          ]
        }"##;
        assert!(!slop_codes(sculpted_brightness).iter().any(|c| c == "S3"));
    }
}
