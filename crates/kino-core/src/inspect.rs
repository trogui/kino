use crate::layout::{
    apply_transform_to_box, compute_layout, strip_text_markup, text_ink_box, LayoutMap, RectBox,
};
use crate::scene::{ResolvedContent, ResolvedNode, ResolvedScene};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectedNode {
    pub id: String,
    pub kind: String,
    pub pointer: String,
    pub visible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_reason: Option<String>,
    pub time_in: f64,
    pub time_out: f64,
    pub opacity: f64,
    pub layout_box: RectBox,
    pub visual_box: RectBox,
    pub ink_box: RectBox,
    pub out_of_bounds: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlapPair {
    pub a: String,
    pub b: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectReport {
    pub time: f64,
    pub canvas: [u32; 2],
    pub visible_count: usize,
    pub nodes: Vec<InspectedNode>,
    pub text_overlaps: Vec<OverlapPair>,
}

pub fn inspect_scene(scene: &ResolvedScene, t: f64, filter_node: Option<&str>) -> InspectReport {
    let layout = compute_layout(scene);
    let mut nodes = Vec::new();
    for node in &scene.nodes {
        collect_inspected(node, scene, &layout, t, 1.0, filter_node, &mut nodes);
    }

    let mut text_overlaps = Vec::new();
    let visible_texts: Vec<&InspectedNode> = nodes
        .iter()
        .filter(|n| n.visible && n.kind == "text")
        .collect();
    for i in 0..visible_texts.len() {
        for j in (i + 1)..visible_texts.len() {
            if visible_texts[i]
                .ink_box
                .intersects(&visible_texts[j].ink_box)
            {
                text_overlaps.push(OverlapPair {
                    a: visible_texts[i].id.clone(),
                    b: visible_texts[j].id.clone(),
                });
            }
        }
    }

    let visible_count = nodes.iter().filter(|n| n.visible).count();
    InspectReport {
        time: t,
        canvas: [scene.canvas.width, scene.canvas.height],
        visible_count,
        nodes,
        text_overlaps,
    }
}

fn collect_inspected(
    node: &ResolvedNode,
    scene: &ResolvedScene,
    layout: &LayoutMap,
    t: f64,
    parent_opacity: f64,
    filter_node: Option<&str>,
    out: &mut Vec<InspectedNode>,
) {
    let own_opacity = node.opacity.eval(t).clamp(0.0, 1.0);
    let effective_opacity = own_opacity * parent_opacity;
    let in_window = t >= node.time_in && t <= node.time_out;
    let visible = in_window && effective_opacity > 0.001;
    let hidden_reason = if !in_window {
        Some(format!(
            "outside active window [{:.2}s, {:.2}s]",
            node.time_in, node.time_out
        ))
    } else if effective_opacity <= 0.001 {
        Some("opacity is 0".to_string())
    } else {
        None
    };

    let layout_box = layout.boxes.get(&node.id).copied().unwrap_or(RectBox {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    });
    let visual_box = apply_transform_to_box(layout_box, node.transform.as_ref(), t);
    let out_of_bounds =
        visual_box.width > 0.0 && visual_box.height > 0.0
            && visual_box.is_out_of_bounds(scene.canvas.width as f64, scene.canvas.height as f64);

    let ink_box = match &node.content {
        ResolvedContent::Text {
            size, line_height, ..
        } => apply_transform_to_box(
            text_ink_box(layout_box, *size, *line_height),
            node.transform.as_ref(),
            t,
        ),
        _ => visual_box,
    };

    let (kind, text) = match &node.content {
        ResolvedContent::Group { .. } => ("group", None),
        ResolvedContent::Rect { .. } => ("rect", None),
        ResolvedContent::Ellipse { .. } => ("ellipse", None),
        ResolvedContent::Path { .. } => ("path", None),
        ResolvedContent::Text { text, .. } => ("text", Some(strip_text_markup(text))),
        ResolvedContent::Image { .. } => ("image", None),
        ResolvedContent::Video { .. } => ("video", None),
        ResolvedContent::Svg { .. } => ("svg", None),
        ResolvedContent::Code { .. } => ("code", None),
        ResolvedContent::Gpu { .. } => ("gpu", None),
    };

    let include = match filter_node {
        Some(target) => node.id == target,
        None => visible,
    };

    if include {
        out.push(InspectedNode {
            id: node.id.clone(),
            kind: kind.to_string(),
            pointer: node.pointer.clone(),
            visible,
            hidden_reason,
            time_in: node.time_in,
            time_out: node.time_out,
            opacity: effective_opacity,
            layout_box,
            visual_box,
            ink_box,
            out_of_bounds,
            text,
        });
    }

    if let ResolvedContent::Group { children, .. } = &node.content {
        for child in children {
            collect_inspected(
                child,
                scene,
                layout,
                t,
                effective_opacity,
                filter_node,
                out,
            );
        }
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

    #[test]
    fn touching_line_height_air_is_not_an_overlap() {
        let resolved = scene(
            r##"{
              "canvas": { "width": 1080, "height": 1080, "fps": 30, "duration": 2.0 },
              "nodes": [
                { "id": "title", "type": "text", "text": "Entrada libre", "font": "ultrafast:display", "size": 58, "line_height": 1.6, "box": { "x": 80, "y": 100, "width": 600 } },
                { "id": "sub", "type": "text", "text": "Visitas guiadas", "font": "ultrafast:display", "size": 58, "line_height": 1.6, "box": { "x": 80, "y": 180, "width": 600 } }
              ]
            }"##,
        );
        let report = inspect_scene(&resolved, 1.0, None);
        let title = report.nodes.iter().find(|n| n.id == "title").unwrap();
        let sub = report.nodes.iter().find(|n| n.id == "sub").unwrap();
        assert!(title.layout_box.intersects(&sub.layout_box));
        assert!(!title.ink_box.intersects(&sub.ink_box));
        assert!(title.ink_box.height < title.layout_box.height);
        assert!(report.text_overlaps.is_empty(), "{:?}", report.text_overlaps);
    }

    #[test]
    fn real_glyph_overlap_is_still_reported() {
        let resolved = scene(
            r##"{
              "canvas": { "width": 1080, "height": 1080, "fps": 30, "duration": 2.0 },
              "nodes": [
                { "id": "a", "type": "text", "text": "Entrada libre", "size": 58, "line_height": 1.2, "box": { "x": 80, "y": 100, "width": 600 } },
                { "id": "b", "type": "text", "text": "Visitas guiadas", "size": 58, "line_height": 1.2, "box": { "x": 80, "y": 130, "width": 600 } }
              ]
            }"##,
        );
        let report = inspect_scene(&resolved, 1.0, None);
        assert_eq!(report.text_overlaps.len(), 1);
    }
}
