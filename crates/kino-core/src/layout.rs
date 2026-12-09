use crate::scene::{
    Align, DisplayMode, FlexDirection, Justify, ResolvedContent, ResolvedNode, ResolvedScene,
    ResolvedTransform,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use taffy::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RectBox {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center(&self) -> [f64; 2] {
        [self.x + self.width * 0.5, self.y + self.height * 0.5]
    }

    pub fn intersects(&self, other: &RectBox) -> bool {
        self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }

    pub fn is_out_of_bounds(&self, canvas_w: f64, canvas_h: f64) -> bool {
        self.x < -0.5 || self.y < -0.5 || self.right() > canvas_w + 0.5 || self.bottom() > canvas_h + 0.5
    }
}

#[derive(Debug, Clone, Default)]
pub struct LayoutMap {
    pub boxes: BTreeMap<String, RectBox>,
}

pub fn compute_layout(scene: &ResolvedScene) -> LayoutMap {
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let mut id_map: Vec<(String, NodeId)> = Vec::new();

    let mut root_children = Vec::new();
    for node in &scene.nodes {
        let nid = build_taffy_node(
            &mut tree,
            node,
            true,
            scene.canvas.width as f64,
            &mut id_map,
        );
        root_children.push(nid);
    }

    let root_style = Style {
        display: Display::Block,
        size: Size {
            width: length(scene.canvas.width as f32),
            height: length(scene.canvas.height as f32),
        },
        ..Default::default()
    };

    let root = tree
        .new_with_children(root_style, &root_children)
        .expect("taffy root creation");

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(scene.canvas.width as f32),
            height: AvailableSpace::Definite(scene.canvas.height as f32),
        },
    )
    .expect("taffy layout computation");

    let mut boxes = BTreeMap::new();
    collect_world_boxes(&tree, root, 0.0, 0.0, &id_map, &mut boxes);

    for node in &scene.nodes {
        populate_mask_boxes(node, &mut boxes);
    }

    LayoutMap { boxes }
}

fn populate_mask_boxes(node: &ResolvedNode, boxes: &mut BTreeMap<String, RectBox>) {
    if let Some(mask) = &node.mask {
        let parent_box = boxes.get(&node.id).copied().unwrap_or(RectBox {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        });
        let m = &mask.node;
        let mbox = RectBox {
            x: m.box_spec.x.unwrap_or(parent_box.x),
            y: m.box_spec.y.unwrap_or(parent_box.y),
            width: m.box_spec.width.unwrap_or(parent_box.width),
            height: m.box_spec.height.unwrap_or(parent_box.height),
        };
        boxes.insert(m.id.clone(), mbox);
        populate_mask_boxes(m, boxes);
    }
    if let ResolvedContent::Group { children, .. } = &node.content {
        for c in children {
            populate_mask_boxes(c, boxes);
        }
    }
}

fn build_taffy_node(
    tree: &mut TaffyTree<()>,
    node: &ResolvedNode,
    parent_is_absolute: bool,
    avail_width: f64,
    id_map: &mut Vec<(String, NodeId)>,
) -> NodeId {
    let mut style = Style::default();

    let is_abs = parent_is_absolute || node.box_spec.x.is_some() || node.box_spec.y.is_some();
    if is_abs {
        style.position = Position::Absolute;
        style.inset = Rect {
            left: length(node.box_spec.x.unwrap_or(0.0) as f32),
            top: length(node.box_spec.y.unwrap_or(0.0) as f32),
            right: auto(),
            bottom: auto(),
        };
    }

    if let Some(grow) = node.box_spec.flex_grow {
        style.flex_grow = grow as f32;
        if node.box_spec.width.is_none() && grow > 0.0 {
            style.flex_basis = length(0.0);
            style.min_size.width = length(0.0);
        }
    }
    if let Some(align_self) = node.box_spec.align_self {
        style.align_self = Some(map_align_items(align_self));
    }

    let explicit_w = node.box_spec.width;
    let explicit_h = node.box_spec.height;

    match &node.content {
        ResolvedContent::Group {
            layout, children, ..
        } => {
            let group_is_abs = match layout {
                Some(l) => match l.display {
                    DisplayMode::Flex => {
                        style.display = Display::Flex;
                        style.flex_direction = match l.direction {
                            FlexDirection::Column => taffy::FlexDirection::Column,
                            FlexDirection::Row => taffy::FlexDirection::Row,
                        };
                        if l.wrap.unwrap_or(false) {
                            style.flex_wrap = FlexWrap::Wrap;
                        }
                        false
                    }
                    DisplayMode::Grid => {
                        style.display = Display::Grid;
                        let cols = l.columns.unwrap_or(2).max(1) as usize;
                        style.grid_template_columns = vec![fr(1.0); cols];
                        false
                    }
                    DisplayMode::Absolute => {
                        style.display = Display::Block;
                        true
                    }
                },
                None => {
                    style.display = Display::Block;
                    true
                }
            };

            if let Some(l) = layout {
                if let Some(gap) = l.gap {
                    style.gap = Size {
                        width: length(gap as f32),
                        height: length(gap as f32),
                    };
                }
                if let Some(pad) = &l.padding {
                    let [t, r, b, left] = pad.to_sides();
                    style.padding = Rect {
                        top: length(t as f32),
                        right: length(r as f32),
                        bottom: length(b as f32),
                        left: length(left as f32),
                    };
                }
                if let Some(align) = l.align {
                    style.align_items = Some(map_align_items(align));
                }
                if let Some(justify) = l.justify {
                    style.justify_content = Some(map_justify(justify));
                }
            }

            if let Some(w) = explicit_w {
                style.size.width = length(w as f32);
            }
            if let Some(h) = explicit_h {
                style.size.height = length(h as f32);
            }

            let pad_h = layout
                .as_ref()
                .and_then(|l| l.padding.as_ref())
                .map(|p| {
                    let [_, r, _, left] = p.to_sides();
                    r + left
                })
                .unwrap_or(0.0);
            let inner_w = (explicit_w.unwrap_or(avail_width) - pad_h).max(64.0);
            let child_avail_w = match layout {
                Some(l)
                    if matches!(l.display, DisplayMode::Flex)
                        && matches!(l.direction, FlexDirection::Row)
                        && !children.is_empty() =>
                {
                    let gap_total = l.gap.unwrap_or(0.0) * (children.len().saturating_sub(1) as f64);
                    ((inner_w - gap_total) / children.len() as f64).max(64.0)
                }
                Some(l) if matches!(l.display, DisplayMode::Grid) => {
                    let cols = l.columns.unwrap_or(2).max(1) as f64;
                    let gap_total = l.gap.unwrap_or(0.0) * (cols - 1.0);
                    ((inner_w - gap_total) / cols).max(64.0)
                }
                _ => inner_w,
            };

            let mut child_ids = Vec::with_capacity(children.len());
            for child in children {
                child_ids.push(build_taffy_node(
                    tree,
                    child,
                    group_is_abs,
                    child_avail_w,
                    id_map,
                ));
            }
            let nid = tree
                .new_with_children(style, &child_ids)
                .expect("taffy group node");
            id_map.push((node.id.clone(), nid));
            nid
        }
        ResolvedContent::Text {
            text,
            font,
            size,
            weight,
            line_height,
            tracking,
            number,
            prefix,
            suffix,
            ..
        } => {
            let max_w = explicit_w.unwrap_or(avail_width);
            let track = tracking.as_ref().map(|a| a.eval(0.0)).unwrap_or(0.0).max(0.0);
            let is_mono = font
                .as_deref()
                .map(|f| f.to_ascii_lowercase().contains("mono"))
                .unwrap_or(false);
            let is_display = font
                .as_deref()
                .map(|f| f.to_ascii_lowercase().contains("display"))
                .unwrap_or(false);
            let w_val = weight.as_ref().map(|a| a.eval(1e9)).unwrap_or(400.0);
            let sample_text = if let Some(num) = number {
                let v = num.eval(1e9);
                format!(
                    "{}{:.0}{}",
                    prefix.as_deref().unwrap_or(""),
                    v,
                    suffix.as_deref().unwrap_or("")
                )
            } else {
                text.clone()
            };
            let (est_w, est_h) = estimate_text_bounds(
                &sample_text,
                *size,
                *line_height,
                max_w,
                track,
                is_mono,
                is_display,
                w_val,
            );
            style.size = Size {
                width: length(explicit_w.unwrap_or(est_w) as f32),
                height: length(explicit_h.unwrap_or(est_h) as f32),
            };
            let nid = tree.new_leaf(style).expect("taffy text leaf");
            id_map.push((node.id.clone(), nid));
            nid
        }
        ResolvedContent::Rect { .. }
        | ResolvedContent::Ellipse { .. }
        | ResolvedContent::Path { .. }
        | ResolvedContent::Image { .. }
        | ResolvedContent::Video { .. }
        | ResolvedContent::Gpu { .. } => {
            style.size = Size {
                width: explicit_w.map(|w| length(w as f32)).unwrap_or_else(auto),
                height: explicit_h.map(|h| length(h as f32)).unwrap_or_else(auto),
            };
            let nid = tree.new_leaf(style).expect("taffy leaf");
            id_map.push((node.id.clone(), nid));
            nid
        }
    }
}

fn collect_world_boxes(
    tree: &TaffyTree<()>,
    node_id: NodeId,
    parent_x: f64,
    parent_y: f64,
    id_map: &[(String, NodeId)],
    out: &mut BTreeMap<String, RectBox>,
) {
    let layout = tree.layout(node_id).expect("taffy layout");
    let world_x = parent_x + layout.location.x as f64;
    let world_y = parent_y + layout.location.y as f64;

    for (name, nid) in id_map {
        if *nid == node_id {
            out.insert(
                name.clone(),
                RectBox {
                    x: world_x,
                    y: world_y,
                    width: layout.size.width as f64,
                    height: layout.size.height as f64,
                },
            );
        }
    }

    if let Ok(children) = tree.children(node_id) {
        for child in children {
            collect_world_boxes(tree, child, world_x, world_y, id_map, out);
        }
    }
}

pub fn strip_text_markup(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close) = chars[i + 1..].iter().position(|&c| c == ']') {
                let close_idx = i + 1 + close;
                if close_idx + 1 < chars.len() && chars[close_idx + 1] == '{' {
                    if let Some(end_brace) = chars[close_idx + 2..].iter().position(|&c| c == '}') {
                        for &c in &chars[i + 1..close_idx] {
                            out.push(c);
                        }
                        i = close_idx + 2 + end_brace + 1;
                        continue;
                    }
                }
            }
        }
        if chars[i] == '*' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn estimate_text_bounds(
    text: &str,
    size: f64,
    line_height: f64,
    max_width: f64,
    tracking: f64,
    is_mono: bool,
    is_display: bool,
    weight: f64,
) -> (f64, f64) {
    let clean = strip_text_markup(text);
    let alpha_count = clean.chars().filter(|c| c.is_alphabetic()).count();
    let upper_count = clean.chars().filter(|c| c.is_uppercase()).count();
    let upper_ratio = if alpha_count > 0 {
        upper_count as f64 / alpha_count as f64
    } else {
        0.0
    };
    let mut base_ratio = if is_mono {
        0.66
    } else if is_display {
        0.64
    } else {
        0.58
    };
    if weight >= 650.0 {
        base_ratio *= 1.12;
    }
    base_ratio *= 1.0 + upper_ratio * 0.20;
    let char_w = size * base_ratio + tracking;
    let max_chars = ((max_width / char_w).floor() as usize).max(1);
    let mut line_count = 0usize;
    let mut widest_line = 0.0_f64;

    for paragraph in clean.split('\n') {
        if paragraph.trim().is_empty() {
            line_count += 1;
            continue;
        }
        let mut current_len = 0usize;
        for word in paragraph.split_whitespace() {
            let wlen = word.chars().count();
            if current_len == 0 {
                current_len = wlen;
            } else if current_len + 1 + wlen <= max_chars {
                current_len += 1 + wlen;
            } else {
                widest_line = widest_line.max(current_len as f64 * char_w);
                line_count += 1;
                current_len = wlen;
            }
        }
        if current_len > 0 {
            widest_line = widest_line.max(current_len as f64 * char_w);
            line_count += 1;
        }
    }

    let lines = line_count.max(1);
    let width = (widest_line * 1.14).min(max_width).max(size * 0.5);
    let height = (lines as f64) * size * line_height;
    (width, height)
}

pub fn apply_transform_to_box(rect: RectBox, transform: Option<&ResolvedTransform>, t: f64) -> RectBox {
    let Some(tr) = transform else {
        return rect;
    };
    let [dx, dy] = tr.translate.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
    let [sx, sy] = tr.scale.as_ref().map(|a| a.eval(t)).unwrap_or([1.0, 1.0]);
    let rot_deg = tr.rotation.as_ref().map(|a| a.eval(t)).unwrap_or(0.0);

    let ax = rect.x + rect.width * tr.anchor[0];
    let ay = rect.y + rect.height * tr.anchor[1];

    let corners = [
        [rect.x, rect.y],
        [rect.right(), rect.y],
        [rect.right(), rect.bottom()],
        [rect.x, rect.bottom()],
    ];

    let rad = rot_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for [cx, cy] in corners {
        let lx = (cx - ax) * sx;
        let ly = (cy - ay) * sy;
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

fn map_align_items(a: Align) -> AlignItems {
    match a {
        Align::Start => AlignItems::FlexStart,
        Align::Center => AlignItems::Center,
        Align::End => AlignItems::FlexEnd,
        Align::Stretch => AlignItems::Stretch,
    }
}

fn map_justify(j: Justify) -> JustifyContent {
    match j {
        Justify::Start => JustifyContent::FlexStart,
        Justify::Center => JustifyContent::Center,
        Justify::End => JustifyContent::FlexEnd,
        Justify::SpaceBetween => JustifyContent::SpaceBetween,
        Justify::SpaceAround => JustifyContent::SpaceAround,
        Justify::SpaceEvenly => JustifyContent::SpaceEvenly,
    }
}
