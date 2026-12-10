use crate::layout::{
    apply_transform_to_box, compute_layout, strip_text_markup, text_measured_ink_box, LayoutMap,
    RectBox,
};
use crate::scene::{ResolvedContent, ResolvedNode, ResolvedScene, ResolvedTransform};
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
    let ancestors: Vec<(&ResolvedTransform, RectBox)> = Vec::new();
    for node in &scene.nodes {
        collect_inspected(
            node,
            scene,
            &layout,
            t,
            1.0,
            false,
            &ancestors,
            filter_node,
            &mut nodes,
        );
    }
    for shot in &scene.shots {
        let active_shot = t >= shot.start && t <= shot.start + shot.duration;
        if active_shot || filter_node.is_some() {
            let local_t = t - shot.start;
            for node in &shot.nodes {
                collect_inspected(
                    node,
                    scene,
                    &layout,
                    local_t,
                    if active_shot { 1.0 } else { 0.0 },
                    false,
                    &ancestors,
                    filter_node,
                    &mut nodes,
                );
            }
        }
    }
    for node in &scene.hud {
        collect_inspected(
            node,
            scene,
            &layout,
            t,
            1.0,
            false,
            &ancestors,
            filter_node,
            &mut nodes,
        );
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

#[allow(clippy::too_many_arguments)]
fn collect_inspected<'a>(
    node: &'a ResolvedNode,
    scene: &ResolvedScene,
    layout: &LayoutMap,
    t: f64,
    parent_opacity: f64,
    parent_hidden: bool,
    ancestors: &[(&'a ResolvedTransform, RectBox)],
    filter_node: Option<&str>,
    out: &mut Vec<InspectedNode>,
) {
    let is_hidden = parent_hidden || node.hidden;
    let own_opacity = node.opacity.eval(t).clamp(0.0, 1.0);
    let effective_opacity = own_opacity * parent_opacity;
    let in_window = t >= node.time_in && t <= node.time_out;
    let visible = !is_hidden && in_window && effective_opacity > 0.001;
    let hidden_reason = if is_hidden {
        Some("hidden: true".to_string())
    } else if !in_window {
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
    let mut visual_box = apply_transform_to_box(layout_box, node.transform.as_ref(), t);
    let mut ink_box = match &node.content {
        ResolvedContent::Text {
            text,
            font,
            size,
            weight,
            line_height,
            tracking,
            align,
            number,
            decimals,
            prefix,
            suffix,
            ..
        } => {
            let sample_text = if let Some(num) = number {
                let v = num.eval(t);
                let prec = decimals.unwrap_or(0) as usize;
                format!(
                    "{}{:.prec$}{}",
                    prefix.as_deref().unwrap_or(""),
                    v,
                    suffix.as_deref().unwrap_or("")
                )
            } else {
                text.clone()
            };
            let w_val = weight.as_ref().map(|a| a.eval(t)).unwrap_or(400.0);
            let tr_val = tracking.as_ref().map(|a| a.eval(t)).unwrap_or(0.0);
            apply_transform_to_box(
                text_measured_ink_box(
                    layout_box,
                    &sample_text,
                    font.as_deref(),
                    *size,
                    w_val,
                    *line_height,
                    tr_val,
                    *align,
                ),
                node.transform.as_ref(),
                t,
            )
        }
        _ => visual_box,
    };
    for &(anc_tr, anc_rect) in ancestors.iter().rev() {
        visual_box = apply_parent_transform(visual_box, anc_rect, anc_tr, t);
        ink_box = apply_parent_transform(ink_box, anc_rect, anc_tr, t);
    }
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
        ResolvedContent::Svg { .. } => ("svg", None),
        ResolvedContent::Lottie { .. } => ("lottie", None),
        ResolvedContent::Code { .. } => ("code", None),
        ResolvedContent::Captions { .. } => ("captions", None),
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
        let mut next_ancestors = ancestors.to_vec();
        if let Some(tr) = &node.transform {
            next_ancestors.push((tr, layout_box));
        }
        for child in children {
            collect_inspected(
                child,
                scene,
                layout,
                t,
                effective_opacity,
                is_hidden,
                &next_ancestors,
                filter_node,
                out,
            );
        }
    }
}

fn apply_parent_transform(rect: RectBox, parent_rect: RectBox, tr: &ResolvedTransform, t: f64) -> RectBox {
    let [dx, dy] = tr.translate.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
    let [sx, sy] = tr.scale.as_ref().map(|a| a.eval(t)).unwrap_or([1.0, 1.0]);
    let rot_rad = tr.rotation.as_ref().map(|a| a.eval(t)).unwrap_or(0.0).to_radians();
    let skew_tan = tr
        .skew
        .as_ref()
        .map(|a| a.eval(t).to_radians().tan())
        .unwrap_or(0.0);
    let ax = parent_rect.x + parent_rect.width * tr.anchor[0];
    let ay = parent_rect.y + parent_rect.height * tr.anchor[1];
    let (cos, sin) = (rot_rad.cos(), rot_rad.sin());
    let corners = [
        [rect.x, rect.y],
        [rect.right(), rect.y],
        [rect.right(), rect.bottom()],
        [rect.x, rect.bottom()],
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for [cx, cy] in corners {
        let lx0 = (cx - ax) * sx;
        let ly = (cy - ay) * sy;
        let lx = lx0 + ly * skew_tan;
        let rx = lx * cos - ly * sin + ax + dx;
        let ry = lx * sin + ly * cos + ay + dy;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }
    RectBox {
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(0.0),
        height: (max_y - min_y).max(0.0),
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
