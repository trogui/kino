pub mod backend;
pub mod check;
pub mod curve;
pub mod diff;
pub mod expand;
pub mod fmt;
pub mod inspect;
pub mod layout;
pub mod rhythm;
pub mod scene;
pub mod spark;
pub mod time;

pub use backend::{
    Backend, BackendInfo, BackendKind, FrameOptions, RenderOptions, RenderResult, SheetOptions,
};
pub use check::{check_scene, CheckReport, Diagnostic, Severity};
pub use curve::{Anim, Ease, Keyframe, NamedEase, ResolvedAnim, ResolvedKeyframe};
pub use diff::{diff_scenes, DiffReport, NodeDiff};
pub use expand::{resolve_scene, ExpandError};
pub use fmt::{format_scene, scene_schema};
pub use inspect::{inspect_scene, InspectReport, InspectedNode, OverlapPair};
pub use layout::{compute_layout, LayoutMap, RectBox};
pub use rhythm::{analyze_rhythm, EnergyBucket, RhythmReport};
pub use scene::{parse_scene, ResolvedContent, ResolvedNode, ResolvedScene, Scene};
pub use spark::{generate_spark, SparkPrompt};
pub use time::{MarkerTable, TimeError, TimeSpec};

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
        assert!(peak > 1.05);

        let bez = Ease::Bezier {
            bezier: [0.16, 1.0, 0.3, 1.0],
        };
        assert!((bez.apply(0.0) - 0.0).abs() < 1e-6);
        assert!((bez.apply(1.0) - 1.0).abs() < 1e-6);
        assert!(bez.apply(0.5) > 0.7);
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
}
