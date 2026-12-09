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
pub use scene::{ResolvedContent, ResolvedNode, ResolvedScene, Scene};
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
}
