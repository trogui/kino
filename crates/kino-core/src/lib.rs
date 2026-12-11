pub mod backend;
pub mod captions;
pub mod check;
pub mod curve;
pub mod diff;
pub mod expand;
pub mod fingerprint;
pub mod fmt;
mod font_metrics;
mod schema_guide;
pub(crate) mod geometry_check;
pub mod inspect;
pub mod layout;
pub mod qr;
pub mod rhythm;
pub mod scene;
pub mod sfx;
pub mod slop;
mod sound_check;
pub mod spark;
pub mod time;
pub mod validate;

pub use backend::{
    Backend, BackendInfo, BackendKind, FrameOptions, RenderOptions, RenderResult, SheetOptions,
};
pub use check::{
    check_scene, check_scene_for_path, check_scene_with_options, CheckReport, Diagnostic, Severity,
};
pub use curve::{Anim, Ease, Keyframe, NamedEase, ResolvedAnim, ResolvedKeyframe};
pub use diff::{diff_scenes, DiffReport, NodeDiff};
pub use expand::{resolve_scene, ExpandError};
pub use fingerprint::{
    append_history, fingerprint_distance, fingerprint_scene, hex_to_oklab, history_spark_stats,
    load_history, oklab_distance, rgb_to_oklab, structural_distance, HistoryEntry, OklabColor,
    SceneFingerprint,
};
pub use fmt::{format_scene, format_scene_raw, scene_schema, scene_schema_topic, SCHEMA_TOPICS};
pub use inspect::{inspect_scene, InspectReport, InspectedNode, OverlapPair};
pub use layout::{bundled_fonts, compute_layout, FontInfo, LayoutMap, RectBox};
pub use rhythm::{analyze_rhythm, EnergyBucket, FlashViolation, RhythmReport};
pub use scene::{
    hydrate_events, hydrate_targets, load_scene_from_path, parse_scene, AudioBusSpec,
    AudioDuckSpec, AudioMixSpec, CameraFollowSpec, ClipEvents, CuesSpec, ResolvedContent,
    ResolvedCues, ResolvedNode, ResolvedScene, ResolvedShot, Scene, SceneMeta, ShotSpec,
    ShotTransition, SoundSeed, SparkMeta, TransitionKind, TreatmentMeta,
};
pub use sfx::{
    canonical_sfx_name, is_atmosphere_preset, is_valid_material, is_valid_sfx,
    materialize_sfx_params_wav, materialize_sfx_wav, parse_note_hz, render_sfx_stereo,
    sfx_catalog_by_category, sfx_catalog_by_use, sfx_catalog_info,
    sfx_params_duration_and_peak, sfx_params_slug, sfx_peak_seconds, sfx_seconds,
    synthesize_sfx_params_wav, synthesize_sfx_wav, validate_sfx_params, PresetMeta,
    SfxCategoryInfo, SfxParams, SfxPresetInfo, SfxSpec, SfxUseGroupInfo, SynthSpec,
    PRESET_CATALOG, SFX_MATERIALS, SFX_PRESETS, SYNTH_FILTERS, SYNTH_WAVES,
};
pub use slop::{analyze_slop, SlopReport};
pub use spark::{
    catalog as spark_catalog, generate_spark, generate_spark_with_options, SparkConstraint,
    SparkOptions, SparkPrompt,
};
pub use time::{MarkerTable, TimeError, TimeSpec};
pub use validate::{SceneParseError, UnknownField};

pub fn strip_text_nodes(scene: &mut ResolvedScene) {
    filter_text_nodes(&mut scene.nodes);
    filter_text_nodes(&mut scene.hud);
    for shot in &mut scene.shots {
        filter_text_nodes(&mut shot.nodes);
    }
}

fn filter_text_nodes(nodes: &mut Vec<ResolvedNode>) {
    nodes.retain(|n| {
        !matches!(
            n.content,
            ResolvedContent::Text { .. } | ResolvedContent::Captions { .. }
        )
    });
    for n in nodes.iter_mut() {
        if let ResolvedContent::Group { children, .. } = &mut n.content {
            filter_text_nodes(children);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_chained_markers_and_detects_cycles() {
        let mut raw = std::collections::BTreeMap::new();
        raw.insert("intro".to_string(), TimeSpec::Seconds(0.5));
        raw.insert("mid".to_string(), TimeSpec::Expr("@intro + 1.2s".to_string()));
        raw.insert("end".to_string(), TimeSpec::Expr("@mid - 200ms".to_string()));

        let table = MarkerTable::resolve_all(&raw).unwrap();
        assert!((table.get("intro").unwrap() - 0.5).abs() < 1e-6);
        assert!((table.get("mid").unwrap() - 1.7).abs() < 1e-6);
        assert!((table.get("end").unwrap() - 1.5).abs() < 1e-6);

        let mut cyclic = std::collections::BTreeMap::new();
        cyclic.insert("a".to_string(), TimeSpec::Expr("@b + 1s".to_string()));
        cyclic.insert("b".to_string(), TimeSpec::Expr("@a + 1s".to_string()));
        assert!(MarkerTable::resolve_all(&cyclic).is_err());
    }

    #[test]
    fn spring_and_bezier_curves_evaluate_cleanly() {
        let spring = Ease::Named(NamedEase::Spring);
        assert!((spring.apply(0.0) - 0.0).abs() < 1e-6);
        assert!((spring.apply(1.0) - 1.0).abs() < 1e-6);
        let peak = (0..=100)
            .map(|i| spring.apply(i as f64 / 100.0))
            .fold(0.0_f64, f64::max);
        assert!(peak > 1.02 && peak < 1.06, "peak={peak}");

        let bez = Ease::Bezier {
            bezier: [0.16, 1.0, 0.3, 1.0],
        };
        assert!((bez.apply(0.0) - 0.0).abs() < 1e-6);
        assert!((bez.apply(1.0) - 1.0).abs() < 1e-6);
        assert!(bez.apply(0.5) > 0.7);

        let x1_zero = Ease::Bezier {
            bezier: [0.0, 0.85, 0.25, 1.0],
        };
        let u_param = 0.25_f64;
        let inv = 1.0 - u_param;
        let x_exact = 3.0 * inv * u_param * u_param * 0.25 + u_param.powi(3);
        let y_exact = 3.0 * inv * inv * u_param * 0.85 + 3.0 * inv * u_param * u_param * 1.0 + u_param.powi(3);
        let y_eval = x1_zero.apply(x_exact);
        assert!(
            (y_eval - y_exact).abs() < 1e-5,
            "x1=0 bezier error: eval={y_eval} exact={y_exact}"
        );
    }

    #[test]
    fn expands_defs_repeat_and_computes_taffy_layout() {
        let json = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0, "background": "#0a0d14" },
          "markers": { "start": "0.2s", "cards": "@start + 0.3s" },
          "defs": {
            "pill": {
              "type": "group",
              "in": "@cards",
              "box": { "height": 120 },
              "layout": { "display": "flex", "direction": "row", "padding": 24, "align": "center" },
              "fill": "#1e293b",
              "radius": 16,
              "children": [
                { "id": "label", "type": "text", "text": "{{item.label}}", "size": 36, "color": "#f8fafc" }
              ]
            }
          },
          "nodes": [
            {
              "id": "stack",
              "type": "group",
              "box": { "x": 160, "y": 200, "width": 800, "height": 500 },
              "layout": { "display": "flex", "direction": "column", "gap": 24 },
              "children": [
                {
                  "id": "row",
                  "type": "repeat",
                  "def": "pill",
                  "stagger": 0.15,
                  "items": [
                    { "label": "Fast GPU" },
                    { "label": "Taffy Layout" },
                    { "label": "Zero Chrome" }
                  ]
                }
              ]
            }
          ]
        }"##;
        let scene: Scene = serde_json::from_str(json).unwrap();
        let report = check_scene(&scene);
        assert!(report.ok, "unexpected errors: {:?}", report.diagnostics);

        let resolved = resolve_scene(&scene).unwrap();
        let inspected = inspect_scene(&resolved, 1.5, None);
        assert!(inspected.visible_count >= 7);
        assert!(inspected.text_overlaps.is_empty());

        let r0 = inspected.nodes.iter().find(|n| n.id == "row_0").unwrap();
        let r1 = inspected.nodes.iter().find(|n| n.id == "row_1").unwrap();
        assert!((r1.layout_box.y - (r0.layout_box.y + 120.0 + 24.0)).abs() < 1.0);
        assert!((r1.time_in - (r0.time_in + 0.15)).abs() < 1e-6);
    }

    fn opacity_keys(node: &ResolvedNode) -> Vec<f64> {
        match &node.opacity {
            ResolvedAnim::Keys(ks) => ks.iter().map(|k| k.t).collect(),
            ResolvedAnim::Static(_) => Vec::new(),
        }
    }

    fn find<'a>(nodes: &'a [ResolvedNode], id: &str) -> Option<&'a ResolvedNode> {
        for n in nodes {
            if n.id == id {
                return Some(n);
            }
            if let ResolvedContent::Group { children, .. } = &n.content {
                if let Some(f) = find(children, id) {
                    return Some(f);
                }
            }
        }
        None
    }

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "expected {b}, got {a}");
    }

    #[test]
    fn parse_scene_substitutes_vars_and_keeps_template_placeholders() {
        let json = r##"{
          "vars": { "accent": "#ff3366", "base": 40, "title": "Hello {{who}}", "who": "kino" },
          "canvas": { "width": 1280, "height": 720, "duration": 3.0, "background": "#000000" },
          "defs": {
            "chip": { "type": "text", "text": "{{item.label}} #{{i}}", "color": "{{accent}}", "size": "{{base}}" }
          },
          "nodes": [
            { "id": "title", "type": "text", "text": "{{title}}", "color": "{{accent}}", "size": "{{base}}", "out": 3.0 },
            { "id": "chips", "type": "repeat", "def": "chip", "items": [{ "label": "A" }, { "label": "B" }] }
          ]
        }"##;
        let scene = parse_scene(json).unwrap();
        assert_eq!(scene.vars.get("accent").unwrap(), "#ff3366");
        let defs_text = scene.defs["chip"]["text"].as_str().unwrap();
        assert_eq!(defs_text, "{{item.label}} #{{i}}");
        assert_eq!(scene.defs["chip"]["color"], "#ff3366");
        assert_eq!(scene.defs["chip"]["size"], 40);

        let resolved = resolve_scene(&scene).unwrap();
        match &find(&resolved.nodes, "title").unwrap().content {
            ResolvedContent::Text { text, color, size, .. } => {
                assert_eq!(text, "Hello kino");
                assert_eq!(color, "#ff3366");
                approx(*size, 40.0);
            }
            other => panic!("unexpected {other:?}"),
        }
        match &find(&resolved.nodes, "chips_1").unwrap().content {
            ResolvedContent::Text { text, .. } => assert_eq!(text, "B #1"),
            other => panic!("unexpected {other:?}"),
        }

        let round = serde_json::to_string(&scene).unwrap();
        assert!(round.contains("\"vars\""));
        let plain = parse_scene(r##"{ "canvas": { "width": 10, "height": 10, "duration": 1.0 } }"##).unwrap();
        assert!(plain.vars.is_empty());
        assert!(!serde_json::to_string(&plain).unwrap().contains("vars"));
    }

    #[test]
    fn local_in_out_markers_work_inside_defs_and_staggered_repeat() {
        let json = r##"{
          "canvas": { "width": 1920, "height": 1080, "duration": 6.0 },
          "markers": { "data": 1.0, "beat": 2.0 },
          "defs": {
            "bar": {
              "type": "rect",
              "in": "@data",
              "out": "@data + 3s",
              "fill": "#22c55e",
              "box": { "x": 100, "y": 100, "width": 200, "height": 50 },
              "opacity": [
                { "t": "@in", "v": 0.0 },
                { "t": "@in + 0.35s", "v": 1.0 },
                { "t": "@out - 0.2s", "v": 1.0 },
                { "t": "@out", "v": 0.0 }
              ],
              "transform": { "rotation": [ { "t": "@beat", "v": 0.0 }, { "t": "@beat + 0.5s", "v": 10.0 } ] }
            }
          },
          "nodes": [
            { "id": "bars", "type": "repeat", "def": "bar", "stagger": 0.25, "count": 3 },
            { "id": "single", "type": "use", "def": "bar", "time_offset": 0.5 },
            {
              "id": "box", "type": "group", "in": 0.5, "out": 4.0,
              "children": [
                { "id": "child", "type": "rect", "box": { "width": 10, "height": 10 }, "fill": "#ffffff",
                  "opacity": [ { "t": "@in + 0.1s", "v": 0.0 }, { "t": "@out", "v": 1.0 } ] }
              ]
            }
          ]
        }"##;
        let scene = parse_scene(json).unwrap();
        let resolved = resolve_scene(&scene).unwrap();
        for idx in 0..3 {
            let n = find(&resolved.nodes, &format!("bars_{idx}")).unwrap();
            let shift = 0.25 * idx as f64;
            approx(n.time_in, 1.0 + shift);
            approx(n.time_out, 4.0 + shift);
            let ks = opacity_keys(n);
            approx(ks[0], 1.0 + shift);
            approx(ks[1], 1.35 + shift);
            approx(ks[2], 3.8 + shift);
            approx(ks[3], 4.0 + shift);
            let rot = match &n.transform.as_ref().unwrap().rotation {
                Some(ResolvedAnim::Keys(ks)) => ks[0].t,
                _ => panic!("rotation keys"),
            };
            approx(rot, 2.0 + shift);
        }
        let single = find(&resolved.nodes, "single").unwrap();
        approx(single.time_in, 1.5);
        let ks = opacity_keys(single);
        approx(ks[0], 1.5);
        approx(ks[1], 1.85);
        approx(ks[3], 4.5);

        let child = find(&resolved.nodes, "child").unwrap();
        approx(child.time_in, 0.5);
        let ks = opacity_keys(child);
        approx(ks[0], 0.6);
        approx(ks[1], 4.0);

        let report = check_scene(&scene);
        assert!(
            !report.diagnostics.iter().any(|d| d.code == "keyframe_outside_window"),
            "{:?}",
            report.diagnostics
        );
    }

    #[test]
    fn repeat_without_in_staggers_window_from_parent() {
        let json = r##"{
          "canvas": { "width": 800, "height": 600, "duration": 4.0 },
          "nodes": [
            { "id": "g", "type": "group", "in": 0.5, "children": [
              { "id": "dot", "type": "repeat", "stagger": 0.2, "count": 2,
                "template": { "type": "ellipse", "fill": "#ffffff", "box": { "width": 10, "height": 10 },
                  "opacity": [ { "t": "@in", "v": 0 }, { "t": "@in + 0.3s", "v": 1 } ] } }
            ] }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(json).unwrap()).unwrap();
        let d1 = find(&resolved.nodes, "dot_1").unwrap();
        approx(d1.time_in, 0.7);
        approx(opacity_keys(d1)[1], 1.0);
    }

    #[test]
    fn warns_when_keyframes_fall_outside_node_window() {
        let json = r##"{
          "canvas": { "width": 1920, "height": 1080, "duration": 6.0 },
          "nodes": [
            { "id": "late", "type": "rect", "in": 2.0, "out": 5.0, "fill": "#ffffff",
              "box": { "width": 100, "height": 100 },
              "opacity": [ { "t": 0.0, "v": 0.0 }, { "t": 0.75, "v": 1.0 } ] },
            { "id": "early", "type": "rect", "in": 0.0, "out": 1.0, "fill": "#ffffff",
              "box": { "width": 100, "height": 100 },
              "effects": [ { "type": "blur", "radius": [ { "t": 1.5, "v": 0 }, { "t": 2.0, "v": 8 } ] } ] },
            { "id": "fine", "type": "rect", "in": 2.0, "out": 5.0, "fill": "#ffffff",
              "box": { "width": 100, "height": 100 },
              "opacity": [ { "t": "@in", "v": 0.0 }, { "t": "@in + 0.75s", "v": 1.0 } ] }
          ]
        }"##;
        let scene = parse_scene(json).unwrap();
        let report = check_scene(&scene);
        let hits: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "keyframe_outside_window")
            .collect();
        assert_eq!(hits.len(), 2, "{:?}", report.diagnostics);
        let late = hits.iter().find(|d| d.node_id.as_deref() == Some("late")).unwrap();
        assert_eq!(late.severity, Severity::Warning);
        assert_eq!(late.json_pointer, "/nodes/0/opacity");
        approx(late.time.unwrap(), 0.75);
        assert!(late.fix_hint.as_ref().unwrap().contains("@in"));
        let early = hits.iter().find(|d| d.node_id.as_deref() == Some("early")).unwrap();
        assert_eq!(early.json_pointer, "/nodes/1/effects/0/radius");
        approx(early.time.unwrap(), 1.5);
        assert!(report.ok);
    }

    #[test]
    fn reports_unresolved_placeholders_and_invalid_audio() {
        let json = r##"{
          "vars": { "accent": "#ff3366" },
          "canvas": { "width": 1920, "height": 1080, "duration": 4.0 },
          "audio": [
            { "id": "music", "src": "", "in": 0.0 },
            { "id": "sfx", "src": "{{sfx_path}}", "in": 2.0, "out": 1.0 }
          ],
          "nodes": [
            { "id": "t", "type": "text", "text": "Hi {{name}}", "color": "{{accent}}", "size": 64, "out": 4.0 },
            { "id": "img", "type": "image", "src": "{{logo}}", "box": { "width": 10, "height": 10 } },
            { "id": "r", "type": "rect", "fill": "{{brand}}", "box": { "width": 10, "height": 10 } }
          ]
        }"##;
        let scene = parse_scene(json).unwrap();
        let report = check_scene(&scene);
        assert!(!report.ok);
        let placeholders: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "unresolved_placeholder")
            .map(|d| d.json_pointer.as_str())
            .collect();
        assert!(placeholders.contains(&"/nodes/0/text"), "{placeholders:?}");
        assert!(!placeholders.contains(&"/nodes/0/color"));
        assert!(placeholders.contains(&"/nodes/1/src"));
        assert!(placeholders.contains(&"/nodes/2/fill"));
        assert!(placeholders.contains(&"/audio/1/src"));
        assert!(report
            .diagnostics
            .iter()
            .filter(|d| d.code == "unresolved_placeholder")
            .all(|d| d.severity == Severity::Error && d.fix_hint.is_some()));

        let audio: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "invalid_audio_window")
            .collect();
        assert!(audio.iter().any(|d| d.json_pointer == "/audio/0/src"));
        assert!(audio.iter().any(|d| d.json_pointer == "/audio/1"));
        assert!(audio.iter().all(|d| d.severity == Severity::Error));
    }

    #[test]
    fn on_twos_and_on_threes_quantize_in_global_phase() {
        let a = ResolvedAnim::Keys(vec![
            ResolvedKeyframe {
                t: 0.0,
                v: 0.0_f64,
                ease: Ease::Named(NamedEase::OnTwos),
            },
            ResolvedKeyframe {
                t: 2.0,
                v: 100.0,
                ease: Ease::Named(NamedEase::Linear),
            },
        ]);
        let b = ResolvedAnim::Keys(vec![
            ResolvedKeyframe {
                t: 0.1,
                v: 0.0_f64,
                ease: Ease::Named(NamedEase::OnTwos),
            },
            ResolvedKeyframe {
                t: 1.1,
                v: 100.0,
                ease: Ease::Named(NamedEase::Linear),
            },
        ]);

        let tick = 1.0 / 12.0;
        let t_before = 6.0 * tick - 0.002;
        let t_after = 6.0 * tick + 0.002;
        let t_mid = 6.0 * tick + 0.03;

        assert!((a.eval(t_after) - a.eval(t_mid)).abs() < 1e-9);
        assert!((b.eval(t_after) - b.eval(t_mid)).abs() < 1e-9);
        assert!(a.eval(t_after) > a.eval(t_before) + 1.0);
        assert!(b.eval(t_after) > b.eval(t_before) + 1.0);

        let c = ResolvedAnim::Keys(vec![
            ResolvedKeyframe {
                t: 0.0,
                v: 0.0_f64,
                ease: Ease::Named(NamedEase::OnThrees),
            },
            ResolvedKeyframe {
                t: 1.0,
                v: 80.0,
                ease: Ease::Named(NamedEase::Linear),
            },
        ]);
        assert!((c.eval(0.13) - c.eval(0.24)).abs() < 1e-9);
        assert!(c.eval(0.26) > c.eval(0.24) + 5.0);
    }

    #[test]
    fn heavy_settle_snap_overshoot_and_whip_in_physics() {
        let heavy = Ease::Named(NamedEase::HeavySettle);
        let snappy = Ease::Named(NamedEase::Snappy);
        assert!(
            heavy.apply(0.05) < snappy.apply(0.05),
            "heavy_settle should start slower than snappy: {} vs {}",
            heavy.apply(0.05),
            snappy.apply(0.05)
        );
        assert!(heavy.apply(0.8) > 0.9);

        let snap_ov = Ease::Named(NamedEase::SnapOvershoot);
        let peak = (0..=100)
            .map(|i| snap_ov.apply(i as f64 / 100.0))
            .fold(0.0_f64, f64::max);
        assert!(peak > 1.02 && peak < 1.06, "snap_overshoot peak={peak}");

        let whip_in = Ease::Named(NamedEase::WhipIn);
        assert!(whip_in.apply(0.2) < 0.05);
        assert!(whip_in.apply(0.9) > 0.5);
    }

    #[test]
    fn spring_underdamped_warns_below_threshold() {
        let bad = r##"{
          "canvas": { "width": 1280, "height": 720, "duration": 2.0 },
          "nodes": [
            {
              "id": "box",
              "type": "rect",
              "box": { "x": 100, "y": 100, "width": 200, "height": 100 },
              "fill": "#ffffff",
              "opacity": [
                { "t": 0.0, "v": 0.0, "ease": { "spring": [0.3, 1.5] } },
                { "t": 1.0, "v": 1.0 }
              ]
            }
          ]
        }"##;
        let rep = check_scene(&parse_scene(bad).unwrap());
        assert!(rep.ok);
        assert!(rep
            .diagnostics
            .iter()
            .any(|d| d.code == "spring_underdamped" && d.severity == Severity::Warning));

        let good = bad.replace("[0.3, 1.5]", "[0.72, 2.0]");
        let rep2 = check_scene(&parse_scene(&good).unwrap());
        assert!(!rep2
            .diagnostics
            .iter()
            .any(|d| d.code == "spring_underdamped"));
    }

    #[test]
    fn rhythm_counts_cuts_camera_arc_and_wcag_flashes() {
        let cut_scene = r##"{
          "meta": { "treatment": { "arc": "peak_middle" } },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0, "background": "#101010" },
          "camera": {
            "zoom": [
              { "t": 0.0, "v": 1.0, "ease": "linear" },
              { "t": 4.0, "v": 1.2 }
            ]
          },
          "nodes": [
            {
              "id": "card",
              "type": "rect",
              "in": 1.8,
              "out": 2.4,
              "box": { "x": 400, "y": 240, "width": 1120, "height": 600 },
              "fill": "#f4f4f4"
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(cut_scene).unwrap()).unwrap();
        let rep = analyze_rhythm(&resolved);
        assert!(rep.cut_count >= 2, "expected in+out cuts, got {}", rep.cut_count);
        assert!(rep.peak_energy > 0.0, "hard cut should register energy");
        assert!(rep.camera_mean_energy > 0.0, "camera motion should be tracked separately");
        assert!(rep.rest_ratio > 0.7, "camera pan should not erase content rest: {}", rep.rest_ratio);
        assert_eq!(rep.arc_declared.as_deref(), Some("peak_middle"));
        assert!(rep.arc_match.unwrap() > 0.35, "arc_match={:?}", rep.arc_match);
        assert!(rep.wcag_flash_violations.is_empty());

        let flash_scene = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 2.0, "background": "#000000" },
          "nodes": [
            { "id": "f1", "type": "rect", "in": 0.10, "out": 0.16, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#ffffff" },
            { "id": "f2", "type": "rect", "in": 0.25, "out": 0.31, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#ffffff" },
            { "id": "f3", "type": "rect", "in": 0.40, "out": 0.46, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#ffffff" },
            { "id": "f4", "type": "rect", "in": 0.55, "out": 0.61, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#ffffff" },
            { "id": "f5", "type": "rect", "in": 0.70, "out": 0.76, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#ffffff" }
          ]
        }"##;
        let check = check_scene(&parse_scene(flash_scene).unwrap());
        assert!(!check.ok, "WCAG flash violation must fail check");
        assert!(check
            .diagnostics
            .iter()
            .any(|d| d.code == "wcag_flash_risk" && d.severity == Severity::Error));
    }

    #[test]
    fn spark_v2_has_42_hex_free_constraints_and_respects_budget_and_history() {
        let cat = spark_catalog();
        assert_eq!(cat.len(), 42);
        for c in &cat {
            let combined = format!("{} {}", c.title, c.rule);
            assert!(
                !combined.contains('#'),
                "spark constraint {} must not contain hex literal: {combined}",
                c.id
            );
        }

        let mut axes = std::collections::HashSet::new();
        for c in &cat {
            axes.insert(c.axis.as_str());
        }
        assert_eq!(axes.len(), 7);
        assert!(axes.contains("sound"));

        let a = generate_spark_with_options(&SparkOptions {
            seed: 42,
            duration: Some(3.0),
            has_asset: false,
            has_audio: false,
            max_cost: 5,
            ..Default::default()
        });
        let b = generate_spark_with_options(&SparkOptions {
            seed: 42,
            duration: Some(3.0),
            has_asset: false,
            has_audio: false,
            max_cost: 5,
            ..Default::default()
        });
        assert_eq!(a.constraints, b.constraints);
        assert!(a.total_cost <= 5);
        assert!((2..=3).contains(&a.constraints.len()));

        let recent: std::collections::HashSet<String> =
            a.constraints.iter().map(|c| c.id.clone()).collect();
        let next = generate_spark_with_options(&SparkOptions {
            seed: 42,
            duration: Some(3.0),
            has_asset: false,
            has_audio: false,
            max_cost: 5,
            recent_ids: recent.clone(),
            ..Default::default()
        });
        assert!(next.constraints.iter().all(|c| !recent.contains(&c.id)));
    }

    #[test]
    fn fingerprint_history_and_slop_detectors_work() {
        let v2_cliche = r##"{
          "meta": { "spark": { "seed": 7, "ids": ["C1", "K2"] } },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 4.0, "background": "#F2EFE9" },
          "nodes": [
            {
              "id": "title",
              "type": "text",
              "text": "EDITORIAL",
              "font": "ultrafast:display",
              "size": 120,
              "color": "#E63218",
              "box": { "x": 160, "y": 300, "width": 900, "height": 140 }
            }
          ]
        }"##;
        let scene_a = parse_scene(v2_cliche).unwrap();
        let res_a = resolve_scene(&scene_a).unwrap();
        let fp_a = fingerprint_scene(&res_a);
        assert_eq!(fp_a.polarity, "light");
        assert_eq!(fp_a.energy_32.len(), 32);
        assert_eq!(fp_a.spark_ids, vec!["C1", "K2"]);

        let slop = analyze_slop(&res_a);
        assert!(slop.findings.iter().any(|d| d.code == "V10"));
        assert!(slop.findings.iter().any(|d| d.code == "R9"));
        assert!(slop.findings.iter().all(|d| d.severity == Severity::Info));

        let v3_cliche = v2_cliche
            .replace("#F2EFE9", "#050505")
            .replace("#E63218", "#A3FF12")
            .replace("ultrafast:display", "ultrafast:mono");
        let res_v3 = resolve_scene(&parse_scene(&v3_cliche).unwrap()).unwrap();
        assert!(analyze_slop(&res_v3).findings.iter().any(|d| d.code == "V10"));

        let color_swap = v2_cliche.replace("#F2EFE9", "#0B1220").replace("#E63218", "#38BDF8");
        let res_b = resolve_scene(&parse_scene(&color_swap).unwrap()).unwrap();
        let fp_b = fingerprint_scene(&res_b);
        assert!(structural_distance(&fp_a, &fp_b) < 0.02);
        assert!(fingerprint_distance(&fp_a, &fp_b) > 0.15);

        let slop_b = analyze_slop(&res_b);
        assert!(slop_b.findings.iter().any(|d| d.code == "V1"));

        let tmp = std::env::temp_dir().join(format!("kino_hist_test_{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        append_history(&tmp, "scene_a.kino.json", &fp_a).unwrap();
        let entries = load_history(&tmp);
        assert_eq!(entries.len(), 1);
        let (recent, counts) = history_spark_stats(&entries);
        assert!(recent.contains("C1"));
        assert_eq!(counts.get("K2"), Some(&1));

        let check = check_scene_with_options(&scene_a, true, Some(&tmp));
        assert!(check.ok);
        assert!(check
            .diagnostics
            .iter()
            .any(|d| d.code == "similar_to_recent" && d.severity == Severity::Info));
        assert!(check.diagnostics.iter().any(|d| d.code == "V10"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn strip_text_nodes_removes_nested_text_for_mute() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "duration": 3.0 },
          "nodes": [
            { "id": "t0", "type": "text", "text": "Hello", "size": 48, "color": "#ffffff" },
            {
              "id": "g",
              "type": "group",
              "box": { "x": 0, "y": 0, "width": 600, "height": 400 },
              "children": [
                { "id": "r", "type": "rect", "box": { "width": 200, "height": 100 }, "fill": "#ff0000" },
                { "id": "t1", "type": "text", "text": "Nested", "size": 32, "color": "#ffffff" }
              ]
            }
          ]
        }"##;
        let mut resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        strip_text_nodes(&mut resolved);
        assert_eq!(resolved.nodes.len(), 1);
        match &resolved.nodes[0].content {
            ResolvedContent::Group { children, .. } => {
                assert_eq!(children.len(), 1);
                assert_eq!(children[0].id, "r");
            }
            _ => panic!("expected group"),
        }
    }

    #[test]
    fn qr_node_expands_with_vars_and_gpu_backdrop_suppresses_false_contrast() {
        let raw = r##"{
          "vars": { "url": "https://example.com" },
          "meta": { "treatment": { "arc": "1 0 | 6 3 | 9 5 | 0" } },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.0, "background": "#F2F4F8" },
          "nodes": [
            {
              "id": "shader_bg",
              "type": "gpu",
              "op": "shader",
              "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
              "params": { "code": "float4 shade(float2 pos, float2 px) { return float4(0,0,0,1); }" }
            },
            {
              "id": "hero_white",
              "type": "text",
              "text": "Beyond",
              "size": 96,
              "color": "#EEF2F7",
              "box": { "x": 120, "y": 200, "width": 600, "height": 120 }
            },
            {
              "id": "clip_box",
              "type": "group",
              "clip": true,
              "box": { "x": 100, "y": 900, "width": 600, "height": 120 },
              "children": [
                {
                  "id": "slide_text",
                  "type": "text",
                  "text": "Masked reveal",
                  "size": 48,
                  "color": "#EEF2F7",
                  "box": { "x": 0, "y": 140, "width": 500, "height": 80 }
                }
              ]
            },
            {
              "id": "qr_code",
              "type": "qr",
              "value": "{{url}}",
              "fg": "#0B1219",
              "bg": "#FFFFFF",
              "box": { "x": 1500, "y": 720, "width": 240, "height": 240 }
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene_for_path(&scene, true, None, None);
        assert!(report.ok);
        assert!(!report.diagnostics.iter().any(|d| d.code == "low_contrast"), "{:?}", report.diagnostics);
        assert!(!report.diagnostics.iter().any(|d| d.code == "out_of_bounds"), "{:?}", report.diagnostics);
        assert!(!report.diagnostics.iter().any(|d| d.code == "V11"), "{:?}", report.diagnostics);

        let resolved = resolve_scene(&scene).unwrap();
        let rhythm = analyze_rhythm(&resolved);
        assert!(rhythm.shader_driven);
        assert!(rhythm.arc_match.unwrap() > 0.45);
        assert!(find(&resolved.nodes, "qr_code_modules").is_some());
    }

    #[test]
    fn product_demo_primitives_and_clipped_wcag_flash_work() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.0, "background": "#F2F4F8" },
          "targets": {
            "row": [400, 300, 400, 120],
            "col": [1000, 100, 300, 700]
          },
          "camera": {
            "frame": [
              { "t": 0.0, "target": "canvas", "padding": 0, "ease": "heavy_settle" },
              { "t": 2.0, "target": "row", "padding": 80, "max_zoom": 3.0 }
            ]
          },
          "nodes": [
            {
              "id": "ui",
              "type": "ui_states",
              "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
              "states": [
                { "at": 0.0, "src": "idle.png" },
                { "at": 1.2, "src": "hover.png", "transition": 0.1 },
                { "at": 2.0, "src": "selected.png" }
              ]
            },
            {
              "id": "spot",
              "type": "spotlight",
              "dim": "#0B1219B8",
              "radius": 14,
              "feather": 16,
              "frames": [
                { "t": 1.0, "target": "row", "padding": 12 },
                { "t": 3.0, "target": "col", "padding": 16 }
              ]
            },
            {
              "id": "cursor",
              "type": "pointer",
              "style": "arrow",
              "waypoints": [
                { "t": 0.5, "pos": [120, 120] },
                { "t": 1.5, "target": "row" }
              ],
              "clicks": [
                { "t": 1.6, "ring_color": "#DC4A4A" }
              ]
            },
            {
              "id": "clip_flash_test",
              "type": "repeat",
              "count": 8,
              "stagger": 0.1,
              "template": {
                "type": "group",
                "in": 0.1,
                "out": 0.16,
                "clip": true,
                "box": { "x": 100, "y": 100, "width": 80, "height": 80 },
                "children": [
                  {
                    "type": "rect",
                    "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
                    "fill": "#FFFFFF"
                  }
                ]
              }
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene(&scene);
        assert!(report.ok, "unexpected errors: {:?}", report.diagnostics);
        assert!(!report.diagnostics.iter().any(|d| d.code == "wcag_flash_risk"));

        let resolved = resolve_scene(&scene).unwrap();
        let cam = resolved.camera.as_ref().unwrap();
        assert!(cam.zoom.as_ref().unwrap().eval(2.0) > 2.0);
        let [px, py] = cam.pan.as_ref().unwrap().eval(2.0);
        assert!((px - (600.0 - 960.0)).abs() < 1.0);
        assert!((py - (360.0 - 540.0)).abs() < 1.0);

        assert!(find(&resolved.nodes, "ui_state_2").is_some());
        assert!(find(&resolved.nodes, "cursor_glyph").is_some());
        assert!(find(&resolved.nodes, "cursor_ring_0").is_some());
        match &find(&resolved.nodes, "spot").unwrap().content {
            ResolvedContent::Gpu { op, params, .. } => {
                assert_eq!(op, "shader");
                assert!(params.contains_key("u0"));
                assert!(params.contains_key("u3"));
            }
            other => panic!("expected spotlight gpu shader, got {other:?}"),
        }
    }

    #[test]
    fn pointer_keeps_constant_size_during_camera_hold_and_supports_drag_press() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.0 },
          "camera": {
            "zoom": [
              { "t": 0.0, "v": 2.0, "ease": "hold" },
              { "t": 3.0, "v": 1.0, "ease": "linear" },
              { "t": 6.0, "v": 1.0 }
            ]
          },
          "nodes": [
            {
              "id": "ptr",
              "type": "pointer",
              "position": [500, 500],
              "drags": [{ "from": 4.0, "to": 5.0 }]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let glyph = find(&resolved.nodes, "ptr_glyph").unwrap();
        let scale = glyph.transform.as_ref().unwrap().scale.as_ref().unwrap();
        let [s_hold, _] = scale.eval(1.5);
        assert!((s_hold - 0.5).abs() < 1e-3, "expected 0.5 during zoom=2 hold, got {s_hold}");
        let [s_drag, _] = scale.eval(4.5);
        assert!((s_drag - 0.84).abs() < 1e-3, "expected 0.84 during drag, got {s_drag}");
        let [s_after, _] = scale.eval(5.5);
        assert!((s_after - 1.0).abs() < 1e-3, "expected 1.0 after drag, got {s_after}");
    }

    #[test]
    fn parse_errors_report_pointer_line_and_unknown_fields_warn() {
        let bad_ease = "{\n  \"canvas\": { \"width\": 1920, \"height\": 1080, \"duration\": 3.0 },\n  \"nodes\": [\n    {\n      \"id\": \"a\",\n      \"type\": \"rect\",\n      \"opacity\": [\n        { \"t\": 0, \"v\": 0, \"ease\": \"ease_out\" },\n        { \"t\": 1, \"v\": 1 }\n      ]\n    }\n  ]\n}";
        let err = parse_scene(bad_ease).unwrap_err().to_string();
        assert!(err.contains("/nodes/0/opacity/0/ease"), "got: {err}");
        assert!(err.contains("line 8"), "got: {err}");
        assert!(err.contains("out_cubic"), "got: {err}");

        let typo_field = r##"{
          "vars": { "who": "kino" },
          "canvas": { "width": 1920, "height": 1080, "duration": 3.0 },
          "nodes": [
            { "id": "r", "type": "rect", "border_radius": 16, "box": { "width": 100, "height": 100 }, "fill": "#fff" },
            { "id": "t", "type": "text", "text": "Hello {{ who }}!", "size": 48, "box": { "x": 20, "y": 20 } }
          ]
        }"##;
        let scene = parse_scene(typo_field).unwrap();
        let report = check_scene(&scene);
        let unk = report
            .diagnostics
            .iter()
            .find(|d| d.code == "unknown_field")
            .expect("expected unknown_field warning");
        assert_eq!(unk.severity, Severity::Warning);
        assert_eq!(unk.json_pointer, "/nodes/0/border_radius");
        assert!(unk.fix_hint.as_deref().unwrap_or("").contains("radius"));

        let resolved = resolve_scene(&scene).unwrap();
        match &find(&resolved.nodes, "t").unwrap().content {
            ResolvedContent::Text { text, .. } => assert_eq!(text, "Hello kino!"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn format_scene_raw_preserves_vars_and_targets_file() {
        let raw = r##"{"vars":{"accent":"#ff3366"},"targets_file":"boxes.json","canvas":{"width":1920,"height":1080,"duration":3.0},"nodes":[{"id":"r","type":"rect","fill":"{{accent}}","box":{"width":100,"height":100}}]}"##;
        let formatted = format_scene_raw(raw).unwrap();
        assert!(formatted.contains("{{accent}}"), "{formatted}");
        assert!(formatted.contains("\"targets_file\""), "{formatted}");
        assert!(!formatted.contains("\"targets\":"), "{formatted}");
    }

    #[test]
    fn nested_repeat_children_do_not_double_shift_in_and_use_keeps_depth_hidden() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "duration": 6.0 },
          "defs": {
            "card": { "type": "rect", "box": { "width": 100, "height": 100 }, "fill": "#fff" }
          },
          "nodes": [
            {
              "id": "rep",
              "type": "repeat",
              "count": 3,
              "stagger": 0.5,
              "template": {
                "type": "group",
                "in": 1.0,
                "out": 4.0,
                "box": { "width": 100, "height": 100 },
                "children": [
                  { "id": "ch", "type": "rect", "in": "@in + 0.1s", "box": { "width": 50, "height": 50 }, "fill": "#fff" }
                ]
              }
            },
            { "id": "u", "type": "use", "def": "card", "depth": 0.4, "hidden": true }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        approx(find(&resolved.nodes, "rep_0").unwrap().time_in, 1.0);
        approx(find(&resolved.nodes, "ch").unwrap().time_in, 1.1);
        approx(find(&resolved.nodes, "rep_1").unwrap().time_in, 1.5);
        approx(find(&resolved.nodes, "ch_2").unwrap().time_in, 1.6);
        approx(find(&resolved.nodes, "rep_2").unwrap().time_in, 2.0);
        approx(find(&resolved.nodes, "ch_3").unwrap().time_in, 2.1);

        let u = find(&resolved.nodes, "u").unwrap();
        assert_eq!(u.depth, Some(0.4));
        assert!(u.hidden);

        let insp = inspect_scene(&resolved, 2.5, None);
        assert!(!insp.nodes.iter().any(|n| n.id == "u"));
    }

    #[test]
    fn pointer_scale_does_not_pollute_rhythm_and_wcag_handles_ui_states_and_dark_strobes() {
        let ptr_scene = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.0 },
          "targets": { "btn": [400, 300, 200, 80] },
          "camera": {
            "frame": [
              { "t": 0.0, "target": "canvas", "ease": "heavy_settle" },
              { "t": 2.0, "target": "btn", "ease": "snappy" },
              { "t": 4.5, "target": "canvas" }
            ]
          },
          "nodes": [
            {
              "id": "ptr",
              "type": "pointer",
              "waypoints": [
                { "t": 0.5, "pos": [100, 100], "ease": "snappy" },
                { "t": 1.8, "target": "btn" }
              ]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(ptr_scene).unwrap()).unwrap();
        let rep = analyze_rhythm(&resolved);
        assert!(rep.animated_segments < 15, "synthetic pointer scale polluted segments: {}", rep.animated_segments);
        assert_ne!(rep.dominant_ease.as_deref(), Some("linear"));

        let ui_rapid = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 3.0 },
          "nodes": [
            {
              "id": "ui",
              "type": "ui_states",
              "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
              "states": [
                { "at": 0.0, "src": "s0.png" },
                { "at": 0.15, "src": "s1.png" },
                { "at": 0.30, "src": "s2.png" },
                { "at": 0.45, "src": "s3.png" },
                { "at": 0.60, "src": "s4.png" },
                { "at": 0.75, "src": "s5.png" }
              ]
            }
          ]
        }"##;
        let check_ui = check_scene(&parse_scene(ui_rapid).unwrap());
        assert!(check_ui.ok, "rapid ui_states must not fail WCAG: {:?}", check_ui.diagnostics);

        let dark_strobe = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 2.0, "background": "#ffffff" },
          "nodes": [
            { "id": "d1", "type": "rect", "in": 0.10, "out": 0.16, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#000000" },
            { "id": "d2", "type": "rect", "in": 0.25, "out": 0.31, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#000000" },
            { "id": "d3", "type": "rect", "in": 0.40, "out": 0.46, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#000000" },
            { "id": "d4", "type": "rect", "in": 0.55, "out": 0.61, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#000000" },
            { "id": "d5", "type": "rect", "in": 0.70, "out": 0.76, "box": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "fill": "#000000" }
          ]
        }"##;
        let check_dark = check_scene(&parse_scene(dark_strobe).unwrap());
        assert!(!check_dark.ok, "dark strobe over white canvas must fail WCAG");
        assert!(check_dark.diagnostics.iter().any(|d| d.code == "wcag_flash_risk"));
    }

    #[test]
    fn sfx_presets_synthesize_valid_wav_and_materialize() {
        let dir = std::env::temp_dir().join(format!("kino_sfx_test_{}", std::process::id()));
        for &preset in SFX_PRESETS {
            assert!(is_valid_sfx(preset), "invalid preset {preset}");
            assert!(is_valid_sfx(&format!("sfx:{preset}")));
            let wav = synthesize_sfx_wav(preset).expect("wav bytes");
            assert!(wav.len() > 44, "wav too short for {preset}");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            let path = materialize_sfx_wav(&format!("sfx:{preset}"), &dir).unwrap();
            assert!(path.is_file());
        }
        assert!(!is_valid_sfx("sfx:not_a_real_sound"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shots_sequence_transitions_hud_and_audio_buses_resolve_cleanly() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.0, "background": "#0E1117" },
          "cues": { "names": { "hook": "1.2s" } },
          "mix": {
            "loudness": -14,
            "true_peak": -1,
            "voice": { "loudness": -14 },
            "music": { "gain_db": -12, "duck": { "under": "voice", "by": 10, "attack": 0.08, "release": 0.45 } }
          },
          "shots": [
            {
              "id": "open",
              "duration": 2.5,
              "background": "#10141C",
              "nodes": [
                { "id": "s1_title", "type": "text", "text": "Opening shot", "size": 72, "color": "#FFFFFF", "box": { "x": 120, "y": 140, "width": 700 } }
              ],
              "audio": [
                { "id": "hit1", "sfx": "sub_hit", "in": 0.1, "bus": "sfx" }
              ]
            },
            {
              "id": "detail",
              "duration": 3.5,
              "transition": { "kind": "wipe", "duration": 0.4, "direction": 0, "sfx": "whoosh_fast" },
              "nodes": [
                { "id": "s2_title", "type": "text", "text": "Second shot", "size": 72, "color": "#FFFFFF", "box": { "x": 120, "y": 140, "width": 700 } }
              ]
            }
          ],
          "hud": [
            {
              "id": "caps",
              "type": "captions",
              "words": "0.0 0.5 Hello\n0.5 1.0 world",
              "style": "karaoke",
              "color": "#FFFFFF",
              "highlight": "#FFD23F"
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene(&scene);
        assert!(report.ok, "unexpected errors: {:?}", report.diagnostics);

        let resolved = resolve_scene(&scene).unwrap();
        assert_eq!(resolved.shots.len(), 2);
        assert!((resolved.shots[0].start - 0.0).abs() < 1e-6);
        assert!((resolved.shots[1].start - 2.5).abs() < 1e-6);
        assert_eq!(resolved.hud.len(), 1);
        assert!(resolved.audio.iter().any(|a| a.src == "sfx:sub_hit" && a.bus.as_deref() == Some("sfx")));
        assert!(resolved.audio.iter().any(|a| a.src == "sfx:whoosh_fast"));

        let insp_early = inspect_scene(&resolved, 1.0, None);
        assert!(insp_early.nodes.iter().any(|n| n.id == "s1_title"));
        assert!(!insp_early.nodes.iter().any(|n| n.id == "s2_title"));
        assert!(insp_early.nodes.iter().any(|n| n.id == "caps"));

        let insp_late = inspect_scene(&resolved, 3.5, None);
        assert!(insp_late.nodes.iter().any(|n| n.id == "s2_title"));
        assert!(!insp_late.nodes.iter().any(|n| n.id == "s1_title"));
    }

    #[test]
    fn events_pointer_auto_sfx_camera_follow_and_window_frame() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 3.0, "background": "#0B0E14" },
          "events": {
            "demo": {
              "video": "demo.mp4",
              "fps": 60,
              "duration": 3.0,
              "viewport": [1920, 1080],
              "waypoints": [
                { "t": 0.0, "pos": [400, 300] },
                { "t": 1.0, "pos": [1500, 820] },
                { "t": 2.2, "pos": [960, 540] }
              ],
              "clicks": [
                { "t": 1.1, "pos": [1500, 820] }
              ],
              "keys": [
                { "t": 1.5, "key": "a" },
                { "t": 1.6, "key": "b" }
              ]
            }
          },
          "camera": {
            "follow": {
              "events": "demo",
              "zoom": 1.35,
              "click_zoom": 1.75,
              "click_hold": 0.4,
              "clamp_to_canvas": true
            }
          },
          "nodes": [
            {
              "id": "win",
              "type": "window_frame",
              "title": "Echo Studio",
              "chrome": "macos",
              "radius": 16,
              "box": { "x": 160, "y": 90, "width": 1600, "height": 900 },
              "children": [
                { "id": "content", "type": "rect", "box": { "x": 0, "y": 0, "width": 1600, "height": 860 }, "fill": "#151922" }
              ]
            },
            {
              "id": "cursor",
              "type": "pointer",
              "events": "demo",
              "click_sfx": "click_soft",
              "key_sfx": "key_tap"
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene(&scene);
        assert!(report.ok, "unexpected errors: {:?}", report.diagnostics);

        let resolved = resolve_scene(&scene).unwrap();
        let cam = resolved.camera.as_ref().unwrap();
        assert!(cam.synthetic_motion);
        let zoom = cam.zoom.as_ref().unwrap();
        assert!(zoom.eval(1.25) > 1.5, "expected click zoom burst, got {}", zoom.eval(1.25));
        let pan = cam.pan.as_ref().unwrap();
        for i in 0..=30 {
            let t = i as f64 * 0.1;
            let [px, py] = pan.eval(t);
            let z = zoom.eval(t).max(1.0);
            let max_x = 960.0 * (1.0 - 1.0 / z) + 2.0;
            let max_y = 540.0 * (1.0 - 1.0 / z) + 2.0;
            assert!(px.abs() <= max_x, "pan x={px} exceeded canvas clamp {max_x} at t={t}");
            assert!(py.abs() <= max_y, "pan y={py} exceeded canvas clamp {max_y} at t={t}");
        }

        let click_tracks = resolved.audio.iter().filter(|a| a.src == "sfx:click_soft").count();
        let key_tracks = resolved.audio.iter().filter(|a| a.src == "sfx:key_tap").count();
        assert_eq!(click_tracks, 1);
        assert_eq!(key_tracks, 2);

        let rhythm = analyze_rhythm(&resolved);
        assert!(rhythm.animated_segments < 25, "camera.follow polluted rhythm segments: {}", rhythm.animated_segments);
    }

    #[test]
    fn treatment_8_fields_schema_capture_spec_and_smooth_follow_without_drift() {
        let schema = scene_schema().unwrap();
        assert!(schema.get("x-capture-spec").is_some());
        assert!(schema.get("x-sfx-presets").is_some());

        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 3.0, "background": "#0B0E14" },
          "meta": {
            "treatment": {
              "subject": "VGC replay vault",
              "tension": "raw logs vs instant insight",
              "verb": "filters snap",
              "material": "matte paper + crisp ink",
              "type_voice": "Geist + Fraunces",
              "arc": "crescendo",
              "staging": "asymmetric left rail",
              "risk": "high-contrast split"
            }
          },
          "events": {
            "clip1": {
              "viewport": [1920, 1080],
              "waypoints": [
                { "t": 0.0, "pos": [960, 540] },
                { "t": 0.6, "pos": [960, 540] },
                { "t": 1.2, "pos": [1500, 300] }
              ],
              "clicks": [
                { "t": 1.3, "pos": [1500, 300] }
              ]
            }
          },
          "camera": {
            "follow": {
              "events": "clip1",
              "zoom": 1.2,
              "click_zoom": 1.5,
              "dead_zone": 40
            }
          },
          "nodes": [
            {
              "id": "win",
              "type": "window_frame",
              "title": "app.example.com",
              "box": { "x": 90, "y": 40, "width": 1740, "height": 1000 },
              "children": []
            },
            {
              "id": "ptr",
              "type": "pointer",
              "events": "clip1"
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        assert!(scene.unknown_fields.is_empty(), "{:?}", scene.unknown_fields);
        let rep = check_scene(&scene);
        assert!(rep.ok, "{:?}", rep.diagnostics);
        assert!(
            !rep.diagnostics.iter().any(|d| d.code == "tiny_text"),
            "window_frame 1080p title must not trigger tiny_text: {:?}",
            rep.diagnostics
        );

        let resolved = resolve_scene(&scene).unwrap();
        let cam = resolved.camera.as_ref().unwrap();
        let zoom = cam.zoom.as_ref().unwrap();
        assert!(
            (zoom.eval(0.5) - 1.2).abs() < 1e-4,
            "camera zoom drifted prematurely at t=0.5: {}",
            zoom.eval(0.5)
        );
        let pan = cam.pan.as_ref().unwrap();
        let p0 = pan.eval(0.0);
        let p_mid = pan.eval(0.5);
        assert!(
            (p_mid[0] - p0[0]).abs() < 0.05 && (p_mid[1] - p0[1]).abs() < 0.05,
            "camera pan drifted prematurely while cursor was still: p0={p0:?} p_mid={p_mid:?}"
        );
    }

    #[test]
    fn visual_geometry_detectors_catch_overflows_overlaps_and_camera_crops() {
        let raw = r##"{
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.0, "background": "#0B0E14" },
          "shots": [
            {
              "id": "s1",
              "duration": 3.0,
              "camera": { "zoom": 2.0 },
              "nodes": [
                {
                  "id": "cropped_txt",
                  "type": "text",
                  "text": "Far corner headline",
                  "size": 48,
                  "color": "#FFFFFF",
                  "out": 2.65,
                  "box": { "x": 40, "y": 40, "width": 500 }
                },
                {
                  "id": "tall_overflow",
                  "type": "text",
                  "text": "One two three four five six seven eight nine ten",
                  "size": 44,
                  "color": "#FFFFFF",
                  "box": { "x": 700, "y": 400, "width": 260, "height": 40 }
                },
                {
                  "id": "ov_a",
                  "type": "text",
                  "text": "Collision Alpha",
                  "size": 48,
                  "color": "#FFFFFF",
                  "box": { "x": 700, "y": 500, "width": 400 }
                },
                {
                  "id": "ov_b",
                  "type": "text",
                  "text": "Collision Beta",
                  "size": 48,
                  "color": "#FFFFFF",
                  "box": { "x": 710, "y": 505, "width": 400 }
                },
                {
                  "id": "small_box",
                  "type": "group",
                  "fill": "#1F2937",
                  "box": { "x": 1200, "y": 500, "width": 120, "height": 60 },
                  "children": [
                    {
                      "id": "wide_child",
                      "type": "text",
                      "text": "Way too wide for its card",
                      "size": 32,
                      "color": "#FFFFFF",
                      "box": { "x": 0, "y": 10, "width": 500 }
                    }
                  ]
                }
              ]
            },
            {
              "id": "s2",
              "duration": 3.0,
              "transition": { "kind": "push", "duration": 0.5 },
              "nodes": [
                {
                  "id": "win",
                  "type": "window_frame",
                  "title": "app.example.com",
                  "box": { "x": 100, "y": 40, "width": 1720, "height": 980 },
                  "children": []
                }
              ]
            }
          ],
          "hud": [
            {
              "id": "pill_bg",
              "type": "rect",
              "in": 3.0,
              "out": 6.0,
              "fill": "#0D0814EE",
              "radius": 50,
              "box": { "x": 660, "y": 24, "width": 600, "height": 96 }
            },
            {
              "id": "pill_txt",
              "type": "text",
              "in": 3.0,
              "out": 6.0,
              "text": "Know your matchups. Fix your entire team fast.",
              "font": "ultrafast:sans",
              "size": 52,
              "weight": 800,
              "align": "center",
              "color": "#FFFFFF",
              "box": { "x": 0, "y": 44, "width": 1920 }
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let rep = check_scene(&scene);
        let codes: Vec<&str> = rep.diagnostics.iter().map(|d| d.code.as_str()).collect();
        for expected in [
            "text_overflows_backdrop",
            "hud_overlaps_content",
            "text_overlap",
            "text_height_overflow",
            "child_overflows_container",
            "camera_crops_text",
            "early_exit_before_transition",
        ] {
            assert!(
                codes.contains(&expected),
                "expected diagnostic `{expected}`, got {codes:?}"
            );
        }
    }

    #[test]
    fn pointer_and_follow_respect_video_trim_in_and_speed() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 4.0 },
          "events": {
            "clip": {
              "video": "demo.mp4",
              "viewport": [1280, 720],
              "waypoints": [
                { "t": 0.0, "pos": [100, 100] },
                { "t": 1.0, "pos": [500, 300] },
                { "t": 3.0, "pos": [900, 500] }
              ],
              "clicks": [
                { "t": 0.5, "pos": [300, 200] },
                { "t": 2.0, "pos": [700, 400] }
              ],
              "drags": [
                { "from_t": 1.1, "to_t": 1.5, "from": [500, 300], "to": [640, 350] },
                { "from": 2.4, "to": 2.8 }
              ],
              "keys": [
                { "t": 0.4, "key": "x" },
                { "t": 2.2, "key": "a" }
              ]
            }
          },
          "nodes": [
            { "id": "vid", "type": "video", "src": "demo.mp4", "trim_in": 1.0, "speed": 2.0, "box": { "x": 0, "y": 0, "width": 1280, "height": 720 } },
            { "id": "ptr", "type": "pointer", "events": "clip", "click_sfx": "click_soft", "key_sfx": "key_tap" }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        assert_eq!(resolved.click_times, vec![0.5]);
        let clicks: Vec<&crate::scene::ResolvedAudioTrack> = resolved
            .audio
            .iter()
            .filter(|a| a.src == "sfx:click_soft")
            .collect();
        assert_eq!(clicks.len(), 1);
        assert!((clicks[0].time_in - (0.5 - 0.015)).abs() < 0.01, "got {}", clicks[0].time_in);
        let keys: Vec<&crate::scene::ResolvedAudioTrack> = resolved
            .audio
            .iter()
            .filter(|a| a.src == "sfx:key_tap")
            .collect();
        assert_eq!(keys.len(), 1);
        assert!((keys[0].time_in - (0.6 - 0.01)).abs() < 0.01, "got {}", keys[0].time_in);
    }

    #[test]
    fn schema_topics_stay_compact_and_cover_nodes_and_capture() {
        let index = scene_schema_topic(None).unwrap();
        let index_json = serde_json::to_string(&index).unwrap();
        assert!(
            index_json.len() < 4096,
            "default schema index should stay compact (<4KB), got {} bytes",
            index_json.len()
        );
        assert_eq!(index["topic"], "index");
        let node_types = index["node_types"].as_array().unwrap();
        for expected in ["text", "group", "video", "pointer", "window_frame", "captions", "gpu"] {
            assert!(
                node_types.iter().any(|v| v.as_str() == Some(expected)),
                "missing node type `{expected}` in schema index: {node_types:?}"
            );
        }

        for topic in ["scene", "shots", "camera", "audio", "effects", "nodes", "capture", "sfx"] {
            let val = scene_schema_topic(Some(topic)).unwrap();
            let s = serde_json::to_string(&val).unwrap();
            assert!(
                s.len() < 16384,
                "schema topic `{topic}` should stay compact, got {} bytes",
                s.len()
            );
        }

        let ptr = scene_schema_topic(Some("pointer")).unwrap();
        assert_eq!(ptr["topic"], "node:pointer");
        let ptr_s = serde_json::to_string(&ptr).unwrap();
        assert!(ptr_s.contains("click_sfx"));
        assert!(ptr_s.contains("events"));

        let wf = scene_schema_topic(Some("node:window_frame")).unwrap();
        assert_eq!(wf["topic"], "node:window_frame");

        let all = scene_schema_topic(Some("all")).unwrap();
        assert!(all["definitions"].is_object());
        assert!(all["x-capture-spec"].is_object());

        assert!(scene_schema_topic(Some("does_not_exist")).is_err());
    }

    #[test]
    fn shot_nodes_without_explicit_out_hold_through_outgoing_transition() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 6.0 },
          "shots": [
            {
              "id": "s1",
              "duration": 3.0,
              "nodes": [
                { "id": "t_auto", "type": "text", "text": "Hold", "in": 0.4, "size": 48, "box": { "x": 100, "y": 100 } },
                { "id": "t_explicit", "type": "text", "text": "Early", "in": 0.4, "out": 2.0, "size": 48, "box": { "x": 100, "y": 200 } }
              ]
            },
            {
              "id": "s2",
              "duration": 3.0,
              "transition": { "kind": "push", "duration": 0.5 },
              "nodes": [
                { "id": "t2", "type": "text", "text": "Next", "in": 0.2, "size": 48, "box": { "x": 100, "y": 100 } }
              ]
            }
          ]
        }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let s1 = &resolved.shots[0];
        let t_auto = s1.nodes.iter().find(|n| n.id == "t_auto").unwrap();
        let t_explicit = s1.nodes.iter().find(|n| n.id == "t_explicit").unwrap();
        assert!((t_auto.time_out - 3.5).abs() < 1e-6, "got {}", t_auto.time_out);
        assert!((t_explicit.time_out - 2.0).abs() < 1e-6, "got {}", t_explicit.time_out);
        let s2 = &resolved.shots[1];
        let t2 = s2.nodes.iter().find(|n| n.id == "t2").unwrap();
        assert!((t2.time_out - 3.0).abs() < 1e-6, "got {}", t2.time_out);
    }

    fn wav_stereo_samples(wav: &[u8]) -> (u16, u32, Vec<f32>, Vec<f32>) {
        assert!(wav.len() > 44);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let channels = u16::from_le_bytes([wav[22], wav[23]]);
        let sample_rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        let mut left = Vec::new();
        let mut right = Vec::new();
        let data = &wav[44..];
        if channels == 2 {
            for frame in data.chunks_exact(4) {
                let l = i16::from_le_bytes([frame[0], frame[1]]) as f32 / 32768.0;
                let r = i16::from_le_bytes([frame[2], frame[3]]) as f32 / 32768.0;
                left.push(l);
                right.push(r);
            }
        }
        (channels, sample_rate, left, right)
    }

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len() as f32).sqrt()
    }

    #[test]
    fn sfx_engine_all_presets_are_distinct_stereo_and_sculptable() {
        let info = sfx_catalog_info();
        assert!(info.len() >= 160, "expected >= 160 presets, got {}", info.len());
        let categories: std::collections::HashSet<&str> =
            info.iter().map(|i| i.category).collect();
        assert_eq!(categories.len(), 7);

        for entry in &info {
            assert!(entry.duration_s > 0.0, "zero duration for {}", entry.name);
            assert!(
                entry.peak_s >= 0.0 && entry.peak_s <= entry.duration_s + 1e-3,
                "invalid peak for {}: {} vs {}",
                entry.name,
                entry.peak_s,
                entry.duration_s
            );
            let wav = synthesize_sfx_wav(entry.name).expect(entry.name);
            let (ch, sr, l, r) = wav_stereo_samples(&wav);
            assert_eq!(ch, 2, "expected stereo for {}", entry.name);
            assert_eq!(sr, 48_000);
            let rms_l = rms(&l);
            let rms_r = rms(&r);
            assert!(rms_l > 0.003 || rms_r > 0.003, "too quiet preset {}", entry.name);
            let max_allowed_rms = if entry.atmosphere { 0.14 } else { 0.30 };
            assert!(
                rms_l <= max_allowed_rms && rms_r <= max_allowed_rms,
                "excessive RMS for {}: L={rms_l:.3} R={rms_r:.3}",
                entry.name
            );
            let mean_l = l.iter().map(|v| *v as f64).sum::<f64>() / l.len().max(1) as f64;
            let mean_r = r.iter().map(|v| *v as f64).sum::<f64>() / r.len().max(1) as f64;
            assert!(
                mean_l.abs() < 0.002 && mean_r.abs() < 0.002,
                "DC offset on {}: L={mean_l:.5} R={mean_r:.5}",
                entry.name
            );
            let peak = l
                .iter()
                .chain(r.iter())
                .map(|v| v.abs() as f64)
                .fold(0.0_f64, f64::max);
            assert!(peak <= 0.97, "hard clipping on {}: peak={peak:.4}", entry.name);
            assert!(
                l[0].abs() < 0.01 && r[0].abs() < 0.01,
                "start click on {}: ({}, {})",
                entry.name,
                l[0],
                r[0]
            );
            let last = l.len() - 1;
            assert!(
                l[last].abs() < 0.01 && r[last].abs() < 0.01,
                "end click on {}: ({}, {})",
                entry.name,
                l[last],
                r[last]
            );
        }

        let boom = synthesize_sfx_wav("boom").unwrap();
        let sub_hit = synthesize_sfx_wav("sub_hit").unwrap();
        assert_ne!(boom, sub_hit);

        let left_wav = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("wood_tap".to_string()),
            pan: Some(-1.0),
            seed: Some(7),
            ..Default::default()
        })
        .unwrap();
        let (_, _, ll, lr) = wav_stereo_samples(&left_wav);
        assert!(rms(&ll) > rms(&lr) * 3.0);

        let right_wav = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("wood_tap".to_string()),
            pan: Some(1.0),
            seed: Some(7),
            ..Default::default()
        })
        .unwrap();
        let (_, _, rl, rr) = wav_stereo_samples(&right_wav);
        assert!(rms(&rr) > rms(&rl) * 3.0);

        let sweep_wav = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("whoosh_soft".to_string()),
            pan: Some(-1.0),
            pan_to: Some(1.0),
            duration: Some(0.6),
            seed: Some(11),
            ..Default::default()
        })
        .unwrap();
        let (_, _, sl, sr_s) = wav_stereo_samples(&sweep_wav);
        let mid = sl.len() / 2;
        assert!(rms(&sl[..mid]) > rms(&sr_s[..mid]));
        assert!(rms(&sr_s[mid..]) > rms(&sl[mid..]));

        let dry = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("wood_tap".to_string()),
            seed: Some(3),
            ..Default::default()
        })
        .unwrap();
        let wet = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("wood_tap".to_string()),
            space: Some(0.75),
            seed: Some(3),
            ..Default::default()
        })
        .unwrap();
        assert!(wet.len() > dry.len());

        let glass = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("wood_tap".to_string()),
            material: Some("glass".to_string()),
            seed: Some(3),
            ..Default::default()
        })
        .unwrap();
        assert_ne!(dry, glass);

        let chord_wav = synthesize_sfx_params_wav(&SfxParams {
            preset: Some("pluck".to_string()),
            chord: vec!["C4".to_string(), "E4".to_string(), "G4".to_string()],
            strum: Some(0.05),
            space: Some(0.3),
            seed: Some(5),
            ..Default::default()
        })
        .unwrap();
        let (_, _, cl, cr) = wav_stereo_samples(&chord_wav);
        assert!(rms(&cl) > 1e-3 && rms(&cr) > 1e-3);

        let fm_wav = synthesize_sfx_params_wav(&SfxParams {
            synth: Some(SynthSpec {
                wave: "fm".to_string(),
                note: Some("D4".to_string()),
                note_to: Some("A4".to_string()),
                mod_ratio: Some(2.5),
                mod_index: Some(4.0),
                filter: Some("lowpass".to_string()),
                cutoff: Some(3200.0),
                cutoff_to: Some(900.0),
                q: Some(1.6),
                attack: Some(0.01),
                decay: Some(0.18),
                sustain: Some(0.25),
                release: Some(0.22),
                duration: Some(0.45),
                ..Default::default()
            }),
            space: Some(0.25),
            ..Default::default()
        })
        .unwrap();
        let (_, _, fl, fr) = wav_stereo_samples(&fm_wav);
        assert!(rms(&fl) > 1e-3 && rms(&fr) > 1e-3);

        let layered = synthesize_sfx_params_wav(&SfxParams {
            layers: vec![
                SfxParams {
                    preset: Some("wood_tap".to_string()),
                    delay: Some(0.0),
                    pan: Some(-0.2),
                    ..Default::default()
                },
                SfxParams {
                    preset: Some("sub_hit".to_string()),
                    delay: Some(0.015),
                    gain: Some(0.6),
                    brightness: Some(0.15),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .unwrap();
        let (_, _, lyl, lyr) = wav_stereo_samples(&layered);
        assert!(rms(&lyl) > 1e-3 && rms(&lyr) > 1e-3);
    }

    #[test]
    fn sfx_presets_all_pairs_are_acoustically_distinct() {
        let analyzer = crate::sfx::similarity::Analyzer::new();
        let catalog = sfx_catalog_info();
        let mut feats = Vec::with_capacity(catalog.len());
        for entry in &catalog {
            let params = SfxParams {
                preset: Some(entry.name.to_string()),
                ..Default::default()
            };
            let stereo = render_sfx_stereo(&params).expect(entry.name);
            feats.push((entry.name, analyzer.extract_stereo(&stereo)));
        }

        let mut violations = Vec::new();
        for i in 0..feats.len() {
            for j in (i + 1)..feats.len() {
                let d = crate::sfx::similarity::feature_distance(&feats[i].1, &feats[j].1);
                if d.total < crate::sfx::similarity::SIMILARITY_THRESHOLD {
                    violations.push((d.total, feats[i].0, feats[j].0, d));
                }
            }
        }
        violations.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !violations.is_empty() {
            let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
            for &(_, a, b, _) in &violations {
                *counts.entry(a).or_insert(0) += 1;
                *counts.entry(b).or_insert(0) += 1;
            }
            let mut hubs: Vec<(&str, usize)> = counts.into_iter().collect();
            hubs.sort_by(|a, b| b.1.cmp(&a.1));
            let mut msg = format!(
                "{} preset pairs below similarity threshold {:.2}:\nTop hubs: {:?}\n",
                violations.len(),
                crate::sfx::similarity::SIMILARITY_THRESHOLD,
                &hubs[..hubs.len().min(25)]
            );
            for (tot, a, b, d) in violations.iter().take(45) {
                msg.push_str(&format!(
                    "  {tot:.3}  {a:18} / {b:18} (spec={:.1}dB env={:.2} move={:.2} flat={:.2})\n",
                    d.spec_db, d.env, d.movement, d.flatness
                ));
            }
            panic!("{msg}");
        }
    }

    #[test]
    fn sfx_per_video_variation_stability_pinning_and_tuning() {
        let scene_a_raw = r##"{
          "meta": { "treatment": { "subject": "coffee roaster telemetry", "sound": "warm ceramics" } },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 5.0, "background": "#111111" },
          "nodes": [
            { "id": "roast_title", "type": "text", "text": "Batch 42", "color": "#ffffff", "size": 72, "box": { "x": 100, "y": 100 } }
          ],
          "audio": [
            { "id": "c1", "sfx": "click_soft", "in": 0.4 },
            { "id": "c2", "sfx": "click_soft", "in": 0.9 },
            { "id": "w1", "sfx": "whoosh_soft", "in": 1.5 },
            { "id": "p1", "sfx": "chime", "note": "A4", "in": 2.2 },
            { "id": "locked_seed", "sfx": "wood_tap", "seed": 99, "in": 3.0 },
            { "id": "locked_vary", "sfx": "wood_tap", "vary": 0.0, "in": 3.5 }
          ]
        }"##;
        let scene_a_edited_raw = r##"{
          "meta": { "treatment": { "subject": "coffee roaster telemetry", "sound": "warm ceramics" } },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 6.5, "background": "#223344" },
          "nodes": [
            { "id": "roast_title", "type": "text", "text": "Batch 99 revised copy", "color": "#ffaa00", "size": 84, "box": { "x": 140, "y": 120 } }
          ],
          "audio": [
            { "id": "c1", "sfx": "click_soft", "in": 0.6 },
            { "id": "c2", "sfx": "click_soft", "in": 1.1 },
            { "id": "w1", "sfx": "whoosh_soft", "in": 1.8 },
            { "id": "p1", "sfx": "chime", "note": "A4", "in": 2.4 },
            { "id": "locked_seed", "sfx": "wood_tap", "seed": 99, "in": 3.2 },
            { "id": "locked_vary", "sfx": "wood_tap", "vary": 0.0, "in": 3.7 },
            { "id": "extra_cue", "sfx": "page_turn", "in": 4.2 }
          ]
        }"##;
        let scene_b_raw = r##"{
          "meta": { "treatment": { "subject": "satellite orbital tracker", "sound": "crisp telemetry" } },
          "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 5.0, "background": "#05070a" },
          "nodes": [
            { "id": "orbit_hud", "type": "rect", "fill": "#1e293b", "box": { "x": 100, "y": 100, "width": 400, "height": 200 } },
            { "id": "orbit_title", "type": "text", "text": "LEO Pass", "color": "#ffffff", "size": 72, "box": { "x": 120, "y": 140 } }
          ],
          "audio": [
            { "id": "c1", "sfx": "click_soft", "in": 0.4 },
            { "id": "c2", "sfx": "click_soft", "in": 0.9 },
            { "id": "w1", "sfx": "whoosh_soft", "in": 1.5 },
            { "id": "p1", "sfx": "chime", "note": "A4", "in": 2.2 },
            { "id": "locked_seed", "sfx": "wood_tap", "seed": 99, "in": 3.0 },
            { "id": "locked_vary", "sfx": "wood_tap", "vary": 0.0, "in": 3.5 }
          ]
        }"##;

        let res_a1 = resolve_scene(&parse_scene(scene_a_raw).unwrap()).unwrap();
        let res_a2 = resolve_scene(&parse_scene(scene_a_raw).unwrap()).unwrap();
        let res_a_edit = resolve_scene(&parse_scene(scene_a_edited_raw).unwrap()).unwrap();
        let res_b = resolve_scene(&parse_scene(scene_b_raw).unwrap()).unwrap();

        let wav_of = |res: &ResolvedScene, id: &str| {
            let tr = res.audio.iter().find(|a| a.id == id).unwrap();
            synthesize_sfx_params_wav(tr.sfx_params.as_ref().unwrap()).unwrap()
        };

        for id in ["c1", "c2", "w1", "p1", "locked_seed", "locked_vary"] {
            assert_eq!(wav_of(&res_a1, id), wav_of(&res_a2, id), "non-deterministic for {id}");
            assert_eq!(wav_of(&res_a1, id), wav_of(&res_a_edit, id), "small edit changed {id}");
        }

        assert_ne!(wav_of(&res_a1, "c1"), wav_of(&res_b, "c1"));
        assert_ne!(wav_of(&res_a1, "w1"), wav_of(&res_b, "w1"));
        assert_ne!(wav_of(&res_a1, "c1"), wav_of(&res_a1, "c2"));
        assert_eq!(wav_of(&res_a1, "locked_seed"), wav_of(&res_b, "locked_seed"));
        assert_eq!(wav_of(&res_a1, "locked_vary"), wav_of(&res_b, "locked_vary"));

        let p_a = res_a1.audio.iter().find(|a| a.id == "p1").unwrap().sfx_params.as_ref().unwrap();
        let p_b = res_b.audio.iter().find(|a| a.id == "p1").unwrap().sfx_params.as_ref().unwrap();
        assert_eq!(p_a.pitch, None);
        assert_eq!(p_b.pitch, None);
        assert_ne!(wav_of(&res_a1, "p1"), wav_of(&res_b, "p1"));

        let peak_hz = |wav: &[u8]| -> f64 {
            let (_, _, l, r) = wav_stereo_samples(wav);
            let n = l.len().min(r.len()).min(16384);
            let mut best_f = 0.0;
            let mut best_mag = -1.0;
            for hz in 400..=480 {
                let f = hz as f64;
                let mut re = 0.0;
                let mut im = 0.0;
                for i in 0..n {
                    let s = 0.5 * (l[i] as f64 + r[i] as f64);
                    let ang = 2.0 * std::f64::consts::PI * f * (i as f64) / 48_000.0;
                    re += s * ang.cos();
                    im -= s * ang.sin();
                }
                let mag = re * re + im * im;
                if mag > best_mag {
                    best_mag = mag;
                    best_f = f;
                }
            }
            best_f
        };
        let fa = peak_hz(&wav_of(&res_a1, "p1"));
        let fb = peak_hz(&wav_of(&res_b, "p1"));
        assert!((fa - 440.0).abs() <= 4.0, "scene A pitched cue drifted to {fa} Hz");
        assert!((fb - 440.0).abs() <= 4.0, "scene B pitched cue drifted to {fb} Hz");

        let c1_p = res_a1.audio.iter().find(|a| a.id == "c1").unwrap().sfx_params.as_ref().unwrap();
        let c2_p = res_a1.audio.iter().find(|a| a.id == "c2").unwrap().sfx_params.as_ref().unwrap();
        assert_ne!(c1_p.seed, c2_p.seed);
        assert!(c2_p.vary.unwrap_or(0.0) >= 0.40);
        let analyzer = crate::sfx::similarity::Analyzer::new();
        let f_c1 = analyzer.extract_stereo(&render_sfx_stereo(c1_p).unwrap());
        let f_c2 = analyzer.extract_stereo(&render_sfx_stereo(c2_p).unwrap());
        let d_rep = crate::sfx::similarity::feature_distance(&f_c1, &f_c2);
        assert!(
            d_rep.total > 0.08 && d_rep.total < 0.75,
            "repeated hit distance should be audible yet cohesive: {:.3}",
            d_rep.total
        );

        let pinned_a = scene_a_raw.replacen("{", r#"{ "sound_seed": "brand-series-1","#, 1);
        let pinned_b = scene_b_raw.replacen("{", r#"{ "sound_seed": "brand-series-1","#, 1);
        let rp_a = resolve_scene(&parse_scene(&pinned_a).unwrap()).unwrap();
        let rp_b = resolve_scene(&parse_scene(&pinned_b).unwrap()).unwrap();
        assert_eq!(wav_of(&rp_a, "c1"), wav_of(&rp_b, "c1"));
        assert_eq!(wav_of(&rp_a, "w1"), wav_of(&rp_b, "w1"));
    }

    #[test]
    fn audio_peak_at_atmosphere_auto_duration_auto_vary_and_s3_slop() {
        let raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 5.0 },
          "markers": { "climax": 2.5 },
          "nodes": [
            { "id": "t", "type": "text", "text": "Craft", "size": 72, "box": { "x": 120, "y": 240 } }
          ],
          "audio": [
            { "id": "bed", "sfx": "ocean", "in": 0.4, "out": 4.4, "gain_db": -16, "bus": "sfx" },
            { "id": "swell", "sfx": "reverse_swell", "peak_at": "@climax", "duration": 1.2, "bus": "sfx" },
            { "id": "tap1", "sfx": "wood_tap", "in": 0.8, "bus": "sfx" },
            { "id": "tap2", "sfx": "wood_tap", "in": 1.2, "bus": "sfx" },
            { "id": "tap_locked1", "sfx": "ceramic_tap", "in": 1.6, "vary": 0.0, "bus": "sfx" },
            { "id": "tap_locked2", "sfx": "ceramic_tap", "in": 1.9, "vary": 0.0, "bus": "sfx" }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let resolved = resolve_scene(&scene).unwrap();
        let check = check_scene(&scene);
        assert!(check.ok, "unexpected errors: {:?}", check.diagnostics);

        let bed = resolved.audio.iter().find(|a| a.id == "bed").unwrap();
        let bed_dur = bed.sfx_params.as_ref().unwrap().duration.unwrap();
        assert!((bed_dur - 4.0).abs() < 1e-3, "got {bed_dur}");

        let swell = resolved.audio.iter().find(|a| a.id == "swell").unwrap();
        let (_, peak_s) = sfx_params_duration_and_peak(swell.sfx_params.as_ref().unwrap());
        assert!(
            (swell.time_in + peak_s - 2.5).abs() < 0.02,
            "expected peak at 2.5, got {}",
            swell.time_in + peak_s
        );

        let tap1 = resolved.audio.iter().find(|a| a.id == "tap1").unwrap();
        let tap2 = resolved.audio.iter().find(|a| a.id == "tap2").unwrap();
        assert_ne!(
            sfx_params_slug(tap1.sfx_params.as_ref().unwrap()),
            sfx_params_slug(tap2.sfx_params.as_ref().unwrap())
        );

        let lock1 = resolved.audio.iter().find(|a| a.id == "tap_locked1").unwrap();
        let lock2 = resolved.audio.iter().find(|a| a.id == "tap_locked2").unwrap();
        assert_eq!(
            sfx_params_slug(lock1.sfx_params.as_ref().unwrap()),
            sfx_params_slug(lock2.sfx_params.as_ref().unwrap())
        );

        let clean_slop = analyze_slop(&resolved);
        assert!(
            !clean_slop.findings.iter().any(|s| s.code == "S3"),
            "material foley should not trigger S3: {:?}",
            clean_slop.findings
        );

        let cliche_raw = r##"{
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 4.0 },
          "nodes": [
            { "id": "t", "type": "text", "text": "Launch", "size": 72, "box": { "x": 120, "y": 240 } }
          ],
          "audio": [
            { "id": "a1", "sfx": "riser", "in": 0.5, "bus": "sfx" },
            { "id": "a2", "sfx": "boom", "in": 1.6, "bus": "sfx" },
            { "id": "a3", "sfx": "chime", "in": 2.4, "bus": "sfx" }
          ]
        }"##;
        let cliche_resolved = resolve_scene(&parse_scene(cliche_raw).unwrap()).unwrap();
        let cliche_slop = analyze_slop(&cliche_resolved);
        assert!(
            cliche_slop.findings.iter().any(|s| s.code == "S3"),
            "default riser+boom+chime kit must trigger S3"
        );
    }

    #[test]
    fn unlocked_visual_freedom_parses_validates_and_resolves_cleanly() {
        let raw = r##"{
          "meta": {
            "treatment": {
              "subject": "Studio kinetic craft",
              "tension": "Static -> alive",
              "verb": "Star morphs to ribbon",
              "arc": "2 | 9 | 2",
              "staging": "clean negative space",
              "material": "warm paper + ink",
              "sound": "wood taps over quiet room tone",
              "risk": "textured morphing star over italic outline type"
            }
          },
          "canvas": { "width": 1280, "height": 720, "fps": 60, "duration": 3.0, "background": "#F4F0E8" },
          "markers": { "mid": 1.5 },
          "nodes": [
            {
              "id": "star_morph",
              "type": "path",
              "kind": "star",
              "sides": 5,
              "radius": 110,
              "inner_radius": 52,
              "to": "M 0 -100 C 80 -100 100 -40 100 0 C 100 80 40 100 0 100 C -80 100 -100 40 -100 0 C -100 -80 -40 -100 0 -100 Z",
              "morph": [{ "t": 0.0, "v": 0.0 }, { "t": 1.5, "v": 1.0, "ease": "snappy" }],
              "fill": {
                "kind": "linear",
                "angle": 45,
                "space": "linear",
                "steps": 6,
                "stops": [{ "at": 0.0, "color": "#1F3A52" }, { "at": 1.0, "color": "#C9522B" }]
              },
              "stroke": { "color": "#141414", "width": 4 },
              "dash": [14, 8],
              "dash_offset": [{ "t": 0.0, "v": 0.0 }, { "t": 2.0, "v": 60.0 }],
              "rough": [2.0, 12.0],
              "boil": 6,
              "texture": "hatch",
              "texture_amount": 0.4,
              "texture_scale": 8,
              "blend": "color_dodge",
              "box": { "x": 140, "y": 120, "width": 260, "height": 260 },
              "effects": [
                { "type": "stroke_outline", "width": 3, "color": "#141414" },
                { "type": "repeater", "count": 3, "dx": 28, "dy": 10, "fade": 0.8 },
                { "type": "tint", "dark": "#141414", "light": "#C9522B" },
                { "type": "levels", "gamma": 1.05 },
                { "type": "wave", "amplitude": 4, "wavelength": 90 },
                { "type": "twirl", "angle": 30, "radius": 180 },
                { "type": "dot_matrix", "cell": 8 },
                { "type": "light_leak", "intensity": 0.2, "speed": 1.2 },
                { "type": "lens_flare", "x": 0.3, "y": 0.3, "intensity": 0.2 },
                { "type": "grade", "look": 1, "amount": 0.5 },
                { "type": "chroma_key", "color": "#00FF00", "tolerance": 0.2 },
                { "type": "invert", "amount": 0.0 },
                { "type": "threshold", "level": 0.5, "softness": 0.1 }
              ]
            },
            {
              "id": "headline",
              "type": "text",
              "text": "Kinetic *Freedom*",
              "font": "ultrafast:display",
              "style": "italic",
              "size": 76,
              "color": "#141414",
              "stroke": { "color": "#C9522B", "width": 2.0 },
              "features": "liga,kern",
              "axes": { "wght": [{ "t": 0.0, "v": 400.0 }, { "t": 1.5, "v": 800.0 }] },
              "em_draw": [{ "t": 0.5, "v": 0.0 }, { "t": 1.4, "v": 1.0 }],
              "em_underline": 4.0,
              "em_underline_color": "#C9522B",
              "glyphs": { "scale": 0.7, "offset": [0, 16], "stagger": 0.03 },
              "blend": "luminosity",
              "box": { "x": 460, "y": 160, "width": 700, "height": 140 }
            },
            {
              "id": "frame",
              "type": "window_frame",
              "chrome": "macos_mono",
              "title": "studio.kino",
              "title_font": "ultrafast:mono",
              "separator_color": "#D4CFC4",
              "dot_colors": ["#444444", "#777777", "#AAAAAA"],
              "box": { "x": 460, "y": 330, "width": 520, "height": 300 },
              "children": [
                {
                  "id": "anim_badge",
                  "type": "lottie",
                  "src": "assets/badge.json",
                  "loop": true,
                  "box": { "x": 20, "y": 20, "width": 120, "height": 120 }
                }
              ]
            },
            {
              "id": "cursor",
              "type": "pointer",
              "style": "hand",
              "size": 30,
              "fill": "#141414",
              "stroke": "#F4F0E8",
              "shadow": false,
              "click_ring_color": "#C9522B",
              "click_ring_radius": 38,
              "click_sfx": { "preset": "wood_tap", "pitch": 3.0, "space": 0.2 },
              "position": [{ "t": 0.0, "v": [520.0, 420.0] }, { "t": 1.0, "v": [640.0, 480.0] }],
              "clicks": [{ "t": 1.0 }]
            }
          ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        assert!(
            scene.unknown_fields.is_empty(),
            "unexpected unknown fields: {:?}",
            scene.unknown_fields
        );
        let resolved = resolve_scene(&scene).unwrap();
        assert_eq!(
            resolved
                .meta
                .as_ref()
                .and_then(|m| m.treatment.as_ref())
                .and_then(|t| t.sound.as_deref()),
            Some("wood taps over quiet room tone")
        );
        assert!(resolved.audio.iter().any(|a| a.sfx_params.is_some()));
    }

    fn parse_error(node: &str) -> String {
        parse_scene(&format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 2 }}, "nodes": [{node}] }}"##
        ))
        .expect_err("scene should be rejected")
        .to_string()
    }

    #[test]
    fn silent_fallback_values_are_rejected_with_a_location() {
        let cases = [
            (r##"{ "type": "text", "text": "a", "font": "ultrafast:monoo" }"##, "/nodes/0/font", "ultrafast:mono"),
            (r##"{ "type": "text", "text": "a", "size": "150px" }"##, "/nodes/0/size", "150"),
            (r##"{ "type": "text", "text": "a", "color": "greenish" }"##, "/nodes/0/color", "#rrggbb"),
            (r##"{ "type": "pointer", "style": "laser" }"##, "/nodes/0/style", "arrow, dot"),
            (r##"{ "type": "window_frame", "chrome": "windows95" }"##, "/nodes/0/chrome", "windows"),
            (r##"{ "type": "captions", "words": "0 1 hi", "style": "karaokee" }"##, "/nodes/0/style", "karaoke"),
        ];
        for (node, pointer, hint) in cases {
            let msg = parse_error(node);
            assert!(msg.contains(pointer) && msg.contains(hint), "{node}: {msg}");
        }
    }

    fn check_codes(raw: &str) -> Vec<String> {
        check_scene(&parse_scene(raw).unwrap())
            .diagnostics
            .into_iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn ease_on_the_last_key_warns_only_when_it_is_lost() {
        let scene = |first: &str, last: &str| {
            format!(
                r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 2 }}, "nodes": [
                {{ "type": "rect", "fill": "#ffffff", "box": {{ "x": 0, "y": 0, "width": 100, "height": 100 }},
                   "opacity": [{{ "t": 0, "v": 0{first} }}, {{ "t": 1, "v": 1{last} }}] }}] }}"##
            )
        };
        let ease = r#", "ease": "out_cubic""#;
        let has = |raw: String| check_codes(&raw).contains(&"ease_on_last_key".to_string());
        assert!(has(scene("", ease)));
        assert!(!has(scene(ease, "")));
        assert!(!has(scene(ease, ease)));
        assert!(!has(scene("", "")));
    }

    #[test]
    fn captions_over_footage_need_a_background() {
        let scene = |bg: &str| {
            format!(
                r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 2 }}, "nodes": [
                {{ "type": "video", "src": "a.mp4", "box": {{ "width": 1920, "height": 1080 }} }},
                {{ "type": "captions", "words": "0 1 hi"{bg}, "box": {{ "x": 100, "y": 900, "width": 800, "height": 90 }} }}] }}"##
            )
        };
        let code = "caption_over_footage".to_string();
        assert!(check_codes(&scene("")).contains(&code));
        assert!(!check_codes(&scene(r##", "background": "#000000b3""##)).contains(&code));
    }

    #[test]
    fn unknown_events_clip_points_at_the_pointer_node() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 2 },
            "events": { "add": { "waypoints": [], "clicks": [] } },
            "shots": [{ "duration": 2, "camera": { "follow": { "pointer": "cur" } },
                "nodes": [{ "type": "rect" }, { "id": "cur", "type": "pointer", "events": "ad" }] }] }"##;
        let report = check_scene(&parse_scene(raw).unwrap());
        let d = &report.diagnostics[0];
        assert_eq!(d.json_pointer, "/shots/0/nodes/1/events");
        assert!(d.fix_hint.as_deref().unwrap().contains("add"));
    }

    #[test]
    fn guide_scenes_pass_their_own_check() {
        for topic in ["example", "example:demo", "example:captions"] {
            let guide = scene_schema_topic(Some(topic)).unwrap();
            let mut scene = guide["scene"].clone();
            if topic == "example:demo" {
                scene.as_object_mut().unwrap().remove("events_file");
                scene["events"] = serde_json::json!({ "add": { "video": "add.mp4", "viewport": [1280, 720],
                    "waypoints": [{ "t": 0, "pos": [640, 360] }], "clicks": [{ "t": 1, "pos": [640, 360] }] } });
            }
            let parsed = parse_scene(&scene.to_string()).unwrap();
            let report = check_scene(&parsed);
            assert!(report.ok && report.warnings == 0, "{topic}: {:?}", report.diagnostics);
        }
    }

    fn sound_codes(audio: &str, shots: &str) -> Vec<String> {
        let raw = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 4 }}, "audio": [{audio}], "shots": [{shots}] }}"##
        );
        check_codes(&raw)
            .into_iter()
            .filter(|c| c == "basic_sounds" || c.starts_with("repeated_"))
            .collect()
    }

    #[test]
    fn basic_sounds_are_reported_until_one_fits_the_subject() {
        let shots = r#"{ "duration": 2, "nodes": [] },
            { "duration": 2, "nodes": [], "transition": { "kind": "push", "duration": 0.4, "sfx": "whoosh" } }"#;
        let basic = ["basic_sounds"];
        assert_eq!(sound_codes(r#"{ "sfx": "pop", "in": 1 }"#, shots), basic);
        assert_eq!(sound_codes(r#"{ "sfx": "pop", "in": 1 }, { "sfx": "chime", "pan": 0.4, "in": 2 }"#, ""), basic);
        assert_eq!(sound_codes(r#"{ "sfx": "pop", "in": 1 }, { "sfx": "chime", "in": 2 }, { "sfx": "wind", "in": 0, "out": 4 }"#, ""), basic);
        for clean in [
            r#"{ "sfx": "pop", "in": 1 }"#,
            r#"{ "sfx": "pop", "in": 1 }, { "sfx": "chime", "in": 2 }, { "sfx": "wood_tap", "in": 3 }"#,
            r#"{ "sfx": "pop", "pitch": -5, "in": 1 }, { "sfx": "chime", "note": "A4", "in": 2 }"#,
            r#"{ "sfx": "pop", "in": 1 }, { "sfx": "chime", "in": 2 }, { "synth": { "wave": "fm", "note": "A4" }, "in": 3 }"#,
            r#"{ "sfx": "pop", "in": 1 }, { "sfx": "chime", "in": 2 }, { "src": "door.wav", "bus": "sfx", "in": 3 }"#,
        ] {
            assert!(sound_codes(clean, "").is_empty(), "{clean}");
        }
    }

    #[test]
    fn the_same_sound_four_times_is_reported_unless_it_changes() {
        let taps = |extra: [&str; 4]| {
            let cues: Vec<String> = extra
                .iter()
                .enumerate()
                .map(|(i, e)| format!(r#"{{ "sfx": "wood_tap", "in": {i}{e} }}"#))
                .collect();
            sound_codes(&cues.join(", "), "")
        };
        assert_eq!(taps([""; 4]), ["repeated_sound"]);
        assert_eq!(taps(["", r#", "pan": -0.5"#, r#", "pan": 0.5"#, r#", "seed": 3"#]), ["repeated_sound"]);
        assert!(taps(["", r#", "pitch": 2"#, r#", "pitch": 4"#, r#", "pitch": 5"#]).is_empty());
    }

    #[test]
    fn the_same_transition_sound_three_times_is_reported() {
        let cuts = |sounds: [&str; 3]| {
            let shots: Vec<String> = sounds
                .iter()
                .map(|s| format!(r#"{{ "duration": 1, "nodes": [], "transition": {{ "kind": "push", "duration": 0.3, "sfx": "{s}" }} }}"#))
                .collect();
            sound_codes("", &format!(r#"{{ "duration": 1, "nodes": [] }}, {}"#, shots.join(", ")))
        };
        assert_eq!(cuts(["card_slide"; 3]), ["repeated_transition"]);
        assert!(cuts(["card_slide", "page_turn", "card_slide"]).is_empty());
    }

    #[test]
    fn every_common_sound_changes_audibly_between_videos() {
        let analyzer = crate::sfx::similarity::Analyzer::new();
        for name in ["click_soft", "key_tap", "pop", "wood_tap", "whoosh_soft", "btn_pill", "card_slide"] {
            let takes: Vec<_> = (0..8)
                .map(|i| {
                    let raw = format!(
                        r#"{{ "sound_seed": "video {i}", "canvas": {{ "width": 1920, "height": 1080, "duration": 2 }}, "nodes": [], "audio": [{{ "id": "a", "sfx": "{name}", "in": 0.2 }}] }}"#
                    );
                    let scene = resolve_scene(&parse_scene(&raw).unwrap()).unwrap();
                    let params = scene.audio[0].sfx_params.clone().unwrap();
                    analyzer.extract_stereo(&render_sfx_stereo(&params).unwrap())
                })
                .collect();
            let mut distances = Vec::new();
            for i in 0..takes.len() {
                for j in (i + 1)..takes.len() {
                    distances.push(crate::sfx::similarity::feature_distance(&takes[i], &takes[j]).total);
                }
            }
            distances.sort_by(f64::total_cmp);
            let median = distances[distances.len() / 2];
            assert!(median >= 0.25, "{name} barely changes between videos: {median:.3}");
        }
    }

    fn restraint_codes(top: &str, audio: &str) -> Vec<String> {
        let raw = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 10 }}, {top} "nodes": [], "audio": [{audio}] }}"##
        );
        check_codes(&raw)
            .into_iter()
            .filter(|c| c == "naked_sfx_spam" || c == "sparse_loudness_pump")
            .collect()
    }

    fn cues(name: &str, times: &[f64]) -> String {
        times
            .iter()
            .map(|t| format!(r#"{{ "sfx": "{name}", "in": {t}, "pitch": {t} }}"#))
            .collect::<Vec<_>>()
            .join(", ")
    }

    #[test]
    fn many_synthetic_sounds_over_silence_are_reported() {
        let naked = ["naked_sfx_spam"];
        let spread = [0.5, 2.0, 3.5, 5.0, 6.5, 8.0];
        assert_eq!(restraint_codes("", &cues("wood_tap", &spread)), naked);
        assert_eq!(restraint_codes("", &cues("wood_tap", &[1.0, 1.15, 1.3, 1.45])), naked);
        assert_eq!(restraint_codes("", &cues("marimba", &[1.0, 4.0])), naked);
        assert_eq!(restraint_codes("", r#"{ "sfx": "tape_hum", "in": 0, "out": 10 }"#), naked);
        let recorded_effect = format!(r#"{}, {{ "src": "door.wav", "bus": "sfx", "in": 9 }}"#, cues("wood_tap", &spread));
        assert_eq!(restraint_codes("", &recorded_effect), naked);

        let with_music = format!(r#"{}, {{ "src": "music.wav", "bus": "music", "in": 0 }}"#, cues("wood_tap", &spread));
        for clean in [
            String::new(),
            cues("wood_tap", &[1.0, 4.0, 7.0]),
            cues("wood_tap", &[1.0, 1.2, 1.4]),
            cues("chime", &[6.0]),
            with_music,
        ] {
            assert!(restraint_codes("", &clean).is_empty(), "{clean}");
        }
    }

    fn click_demo(mix: &str) -> String {
        let clicks: Vec<String> = (1..=8).map(|i| format!(r#"{{ "t": {i}, "pos": [640, 360] }}"#)).collect();
        format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 10 }}, {mix}
            "events": {{ "add": {{ "video": "add.mp4", "viewport": [1280, 720],
                "waypoints": [{{ "t": 0, "pos": [640, 360] }}], "clicks": [{}] }} }},
            "nodes": [{{ "id": "cur", "type": "pointer", "events": "add", "click_sfx": "wood_tap" }}] }}"##,
            clicks.join(", ")
        )
    }

    #[test]
    fn captured_clicks_are_not_reported_as_too_many_sounds() {
        let scene = resolve_scene(&parse_scene(&click_demo("")).unwrap()).unwrap();
        assert_eq!(scene.audio.iter().filter(|t| t.pointer_event).count(), 8);
        let codes = check_codes(&click_demo(""));
        assert!(!codes.iter().any(|c| c == "naked_sfx_spam" || c == "sparse_loudness_pump"), "{codes:?}");
        assert!(check_codes(&click_demo(r#""mix": { "loudness": -14 },"#)).contains(&"sparse_loudness_pump".to_string()));
    }

    #[test]
    fn a_high_loudness_target_on_a_few_effects_is_reported() {
        let pump = ["sparse_loudness_pump"];
        let two = cues("wood_tap", &[2.0, 6.0]);
        assert_eq!(restraint_codes(r#""mix": { "loudness": -14 },"#, &two), pump);
        assert_eq!(restraint_codes(r#""mix": { "loudness": -16, "true_peak": -1 },"#, &two), pump);
        assert!(restraint_codes(r#""mix": { "loudness": -20 },"#, &two).is_empty());
        assert!(restraint_codes(r#""mix": { "true_peak": -1.5 },"#, &two).is_empty());
        assert!(restraint_codes("", &two).is_empty());
        let with_music = format!(r#"{two}, {{ "src": "music.wav", "bus": "music", "in": 0 }}"#);
        assert!(restraint_codes(r#""mix": { "loudness": -14 },"#, &with_music).is_empty());
        let with_bed = format!(r#"{two}, {{ "sfx": "room_tone", "in": 0, "out": 10 }}"#);
        assert_eq!(restraint_codes(r#""mix": { "loudness": -14 },"#, &with_bed), ["naked_sfx_spam"]);
        let short_bed = format!(r#"{two}, {{ "sfx": "room_tone", "in": 0, "out": 2 }}"#);
        assert_eq!(restraint_codes(r#""mix": { "loudness": -14 },"#, &short_bed), ["naked_sfx_spam", "sparse_loudness_pump"]);
        let long_notes = cues("metal_gong", &[0.5, 2.5, 4.5, 6.5, 8.5]);
        assert_eq!(restraint_codes(r#""mix": { "loudness": -14 },"#, &long_notes), pump);
    }

    #[test]
    fn slop_reports_sound_restraint_once() {
        let raw = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 10 }}, "mix": {{ "loudness": -14 }},
            "nodes": [{{ "id": "t", "type": "text", "text": "Launch", "size": 72, "box": {{ "x": 120, "y": 240 }} }}],
            "audio": [{}] }}"##,
            cues("wood_tap", &[0.5, 2.0, 3.5, 5.0, 6.5, 8.0])
        );
        let scene = parse_scene(&raw).unwrap();
        let slop = analyze_slop(&resolve_scene(&scene).unwrap());
        for code in ["S4", "S5"] {
            assert!(slop.findings.iter().any(|d| d.code == code), "{code}: {:?}", slop.findings);
        }
        let taste: Vec<String> = check_scene_with_options(&scene, true, None).diagnostics.into_iter().map(|d| d.code).collect();
        for code in ["naked_sfx_spam", "sparse_loudness_pump"] {
            assert_eq!(taste.iter().filter(|c| *c == code).count(), 1, "{taste:?}");
        }
        assert!(!taste.iter().any(|c| c == "S4" || c == "S5"), "{taste:?}");

        let silent = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 4 },
            "nodes": [{ "id": "t", "type": "text", "text": "Launch", "size": 72, "box": { "x": 120, "y": 240 } }] }"##;
        let quiet = analyze_slop(&resolve_scene(&parse_scene(silent).unwrap()).unwrap());
        assert!(!quiet.findings.iter().any(|d| d.code.starts_with('S')), "{:?}", quiet.findings);
    }

    #[test]
    fn the_basic_sounds_hint_allows_silence() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 4 }, "nodes": [],
            "audio": [{ "sfx": "pop", "in": 1 }, { "sfx": "chime", "in": 2 }] }"##;
        let report = check_scene(&parse_scene(raw).unwrap());
        let hint = report.diagnostics.iter().find(|d| d.code == "basic_sounds").unwrap().fix_hint.clone().unwrap();
        assert!(hint.contains("silent") && hint.contains("remove"), "{hint}");
    }

    #[test]
    fn spark_gives_sound_rules_only_when_the_brief_has_audio() {
        let sound_ids: Vec<String> = spark_catalog().into_iter().filter(|c| c.axis == "sound").map(|c| c.id).collect();
        assert_eq!(sound_ids, ["S1", "S2", "S3", "S4", "S5", "S6"]);
        let draw = |seed: u64, has_audio: bool, recent: &[&str]| {
            generate_spark_with_options(&SparkOptions {
                seed,
                duration: Some(8.0),
                has_asset: true,
                has_audio,
                max_cost: 6,
                recent_ids: recent.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            })
        };
        let mut with_audio = 0;
        for seed in 0..400 {
            let silent = draw(seed, false, &[]);
            assert!(silent.constraints.iter().all(|c| c.axis != "sound" && c.id != "R4"), "seed {seed}: {:?}", silent.constraints);
            assert!(silent.slots.keys().all(|k| !k.starts_with("sound.")), "seed {seed}: {:?}", silent.slots);
            with_audio += draw(seed, true, &[]).constraints.iter().filter(|c| c.axis == "sound").count();
        }
        assert!(with_audio > 0);

        let all_but_sound: Vec<String> = spark_catalog().into_iter().filter(|c| c.axis != "sound").map(|c| c.id).collect();
        let recent: Vec<&str> = all_but_sound.iter().map(String::as_str).collect();
        for seed in 0..50 {
            assert!(draw(seed, false, &recent).constraints.iter().all(|c| c.axis != "sound"));
        }
    }

    #[test]
    fn spark_sound_rules_ask_for_restraint() {
        let rule = |id: &str| spark_catalog().into_iter().find(|c| c.id == id).unwrap().rule;
        assert!(rule("S2").contains("never add a toy melody"));
        assert!(rule("S6").contains("no harsh saw or square sweeps"));
        for id in ["S1", "S2", "S6"] {
            assert!(rule(id).contains("at most 3"), "{id}");
        }
    }

    #[test]
    fn basic_sounds_are_canonical_presets() {
        for name in crate::sfx::BASIC_SFX {
            assert_eq!(crate::sfx::canonical_sfx_name(name), Some(*name));
        }
    }

    #[test]
    fn example_topic_lists_every_sound_and_guides_avoid_basic_ones() {
        let example = scene_schema_topic(Some("example")).unwrap();
        let listed: usize = example["sounds"]["presets"]
            .as_object()
            .unwrap()
            .values()
            .map(|v| v.as_array().unwrap().len())
            .sum();
        assert_eq!(listed, crate::sfx::sfx_catalog_info().len());

        for topic in ["example", "example:demo", "example:captions"] {
            let scene = scene_schema_topic(Some(topic)).unwrap()["scene"].to_string();
            for name in crate::sfx::BASIC_SFX.iter().chain(&["click", "whoosh"]) {
                assert!(!scene.contains(&format!("\"{name}\"")), "{topic} uses `{name}`");
            }
        }
    }

    #[test]
    fn schema_topics_define_every_type_they_mention() {
        let all = scene_schema().unwrap();
        let defs = all["definitions"].as_object().unwrap();
        for topic in ["text", "group", "pointer", "captions", "window_frame", "path", "video"] {
            let out = scene_schema_topic(Some(topic)).unwrap();
            for label in out["fields"].as_object().unwrap().values() {
                let label = label.as_str().unwrap();
                for name in defs.keys().filter(|d| label.split([' ', '[', ']', ',']).any(|w| w == d.as_str())) {
                    assert!(out["types"].get(name).is_some(), "{topic}: `{name}` is not defined");
                }
            }
        }
        assert!(scene_schema_topic(Some("index")).unwrap()["notation"]["keys"].as_str().unwrap().contains("STARTS"));
    }

    fn pointer_start(nodes: &str) -> [f64; 2] {
        let raw = format!(
            r##"{{ "canvas": {{ "width": 1920, "height": 1080, "duration": 2 }},
            "events": {{ "a": {{ "video": "a.mp4", "viewport": [1280, 720], "boxes": {{ "btn": [640, 360, 100, 40] }},
                "waypoints": [{{ "t": 0, "pos": [640, 360] }}], "clicks": [] }} }},
            "camera": {{ "frame": [{{ "t": 0, "target": "btn", "padding": 200 }}] }}, "nodes": [{nodes}] }}"##
        );
        let scene = resolve_scene(&parse_scene(&raw).unwrap()).unwrap();
        let pan = scene.camera.as_ref().unwrap().pan.as_ref().unwrap().eval(0.0);
        assert!((pan[0] - 50.0).abs() < 0.5 && (pan[1] - 20.0).abs() < 0.5, "target ignores the window: {pan:?}");
        fn find(nodes: &[ResolvedNode]) -> Option<[f64; 2]> {
            nodes.iter().find_map(|n| {
                if n.id == "cur_glyph" {
                    let tr = n.transform.as_ref()?.translate.as_ref()?;
                    return Some(tr.eval(0.0));
                }
                match &n.content {
                    ResolvedContent::Group { children, .. } => find(children),
                    _ => None,
                }
            })
        }
        find(&scene.nodes).expect("pointer has a position")
    }

    #[test]
    fn captured_cursor_and_targets_follow_the_window() {
        let window = |inner: &str| {
            format!(
                r##"{{ "type": "window_frame", "box": {{ "x": 320, "y": 142, "width": 1280, "height": 758 }}, "children": [
                {{ "type": "video", "src": "a.mp4", "box": {{ "width": 1280, "height": 720 }} }}{inner}] }}"##
            )
        };
        let cursor = r##", { "id": "cur", "type": "pointer", "events": "a" }"##;
        let outside = pointer_start(&format!("{}{cursor}", window("")));
        let inside = pointer_start(&window(cursor));
        assert!((outside[0] - 960.0).abs() < 1.0 && (outside[1] - 540.0).abs() < 1.0, "{outside:?}");
        assert!((inside[0] - 640.0).abs() < 1.0 && (inside[1] - 360.0).abs() < 1.0, "{inside:?}");
    }

    #[test]
    fn caption_words_accept_an_array() {
        let raw = r##"{ "canvas": { "width": 1080, "height": 1920, "duration": 2 }, "nodes": [
            { "type": "captions", "words": [{ "word": "Why", "start": 0.3, "end": 0.6 }] }] }"##;
        assert!(check_scene(&parse_scene(raw).unwrap()).ok);
        assert!(parse_error(r##"{ "type": "captions", "words": [{ "word": "Why" }] }"##).contains("/words/0"));
    }

    #[test]
    fn short_overlaps_in_long_scenes_are_found_and_crossfades_are_not() {
        let scene = |fade_out: f64| {
            format!(
                r##"{{ "canvas": {{ "width": 1080, "height": 1920, "duration": 12 }}, "nodes": [
                {{ "id": "a", "type": "text", "text": "starch", "box": {{ "x": 140, "y": 1100 }}, "out": {fade_out} }},
                {{ "id": "b", "type": "text", "number": 4, "suffix": " C", "in": 3, "box": {{ "x": 140, "y": 1090 }} }}] }}"##
            )
        };
        let code = "text_overlap".to_string();
        assert!(check_codes(&scene(3.5)).contains(&code));
        assert!(!check_codes(&scene(3.1)).contains(&code));
    }

    #[test]
    fn lingering_caption_pages_warn_about_the_next_captions_node() {
        let scene = |linger: &str| {
            format!(
                r##"{{ "canvas": {{ "width": 1080, "height": 1920, "duration": 6 }}, "nodes": [
                {{ "id": "a", "type": "captions", "words": "0.2 2 one"{linger}, "box": {{ "x": 90, "y": 1400, "width": 900, "height": 200 }} }},
                {{ "id": "b", "type": "captions", "words": "2.1 4 two", "box": {{ "x": 90, "y": 1400, "width": 900, "height": 200 }} }}] }}"##
            )
        };
        let code = "text_overlap".to_string();
        assert!(check_codes(&scene("")).contains(&code));
        assert!(!check_codes(&scene(r#", "linger": 0"#)).contains(&code));
    }

    #[test]
    fn translucent_fills_are_blended_before_the_contrast_check() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 4, "background": "#ffffff" }, "nodes": [
            { "type": "group", "fill": "#1f6feb33", "box": { "x": 100, "y": 100 }, "layout": { "padding": 20 },
              "children": [{ "type": "text", "text": "Beta", "color": "#1f6feb" }] }] }"##;
        assert!(!check_codes(raw).contains(&"low_contrast".to_string()));
    }

    #[test]
    fn missing_font_file_is_reported_as_missing_asset_at_font_pointer() {
        let raw = r##"{ "canvas": { "width": 1000, "height": 500, "duration": 2, "background": "#ffffff" }, "nodes": [
            { "id": "t", "type": "text", "text": "Hello", "font": "fonts/Missing.ttf", "size": 60, "color": "#000000", "box": { "x": 100, "y": 100 } }] }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene_for_path(&scene, false, None, Some(std::path::Path::new("/tmp/scene.kino.json")));
        assert!(!report.ok);
        let d = report.diagnostics.iter().find(|d| d.code == "missing_asset").unwrap();
        assert_eq!(d.json_pointer, "/nodes/0/font");
        assert_eq!(d.node_id.as_deref(), Some("t"));
    }

    #[test]
    fn text_out_of_bounds_respects_parent_group_transform() {
        let inside = r##"{ "canvas": { "width": 400, "height": 400, "duration": 2 }, "nodes": [
            { "id": "g", "type": "group", "transform": { "translate": [200, 200] }, "children": [
                { "id": "lbl", "type": "text", "text": "Hi", "size": 24, "color": "#ffffff", "box": { "x": -20, "y": -10, "width": 60, "height": 30 } }] }] }"##;
        assert!(!check_codes(inside).contains(&"out_of_bounds".to_string()));
        let outside = r##"{ "canvas": { "width": 400, "height": 400, "duration": 2 }, "nodes": [
            { "id": "g", "type": "group", "transform": { "translate": [420, 0] }, "children": [
                { "id": "lbl", "type": "text", "text": "Hi", "size": 24, "color": "#ffffff", "box": { "x": 20, "y": 20, "width": 60, "height": 30 } }] }] }"##;
        assert!(check_codes(outside).contains(&"out_of_bounds".to_string()));
    }

    #[test]
    fn text_clipped_warns_when_clip_group_cuts_text_but_not_slide_reveals() {
        let cut = r##"{ "canvas": { "width": 1080, "height": 1920, "duration": 4 }, "nodes": [
            { "id": "line", "type": "group", "clip": true, "box": { "x": 80, "y": 400, "width": 600, "height": 260 },
              "children": [{ "id": "big", "type": "text", "text": "Dragons", "font": "ultrafast:display", "size": 290, "weight": 800, "color": "#ffffff", "box": { "x": 0, "y": 0, "width": 600, "height": 260 } }] }] }"##;
        assert!(check_codes(cut).contains(&"text_clipped".to_string()));

        let reveal = r##"{ "canvas": { "width": 1080, "height": 1920, "duration": 4 }, "nodes": [
            { "id": "line", "type": "group", "clip": true, "box": { "x": 80, "y": 400, "width": 980, "height": 260 },
              "children": [{ "id": "ok", "type": "text", "text": "Dragons", "font": "ultrafast:display", "size": 160, "weight": 800, "color": "#ffffff", "box": { "x": 10, "y": 0, "width": 960, "height": 260 },
                "transform": { "translate": [{ "t": 0, "v": [0, 300], "ease": "snappy" }, { "t": 0.6, "v": [0, 0] }] } }] }] }"##;
        assert!(!check_codes(reveal).contains(&"text_clipped".to_string()));
    }

    #[test]
    fn off_canvas_path_without_box_warns_never_visible() {
        let raw = r##"{ "canvas": { "width": 1000, "height": 500, "duration": 2 }, "nodes": [
            { "id": "p", "type": "path", "d": "M 1200 100 L 1800 400", "stroke": { "color": "#ff0000", "width": 10 } }] }"##;
        assert!(check_codes(raw).contains(&"never_visible".to_string()));
    }

    #[test]
    fn too_brief_merges_same_text_continuing_across_shots() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 6 }, "shots": [
            { "id": "s1", "duration": 4.5, "nodes": [
                { "id": "h1", "type": "text", "text": "NORTH BEACH SWELL REPORT", "size": 36, "color": "#ffffff", "box": { "x": 100, "y": 100 } }] },
            { "id": "s2", "duration": 1.5, "nodes": [
                { "id": "h2", "type": "text", "text": "NORTH BEACH SWELL REPORT", "size": 36, "color": "#ffffff", "box": { "x": 100, "y": 100 } }] }
        ] }"##;
        assert!(!check_codes(raw).contains(&"too_brief".to_string()));
    }

    #[test]
    fn rhythm_measures_trim_end_paths_and_moving_groups_despite_big_zoom() {
        let raw = r##"{ "canvas": { "width": 1080, "height": 1920, "fps": 30, "duration": 8 }, "nodes": [
            { "id": "zoomer", "type": "rect", "fill": "#222222", "box": { "x": 0, "y": 0, "width": 1080, "height": 1920 }, "out": 2.0,
              "transform": { "scale": [{ "t": 1.0, "v": 1, "ease": "in_expo" }, { "t": 1.8, "v": 30 }] } },
            { "id": "stroke", "type": "path", "d": "M 100 900 L 980 900", "stroke": { "color": "#ff0000", "width": 20 },
              "trim_end": [{ "t": 3.0, "v": 0, "ease": "snappy" }, { "t": 4.2, "v": 1 }] },
            { "id": "mover", "type": "group",
              "transform": { "translate": [{ "t": 5.0, "v": [0, 0], "ease": "out_cubic" }, { "t": 6.5, "v": [0, 400] }] },
              "children": [{ "id": "bead", "type": "path", "d": "M 400 400 L 680 400 L 680 680 L 400 680 Z", "fill": "#f59e0b" }] }
        ] }"##;
        let scene = parse_scene(raw).unwrap();
        let resolved = resolve_scene(&scene).unwrap();
        let rhythm = analyze_rhythm(&resolved);
        assert!(rhythm.energy_curve.iter().any(|b| b.t >= 3.0 && b.t <= 4.5 && b.energy > 0.05), "{:?}", rhythm.energy_curve);
        assert!(rhythm.energy_curve.iter().any(|b| b.t >= 5.0 && b.t <= 6.8 && b.energy > 0.05), "{:?}", rhythm.energy_curve);
        let slop = analyze_slop(&resolved);
        assert!(!slop.findings.iter().any(|d| d.code == "R9"), "{:?}", slop.findings);
    }

    #[test]
    fn v11_ignores_overlapping_boxes_stroke_only_paths_and_inactive_captions() {
        let raw = r##"{ "canvas": { "width": 1080, "height": 1920, "duration": 8, "background": "#12233a" }, "nodes": [
            { "id": "grid", "type": "path", "d": "M 0 0 L 1080 1920", "stroke": { "color": "#ffffff33", "width": 2 } },
            { "id": "card", "type": "rect", "fill": "#1d3557", "box": { "x": 140, "y": 420, "width": 800, "height": 640 } },
            { "id": "d1", "type": "ellipse", "fill": "#f59e0b", "box": { "x": 200, "y": 500, "width": 40, "height": 40 } },
            { "id": "d2", "type": "ellipse", "fill": "#f59e0b", "box": { "x": 300, "y": 500, "width": 40, "height": 40 } },
            { "id": "d3", "type": "ellipse", "fill": "#f59e0b", "box": { "x": 400, "y": 500, "width": 40, "height": 40 } },
            { "id": "d4", "type": "ellipse", "fill": "#f59e0b", "box": { "x": 500, "y": 500, "width": 40, "height": 40 } },
            { "id": "c1", "type": "captions", "words": "0.1 1.5 One", "linger": 0, "box": { "x": 60, "y": 1480, "width": 960, "height": 260 } },
            { "id": "c2", "type": "captions", "words": "2.0 3.5 Two", "linger": 0, "box": { "x": 60, "y": 1480, "width": 960, "height": 260 } },
            { "id": "c3", "type": "captions", "words": "4.0 5.5 Three", "linger": 0, "box": { "x": 60, "y": 1480, "width": 960, "height": 260 } },
            { "id": "c4", "type": "captions", "words": "6.0 7.5 Four", "linger": 0, "box": { "x": 60, "y": 1480, "width": 960, "height": 260 } }
        ] }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene_with_options(&scene, true, None);
        assert!(!report.diagnostics.iter().any(|d| d.code == "V11"), "{:?}", report.diagnostics);
    }

    #[test]
    fn caption_paging_breaks_sentences_pauses_srt_cues_and_avoids_orphans() {
        let json_words = r#"[
            {"word":"Loose","start":0.2,"end":0.5},
            {"word":"starch","start":0.5,"end":0.8},
            {"word":"keeps","start":0.8,"end":1.1},
            {"word":"bread","start":1.1,"end":1.4},
            {"word":"soft.","start":1.4,"end":1.8},
            {"word":"Toast","start":1.9,"end":2.2},
            {"word":"melts","start":2.2,"end":2.5},
            {"word":"it","start":3.1,"end":3.4}
        ]"#;
        let pages = crate::captions::split_caption_pages(
            json_words,
            Some("ultrafast:sans"),
            112.0,
            800.0,
            0.0,
            false,
            800.0,
            2,
        );
        assert!(pages.len() >= 3, "{pages:?}");
        assert!(pages[0].words.len() >= 2 && pages[1].words.len() >= 2, "{pages:?}");
        assert_eq!(pages[1].words.last().unwrap().word, "soft.");
        assert_eq!(pages[2].words[0].word, "Toast");
        assert_eq!(pages.last().unwrap().words[0].word, "it");

        let srt = "1\n00:00:00,200 --> 00:00:01,000\nFirst cue\n\n2\n00:00:01,100 --> 00:00:02,000\nSecond cue\n";
        let srt_pages = crate::captions::split_caption_pages(srt, None, 48.0, 700.0, 0.0, false, 1200.0, 2);
        assert_eq!(srt_pages.len(), 2);
        assert_eq!(srt_pages[0].words.len(), 2);
        assert_eq!(srt_pages[1].words.len(), 2);
    }

    #[test]
    fn camera_frame_full_canvas_defaults_zero_padding_and_supports_clamp_to_canvas() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 4 }, "camera": { "frame": [
            { "t": 0, "target": [0, 0, 1920, 1080] },
            { "t": 2, "target": [1700, 900, 220, 180], "max_zoom": 2.0, "clamp_to_canvas": true }
        ] }, "nodes": [] }"##;
        let resolved = resolve_scene(&parse_scene(raw).unwrap()).unwrap();
        let cam = resolved.camera.unwrap();
        let z0 = cam.zoom.as_ref().unwrap().eval(0.0);
        let p0 = cam.pan.as_ref().unwrap().eval(0.0);
        assert!((z0 - 1.0).abs() < 1e-6, "z0={z0}");
        assert!(p0[0].abs() < 1e-6 && p0[1].abs() < 1e-6, "p0={p0:?}");
        let z1 = cam.zoom.as_ref().unwrap().eval(2.0);
        let p1 = cam.pan.as_ref().unwrap().eval(2.0);
        let max_px = 1920.0 * 0.5 - 1920.0 / (2.0 * z1);
        let max_py = 1080.0 * 0.5 - 1080.0 / (2.0 * z1);
        assert!(p1[0].abs() <= max_px + 1e-6 && p1[1].abs() <= max_py + 1e-6, "p1={p1:?}");
    }

    #[test]
    fn empty_time_window_repeats_collapse_into_one_diagnostic() {
        let raw = r##"{ "canvas": { "width": 1000, "height": 500, "duration": 4 },
            "defs": { "row": { "type": "rect", "fill": "#ffffff", "in": 6, "out": 4, "box": { "x": 10, "y": 10, "width": 20, "height": 20 } } },
            "nodes": [{ "id": "rows", "type": "repeat", "def": "row", "count": 4, "stagger": 0.5 }] }"##;
        let report = check_scene(&parse_scene(raw).unwrap());
        let errs: Vec<_> = report.diagnostics.iter().filter(|d| d.code == "empty_time_window").collect();
        assert_eq!(errs.len(), 1);
        assert!(errs[0].message.contains("3 more"), "{}", errs[0].message);
    }

    #[test]
    fn path_morph_to_and_morph_resolve_and_contribute_rhythm_energy() {
        let raw = r##"{ "canvas": { "width": 800, "height": 600, "duration": 2 }, "nodes": [
            { "id": "m", "type": "path", "d": "M 100 100 L 500 100 L 500 400 L 100 400 Z",
              "to": "M 300 50 L 600 450 L 100 450 Z",
              "morph": [{ "t": 0.2, "v": 0, "ease": "in_out_cubic" }, { "t": 1.6, "v": 1 }],
              "fill": "#f59e0b" }
        ] }"##;
        let scene = parse_scene(raw).unwrap();
        let report = check_scene(&scene);
        assert!(report.ok && report.warnings == 0, "{:?}", report.diagnostics);
        let rhythm = analyze_rhythm(&resolve_scene(&scene).unwrap());
        assert!(rhythm.peak_energy > 0.5 && rhythm.animated_segments >= 1);
    }

    #[test]
    fn mask_misses_node_warns_when_mask_box_never_overlaps() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 2 }, "nodes": [
            { "id": "g", "type": "group", "box": { "x": 1000, "y": 600, "width": 400, "height": 200 },
              "children": [{ "id": "r", "type": "rect", "box": { "x": 0, "y": 0, "width": 400, "height": 200 }, "fill": "#f59e0b" }],
              "mask": { "mode": "alpha", "node": { "id": "m", "type": "rect", "box": { "x": 0, "y": 0, "width": 400, "height": 200 }, "fill": "#ffffff" } } }
        ] }"##;
        assert!(check_codes(raw).contains(&"mask_misses_node".to_string()));
    }

    #[test]
    fn sibling_ellipse_and_path_fills_provide_contrast_backdrop() {
        let raw = r##"{ "canvas": { "width": 1920, "height": 1080, "duration": 2, "background": "#3f7f96" }, "nodes": [
            { "id": "ring", "type": "group", "box": { "x": 100, "y": 100, "width": 400, "height": 400 }, "children": [
                { "id": "disc", "type": "ellipse", "box": { "x": 0, "y": 0, "width": 400, "height": 400 }, "fill": "#e3eef2" },
                { "id": "t", "type": "text", "text": "6207", "size": 40, "color": "#2c6176", "box": { "x": 140, "y": 170, "width": 140, "height": 60 } }
            ] }
        ] }"##;
        assert!(!check_codes(raw).contains(&"low_contrast".to_string()));
    }

    #[test]
    fn gpu_params_resolve_markers_kino_keyframe_arrays_tuples_and_unknown_marker_errors() {
        let raw = r##"{
            "canvas": { "width": 1920, "height": 1080, "duration": 6 },
            "markers": { "lock": 1.6, "settle": "@lock + 0.4s" },
            "defs": {
                "piece": {
                    "type": "gpu",
                    "op": "mesh",
                    "hidden": true,
                    "in": 0.2,
                    "params": {
                        "position": [
                            { "t": "@in", "v": [0, 2, 0], "ease": "heavy_settle" },
                            { "t": "@lock", "v": [0, 0, 0] }
                        ],
                        "rotation": {
                            "interp": "smooth",
                            "keys": [
                                ["@in", [0, 45, 0], "snappy"],
                                ["@settle", [0, 0, 0]]
                            ]
                        }
                    }
                }
            },
            "nodes": [
                { "id": "rep", "type": "repeat", "def": "piece", "count": 2, "stagger": 0.5 }
            ]
        }"##;
        let scene = parse_scene(raw).unwrap();
        let resolved = resolve_scene(&scene).unwrap();
        assert_eq!(resolved.nodes.len(), 2);
        let check_node = |idx: usize, exp_in: f64, exp_lock: f64, exp_settle: f64| {
            let ResolvedContent::Gpu { params, .. } = &resolved.nodes[idx].content else {
                panic!("expected gpu node");
            };
            let pos_keys = params["position"]["keys"].as_array().unwrap();
            assert!((pos_keys[0]["t"].as_f64().unwrap() - exp_in).abs() < 1e-6);
            assert!((pos_keys[1]["t"].as_f64().unwrap() - exp_lock).abs() < 1e-6);
            assert_eq!(pos_keys[0]["ease"].as_str(), Some("heavy_settle"));
            let rot = &params["rotation"];
            assert_eq!(rot["interp"].as_str(), Some("smooth"));
            let rot_keys = rot["keys"].as_array().unwrap();
            assert!((rot_keys[0][0].as_f64().unwrap() - exp_in).abs() < 1e-6);
            assert!((rot_keys[1][0].as_f64().unwrap() - exp_settle).abs() < 1e-6);
        };
        check_node(0, 0.2, 1.6, 2.0);
        check_node(1, 0.7, 2.1, 2.5);

        let bad_marker = r##"{
            "canvas": { "width": 1920, "height": 1080, "duration": 4 },
            "nodes": [{
                "id": "m",
                "type": "gpu",
                "op": "mesh",
                "params": {
                    "position": [{ "t": "@missing_marker", "v": [0, 0, 0] }]
                }
            }]
        }"##;
        let report = check_scene(&parse_scene(bad_marker).unwrap());
        assert!(!report.ok);
        assert!(report.diagnostics.iter().any(|d| d.code == "resolve_failed"));
    }

    #[test]
    fn pin3d_hidden_source_is_checked_for_typography_and_internal_overflow_without_false_edge_warnings() {
        let raw = r##"{
            "canvas": { "width": 1920, "height": 1080, "duration": 4, "background": "#0b0d12" },
            "nodes": [
                { "id": "cam", "type": "gpu", "op": "camera", "hidden": true, "params": { "position": [0, 1, 5] } },
                { "id": "m", "type": "gpu", "op": "mesh", "hidden": true, "params": { "primitive": "cube" } },
                { "id": "scene3d", "type": "gpu", "op": "render3d", "inputs": { "camera": "cam", "m": "m" } },
                {
                    "id": "callout_src",
                    "type": "group",
                    "hidden": true,
                    "box": { "x": 0, "y": 0, "width": 120, "height": 40 },
                    "fill": "#111622",
                    "children": [
                        {
                            "id": "callout_txt",
                            "type": "text",
                            "text": "SUPER LONG CALLOUT TEXT THAT OVERFLOWS",
                            "size": 12,
                            "color": "#f8fafc",
                            "box": { "x": 0, "y": 0, "width": 120, "height": 20 }
                        }
                    ]
                },
                {
                    "id": "pin",
                    "type": "gpu",
                    "op": "pin3d",
                    "inputs": { "source": "callout_src", "scene": "scene3d" },
                    "params": { "at": [0, 0, 0] }
                }
            ]
        }"##;
        let codes = check_codes(raw);
        assert!(codes.contains(&"tiny_text".to_string()), "got {codes:?}");
        assert!(
            codes.contains(&"text_height_overflow".to_string())
                || codes.contains(&"child_overflows_container".to_string()),
            "got {codes:?}"
        );
        assert!(!codes.contains(&"text_near_edge".to_string()), "got {codes:?}");
        assert!(!codes.contains(&"out_of_bounds".to_string()), "got {codes:?}");
    }

    #[test]
    fn raymarch_warns_on_unsupported_motion_blur_param_and_canvas_motion_blur() {
        let raw = r##"{
            "canvas": {
                "width": 1920,
                "height": 1080,
                "duration": 4,
                "motion_blur": { "samples": 5, "shutter": 0.5 }
            },
            "nodes": [
                {
                    "id": "rm",
                    "type": "gpu",
                    "op": "raymarch",
                    "params": {
                        "motion_blur": false,
                        "scene": "float2 map(float3 p) { return float2(sdSphere(p, 1.0), 0.0); }"
                    }
                }
            ]
        }"##;
        let codes = check_codes(raw);
        assert!(codes.contains(&"unsupported_gpu_param".to_string()), "got {codes:?}");
        assert!(codes.contains(&"raymarch_with_motion_blur".to_string()), "got {codes:?}");
    }
}
