use crate::layout::{compute_layout, strip_text_markup, RectBox};
use crate::scene::{ResolvedContent, ResolvedNode, ResolvedScene};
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
    pub audio_changed: bool,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<NodeDiff>,
}

pub fn diff_scenes(old: &ResolvedScene, new: &ResolvedScene) -> DiffReport {
    let old_layout = compute_layout(old);
    let new_layout = compute_layout(new);

    let canvas_changed = old.canvas != new.canvas;
    let audio_changed = old.audio != new.audio;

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

    let mut old_map = BTreeMap::new();
    flatten_nodes(&old.nodes, &mut old_map);
    let mut new_map = BTreeMap::new();
    flatten_nodes(&new.nodes, &mut new_map);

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

        if (old_node.time_in - new_node.time_in).abs() > 1e-4
            || (old_node.time_out - new_node.time_out).abs() > 1e-4
        {
            changes.push(format!(
                "timing [{:.2}s, {:.2}s] -> [{:.2}s, {:.2}s]",
                old_node.time_in, old_node.time_out, new_node.time_in, new_node.time_out
            ));
        }

        if let (Some(ob), Some(nb)) = (old_layout.boxes.get(id), new_layout.boxes.get(id)) {
            if box_changed(*ob, *nb) {
                changes.push(format!(
                    "box [{:.0},{:.0} {:.0}x{:.0}] -> [{:.0},{:.0} {:.0}x{:.0}]",
                    ob.x, ob.y, ob.width, ob.height, nb.x, nb.y, nb.width, nb.height
                ));
            }
        }

        if let (
            ResolvedContent::Text { text: ot, size: os, color: oc, .. },
            ResolvedContent::Text { text: nt, size: ns, color: nc, .. },
        ) = (&old_node.content, &new_node.content)
        {
            if ot != nt {
                changes.push(format!(
                    "text {:?} -> {:?}",
                    strip_text_markup(ot),
                    strip_text_markup(nt)
                ));
            }
            if (os - ns).abs() > 0.1 {
                changes.push(format!("size {os:.1} -> {ns:.1}"));
            }
            if oc != nc {
                changes.push(format!("color {oc} -> {nc}"));
            }
        } else if node_signature(old_node) != node_signature(new_node) {
            changes.push("properties updated".to_string());
        }

        if old_node.opacity != new_node.opacity {
            changes.push("opacity changed".to_string());
        }
        if old_node.transform != new_node.transform {
            changes.push("transform changed".to_string());
        }
        if old_node.effects != new_node.effects {
            changes.push("effects changed".to_string());
        }
        if old_node.mask != new_node.mask {
            changes.push("mask changed".to_string());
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
        audio_changed,
        added,
        removed,
        modified,
    }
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

fn node_signature(n: &ResolvedNode) -> String {
    serde_json::to_string(&n.content).unwrap_or_default()
}
