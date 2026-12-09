use crate::layout::{apply_transform_to_box, compute_layout, strip_text_markup, LayoutMap, RectBox};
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
                .visual_box
                .intersects(&visible_texts[j].visual_box)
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

    let (kind, text) = match &node.content {
        ResolvedContent::Group { .. } => ("group", None),
        ResolvedContent::Rect { .. } => ("rect", None),
        ResolvedContent::Ellipse { .. } => ("ellipse", None),
        ResolvedContent::Path { .. } => ("path", None),
        ResolvedContent::Text { text, .. } => ("text", Some(strip_text_markup(text))),
        ResolvedContent::Image { .. } => ("image", None),
        ResolvedContent::Video { .. } => ("video", None),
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
