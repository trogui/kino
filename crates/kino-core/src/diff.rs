use crate::layout::{compute_layout, strip_text_markup, RectBox};
use crate::scene::{ResolvedCamera, ResolvedContent, ResolvedNode, ResolvedScene};
use serde_json::Value;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeDiff {
    pub id: String,
    pub status: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffReport {
    pub canvas_changed: bool,
    pub markers_changed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub camera_changes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots_changed: Vec<String>,
    pub audio_changed: bool,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<NodeDiff>,
    #[serde(default)]
    pub timing_cascades: usize,
}

pub fn diff_scenes(old: &ResolvedScene, new: &ResolvedScene) -> DiffReport {
    let old_layout = compute_layout(old);
    let new_layout = compute_layout(new);

    let canvas_changed = old.canvas != new.canvas;
    let audio_changed = old.audio != new.audio || old.mix != new.mix || old.cues != new.cues;

    let mut markers_changed = Vec::new();
    for (k, v) in &new.markers {
        match old.markers.get(k) {
            Some(ov) if (ov - v).abs() < 1e-6 => {}
            Some(ov) => markers_changed.push(format!("@{k}: {ov:.3}s -> {v:.3}s")),
            None => markers_changed.push(format!("@{k}: added ({v:.3}s)")),
        }
    }
    for k in old.markers.keys() {
        if !new.markers.contains_key(k) {
            markers_changed.push(format!("@{k}: removed"));
        }
    }

    let marker_deltas: Vec<f64> = new
        .markers
        .iter()
        .filter_map(|(k, v)| old.markers.get(k).map(|ov| v - ov))
        .filter(|d| d.abs() > 1e-6)
        .collect();
    let camera_changes = camera_diff(old.camera.as_ref(), new.camera.as_ref());
    let shots_changed = shots_diff(&old.shots, &new.shots);
    let mut timing_cascades = 0usize;

    let mut old_map = BTreeMap::new();
    flatten_nodes(&old.nodes, &mut old_map);
    for s in &old.shots {
        flatten_nodes(&s.nodes, &mut old_map);
    }
    flatten_nodes(&old.hud, &mut old_map);

    let mut new_map = BTreeMap::new();
    flatten_nodes(&new.nodes, &mut new_map);
    for s in &new.shots {
        flatten_nodes(&s.nodes, &mut new_map);
    }
    flatten_nodes(&new.hud, &mut new_map);

    let old_layers = layer_positions(old, &new_map);
    let new_layers = layer_positions(new, &old_map);
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut modified = Vec::new();

    for id in new_map.keys() {
        if !old_map.contains_key(id) {
            added.push(id.clone());
        }
    }
    for id in old_map.keys() {
        if !new_map.contains_key(id) {
            removed.push(id.clone());
        }
    }

    for (id, new_node) in &new_map {
        let Some(old_node) = old_map.get(id) else {
            continue;
        };
        let mut changes = Vec::new();

        let (old_parent, old_index) = &old_layers[id.as_str()];
        let (new_parent, new_index) = &new_layers[id.as_str()];
        if old_parent != new_parent {
            changes.push(format!("parent {old_parent} -> {new_parent}"));
        } else if old_index != new_index {
            changes.push(format!("layer order {old_index} -> {new_index}"));
        }

        let din = new_node.time_in - old_node.time_in;
        let dout = new_node.time_out - old_node.time_out;
        if din.abs() > 1e-4 || dout.abs() > 1e-4 {
            if is_marker_cascade(din, dout, &marker_deltas) {
                timing_cascades += 1;
            } else {
                changes.push(format!(
                    "timing [{:.2}s, {:.2}s] -> [{:.2}s, {:.2}s]",
                    old_node.time_in, old_node.time_out, new_node.time_in, new_node.time_out
                ));
            }
        }

        if let (Some(ob), Some(nb)) = (old_layout.boxes.get(id), new_layout.boxes.get(id)) {
            if box_changed(*ob, *nb) {
                changes.push(format!(
                    "box [{:.0},{:.0} {:.0}x{:.0}] -> [{:.0},{:.0} {:.0}x{:.0}]",
                    ob.x, ob.y, ob.width, ob.height, nb.x, nb.y, nb.width, nb.height
                ));
            }
        }

        changes.extend(content_changes(&old_node.content, &new_node.content));

        if old_node.blend != new_node.blend {
            changes.push(format!(
                "blend {} -> {}",
                compact(&serde_json::to_value(old_node.blend).unwrap_or(Value::Null)),
                compact(&serde_json::to_value(new_node.blend).unwrap_or(Value::Null))
            ));
        }
        if old_node.opacity != new_node.opacity {
            changes.push(value_change("opacity", &old_node.opacity, &new_node.opacity));
        }
        if old_node.transform != new_node.transform {
            changes.push(value_change("transform", &old_node.transform, &new_node.transform));
        }
        if old_node.effects != new_node.effects {
            changes.push(value_change("effects", &old_node.effects, &new_node.effects));
        }
        if old_node.mask != new_node.mask {
            changes.push("mask changed".to_string());
        }
        if old_node.depth != new_node.depth {
            changes.push(value_change("depth", &old_node.depth, &new_node.depth));
        }
        if old_node.hidden != new_node.hidden {
            changes.push(format!("hidden {} -> {}", old_node.hidden, new_node.hidden));
        }

        if !changes.is_empty() {
            modified.push(NodeDiff {
                id: id.clone(),
                status: "modified".to_string(),
                changes,
            });
        }
    }

    DiffReport {
        canvas_changed,
        markers_changed,
        camera_changes,
        shots_changed,
        audio_changed,
        added,
        removed,
        modified,
        timing_cascades,
    }
}

// Only count shared siblings so adding a layer does not mark every layer above it as moved.
fn layer_positions<'a>(
    scene: &'a ResolvedScene,
    other: &BTreeMap<String, &ResolvedNode>,
) -> BTreeMap<&'a str, (String, usize)> {
    fn visit<'a>(
        nodes: &'a [ResolvedNode],
        parent: &str,
        other: &BTreeMap<String, &ResolvedNode>,
        positions: &mut BTreeMap<&'a str, (String, usize)>,
    ) {
        let mut index = 0;
        for node in nodes {
            if other.contains_key(&node.id) {
                positions.insert(&node.id, (parent.to_owned(), index));
                index += 1;
            }
            if let ResolvedContent::Group { children, .. } = &node.content {
                visit(children, &format!("group {}", node.id), other, positions);
            }
        }
    }
    let mut positions = BTreeMap::new();
    visit(&scene.nodes, "scene", other, &mut positions);
    visit(&scene.hud, "hud", other, &mut positions);
    for shot in &scene.shots {
        visit(
            &shot.nodes,
            &format!("shot {}", shot.id),
            other,
            &mut positions,
        );
    }
    positions
}

fn flatten_nodes<'a>(nodes: &'a [ResolvedNode], map: &mut BTreeMap<String, &'a ResolvedNode>) {
    for n in nodes {
        map.insert(n.id.clone(), n);
        if let ResolvedContent::Group { children, .. } = &n.content {
            flatten_nodes(children, map);
        }
    }
}

fn box_changed(a: RectBox, b: RectBox) -> bool {
    (a.x - b.x).abs() > 0.5
        || (a.y - b.y).abs() > 0.5
        || (a.width - b.width).abs() > 0.5
        || (a.height - b.height).abs() > 0.5
}

fn is_marker_cascade(din: f64, dout: f64, deltas: &[f64]) -> bool {
    deltas.iter().any(|d| {
        let in_ok = (din - d).abs() < 1e-4 || din.abs() < 1e-4;
        let out_ok = (dout - d).abs() < 1e-4 || dout.abs() < 1e-4;
        in_ok && out_ok
    })
}

fn camera_diff(old: Option<&ResolvedCamera>, new: Option<&ResolvedCamera>) -> Vec<String> {
    match (old, new) {
        (None, None) => Vec::new(),
        (None, Some(_)) => vec!["camera added".to_string()],
        (Some(_), None) => vec!["camera removed".to_string()],
        (Some(o), Some(n)) => {
            let mut out = Vec::new();
            if o.pan != n.pan {
                out.push(value_change("pan", &o.pan, &n.pan));
            }
            if o.zoom != n.zoom {
                out.push(value_change("zoom", &o.zoom, &n.zoom));
            }
            if o.rotation != n.rotation {
                out.push(value_change("rotation", &o.rotation, &n.rotation));
            }
            if o.drift != n.drift {
                out.push(value_change("drift", &o.drift, &n.drift));
            }
            if o.shake != n.shake {
                out.push(value_change("shake", &o.shake, &n.shake));
            }
            if o.seed != n.seed {
                out.push(value_change("seed", &o.seed, &n.seed));
            }
            if o.haze != n.haze {
                out.push(value_change("haze", &o.haze, &n.haze));
            }
            if o.haze_amount != n.haze_amount {
                out.push(value_change("haze_amount", &o.haze_amount, &n.haze_amount));
            }
            if o.focus != n.focus {
                out.push(value_change("focus", &o.focus, &n.focus));
            }
            if o.aperture != n.aperture {
                out.push(value_change("aperture", &o.aperture, &n.aperture));
            }
            if o.effects != n.effects {
                out.push(value_change("effects", &o.effects, &n.effects));
            }
            out
        }
    }
}

fn shots_diff(
    old: &[crate::scene::ResolvedShot],
    new: &[crate::scene::ResolvedShot],
) -> Vec<String> {
    let mut out = Vec::new();
    let old_by_id: BTreeMap<&str, &crate::scene::ResolvedShot> =
        old.iter().map(|s| (s.id.as_str(), s)).collect();
    let new_by_id: BTreeMap<&str, &crate::scene::ResolvedShot> =
        new.iter().map(|s| (s.id.as_str(), s)).collect();
    for (id, ns) in &new_by_id {
        match old_by_id.get(id) {
            None => out.push(format!("shot `{id}` added ({:.2}s)", ns.duration)),
            Some(os) => {
                if (os.start - ns.start).abs() > 1e-4 || (os.duration - ns.duration).abs() > 1e-4 {
                    out.push(format!(
                        "shot `{id}` timing [{:.2}s, +{:.2}s] -> [{:.2}s, +{:.2}s]",
                        os.start, os.duration, ns.start, ns.duration
                    ));
                }
                if os.transition != ns.transition {
                    out.push(format!("shot `{id}` transition changed"));
                }
                for ch in camera_diff(os.camera.as_ref(), ns.camera.as_ref()) {
                    out.push(format!("shot `{id}` camera: {ch}"));
                }
            }
        }
    }
    for id in old_by_id.keys() {
        if !new_by_id.contains_key(id) {
            out.push(format!("shot `{id}` removed"));
        }
    }
    out
}

fn content_kind(c: &ResolvedContent) -> &'static str {
    match c {
        ResolvedContent::Group { .. } => "group",
        ResolvedContent::Rect { .. } => "rect",
        ResolvedContent::Ellipse { .. } => "ellipse",
        ResolvedContent::Path { .. } => "path",
        ResolvedContent::Text { .. } => "text",
        ResolvedContent::Image { .. } => "image",
        ResolvedContent::Video { .. } => "video",
        ResolvedContent::Svg { .. } => "svg",
        ResolvedContent::Lottie { .. } => "lottie",
        ResolvedContent::Code { .. } => "code",
        ResolvedContent::Captions { .. } => "captions",
        ResolvedContent::Gpu { .. } => "gpu",
    }
}

fn content_changes(old: &ResolvedContent, new: &ResolvedContent) -> Vec<String> {
    let (ok, nk) = (content_kind(old), content_kind(new));
    if ok != nk {
        return vec![format!("kind {ok} -> {nk}")];
    }
    if node_signature_eq(old, new) {
        return Vec::new();
    }
    let ov = inner_fields(old);
    let nv = inner_fields(new);
    let mut keys: Vec<&String> = ov.keys().chain(nv.keys()).collect();
    keys.sort();
    keys.dedup();
    let mut out = Vec::new();
    for key in keys {
        if key == "children" {
            continue;
        }
        let a = ov.get(key).unwrap_or(&Value::Null);
        let b = nv.get(key).unwrap_or(&Value::Null);
        if a == b {
            continue;
        }
        let line = match (ok, key.as_str()) {
            ("text", "text") => format!(
                "text {:?} -> {:?}",
                strip_text_markup(a.as_str().unwrap_or("")),
                strip_text_markup(b.as_str().unwrap_or(""))
            ),
            ("path", "d") => format!(
                "path.d {} -> {}",
                truncate(a.as_str().unwrap_or(""), 40),
                truncate(b.as_str().unwrap_or(""), 40)
            ),
            ("image", "src") | ("video", "src") => format!(
                "{ok}.src {} -> {}",
                a.as_str().unwrap_or("null"),
                b.as_str().unwrap_or("null")
            ),
            ("text", "size") => format!(
                "size {:.1} -> {:.1}",
                a.as_f64().unwrap_or(0.0),
                b.as_f64().unwrap_or(0.0)
            ),
            _ => format!("{key} {} -> {}", compact(a), compact(b)),
        };
        out.push(line);
    }
    out
}

fn node_signature_eq(a: &ResolvedContent, b: &ResolvedContent) -> bool {
    match (a, b) {
        (
            ResolvedContent::Group {
                layout: la,
                fill: fa,
                stroke: sa,
                radius: ra,
                glass: ga,
                clip: ca,
                ..
            },
            ResolvedContent::Group {
                layout: lb,
                fill: fb,
                stroke: sb,
                radius: rb,
                glass: gb,
                clip: cb,
                ..
            },
        ) => la == lb && fa == fb && sa == sb && ra == rb && ga == gb && ca == cb,
        _ => a == b,
    }
}

fn inner_fields(c: &ResolvedContent) -> serde_json::Map<String, Value> {
    match serde_json::to_value(c) {
        Ok(Value::Object(outer)) => match outer.into_iter().next() {
            Some((_, Value::Object(inner))) => inner,
            _ => serde_json::Map::new(),
        },
        _ => serde_json::Map::new(),
    }
}

fn value_change<T: Serialize>(label: &str, old: &T, new: &T) -> String {
    let a = serde_json::to_value(old).unwrap_or(Value::Null);
    let b = serde_json::to_value(new).unwrap_or(Value::Null);
    format!("{label} {} -> {}", compact(&a), compact(&b))
}

fn compact(v: &Value) -> String {
    let s = format_value(v);
    truncate(&s, 220)
}

fn fmt_num(n: f64) -> String {
    let rounded = (n * 1000.0).round() / 1000.0;
    if (rounded - rounded.round()).abs() < 1e-6 {
        format!("{}", rounded.round() as i64)
    } else {
        let s = format!("{rounded:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn format_value(v: &Value) -> String {
    match v {
        Value::Null => "none".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.as_f64().map(fmt_num).unwrap_or_else(|| n.to_string()),
        Value::String(s) => s.clone(),
        Value::Array(arr) => {
            let parts: Vec<String> = arr.iter().map(format_value).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(sv) = map.get("Static") {
                    return format_value(sv);
                }
                if let Some(Value::Array(keys)) = map.get("Keys") {
                    let parts: Vec<String> = keys
                        .iter()
                        .map(|k| {
                            let t = k.get("t").and_then(Value::as_f64).map(fmt_num).unwrap_or_default();
                            let val = k.get("v").map(format_value).unwrap_or_default();
                            let ease = k.get("ease").map(format_ease).unwrap_or_default();
                            if ease.is_empty() || ease == "linear" {
                                format!("{t}s:{val}")
                            } else {
                                format!("{t}s:{val}({ease})")
                            }
                        })
                        .collect();
                    return format!("[{}]", parts.join(", "));
                }
            }
            let parts: Vec<String> = map
                .iter()
                .filter(|(_, val)| !val.is_null())
                .map(|(k, val)| format!("{k}:{}", format_value(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn format_ease(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(map) if map.len() == 1 => {
            let (k, val) = map.iter().next().unwrap();
            format!("{k}:{}", format_value(val))
        }
        other => format_value(other),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::resolve_scene;
    use crate::scene::Scene;

    fn scene(json: &str) -> ResolvedScene {
        let s: Scene = serde_json::from_str(json).unwrap();
        resolve_scene(&s).unwrap()
    }

    fn base(camera: &str, fill: &str, stroke: &str, intro: &str) -> String {
        let mut nodes = String::new();
        for i in 0..15 {
            nodes.push_str(&format!(
                r##"{{ "id": "label_{i}", "type": "text", "text": "Item {i}", "size": 24, "in": "@intro", "box": {{ "x": 40, "y": {} }} }},"##,
                40 + i * 40
            ));
        }
        format!(
            r##"{{
              "canvas": {{ "width": 1080, "height": 1080, "fps": 30, "duration": 6.0 }},
              "markers": {{ "intro": "{intro}" }},
              {camera}
              "nodes": [
                {nodes}
                {{ "id": "card", "type": "rect", "box": {{ "x": 500, "y": 500, "width": 200, "height": 100 }}, "fill": "{fill}", "stroke": {{ "color": "{stroke}", "width": 2 }}, "radius": 12 }}
              ]
            }}"##
        )
    }

    #[test]
    fn distinguishes_reordering_from_insertion() {
        let old = scene(
            r#"{
            "canvas":{"width":320,"height":180,"duration":2},
            "shots":[{"id":"intro","nodes":[{"type":"group","children":[
                {"id":"a","type":"rect"},{"id":"b","type":"rect"}
            ]}]}]
        }"#,
        );
        let mut new = old.clone();
        let ResolvedContent::Group { children, .. } = &mut new.shots[0].nodes[0].content else {
            unreachable!()
        };
        children.reverse();
        assert!(diff_scenes(&old, &new).modified.iter().any(|m| m.id == "b"));
        let ResolvedContent::Group { children, .. } = &mut new.shots[0].nodes[0].content else {
            unreachable!()
        };
        children.remove(0);
        let diff = diff_scenes(&old, &new);
        assert_eq!(diff.removed, ["b"]);
        assert!(diff.modified.is_empty());
    }

    #[test]
    fn reports_camera_changes() {
        let old = scene(&base(r#""camera": { "zoom": 1.0 },"#, "#111111", "#ffffff", "0.5s"));
        let new = scene(&base(r#""camera": { "zoom": 1.25 },"#, "#111111", "#ffffff", "0.5s"));
        let report = diff_scenes(&old, &new);
        assert_eq!(report.camera_changes.len(), 1, "{:?}", report.camera_changes);
        assert!(report.camera_changes[0].starts_with("zoom"));
        assert!(report.modified.is_empty());

        let none = scene(&base("", "#111111", "#ffffff", "0.5s"));
        let report = diff_scenes(&none, &new);
        assert_eq!(report.camera_changes, vec!["camera added".to_string()]);
    }

    #[test]
    fn reports_concrete_fill_and_stroke_changes() {
        let old = scene(&base("", "#111111", "#ffffff", "0.5s"));
        let new = scene(&base("", "#ff3300", "#000000", "0.5s"));
        let report = diff_scenes(&old, &new);
        let card = report.modified.iter().find(|m| m.id == "card").unwrap();
        assert!(card.changes.contains(&"fill #111111 -> #ff3300".to_string()), "{:?}", card.changes);
        assert!(card.changes.iter().any(|c| c.starts_with("stroke ") && c.contains("#000000")));
        assert!(!card.changes.iter().any(|c| c.contains("properties updated")));
    }

    #[test]
    fn collapses_marker_timing_cascades() {
        let old = scene(&base("", "#111111", "#ffffff", "0.5s"));
        let new = scene(&base("", "#111111", "#ffffff", "1.0s"));
        let report = diff_scenes(&old, &new);
        assert_eq!(report.markers_changed.len(), 1);
        assert_eq!(report.timing_cascades, 15);
        assert!(report.modified.is_empty(), "{:?}", report.modified);
    }

    #[test]
    fn keeps_timing_changes_unrelated_to_markers() {
        let old = scene(&base("", "#111111", "#ffffff", "0.5s"));
        let mut new = old.clone();
        new.nodes[0].time_in += 0.3;
        let report = diff_scenes(&old, &new);
        assert_eq!(report.timing_cascades, 0);
        assert_eq!(report.modified.len(), 1);
        assert!(report.modified[0].changes[0].starts_with("timing"));
    }

    #[test]
    fn formats_camera_zoom_and_floats_without_truncation_or_noise() {
        let a = scene(
            r#"{
              "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 10.0 },
              "camera": {
                "zoom": [
                  { "t": 0.0, "v": 1.0, "ease": "hold" },
                  { "t": 2.5, "v": 1.0, "ease": "whip" },
                  { "t": 3.0, "v": 1.035, "ease": "heavy_settle" },
                  { "t": 7.6, "v": 1.0, "ease": "in_out_sine" },
                  { "t": 10.0, "v": 1.0 }
                ]
              },
              "nodes": []
            }"#,
        );
        let b = scene(
            r#"{
              "canvas": { "width": 1920, "height": 1080, "fps": 60, "duration": 10.0 },
              "camera": {
                "zoom": [
                  { "t": 0.0, "v": 1.0, "ease": "hold" },
                  { "t": 2.5, "v": 1.0, "ease": "whip" },
                  { "t": 3.0, "v": 1.035, "ease": "heavy_settle" },
                  { "t": 7.0, "v": 1.0, "ease": "in_out_sine" },
                  { "t": 10.0, "v": 1.06 }
                ]
              },
              "nodes": []
            }"#,
        );
        let report = diff_scenes(&a, &b);
        assert_eq!(report.camera_changes.len(), 1);
        let line = &report.camera_changes[0];
        assert!(line.contains("7s:1(in_out_sine)"), "got: {line}");
        assert!(line.contains("10s:1.06"), "got: {line}");
        assert_eq!(fmt_num(6.239999999999999), "6.24");
    }
}
