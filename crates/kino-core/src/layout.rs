use crate::scene::{
    Align, DisplayMode, FlexDirection, Justify, ResolvedContent, ResolvedNode, ResolvedScene,
    ResolvedTransform, TextAlign,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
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
    let mut boxes = BTreeMap::new();
    layout_node_list(&scene.nodes, scene.canvas.width, scene.canvas.height, &mut boxes);
    for shot in &scene.shots {
        layout_node_list(&shot.nodes, scene.canvas.width, scene.canvas.height, &mut boxes);
    }
    layout_node_list(&scene.hud, scene.canvas.width, scene.canvas.height, &mut boxes);
    LayoutMap { boxes }
}

fn layout_node_list(
    nodes: &[ResolvedNode],
    canvas_w: u32,
    canvas_h: u32,
    boxes: &mut BTreeMap<String, RectBox>,
) {
    if nodes.is_empty() {
        return;
    }
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let mut id_map: HashMap<NodeId, String> = HashMap::new();

    let mut root_children = Vec::new();
    for node in nodes {
        let nid = build_taffy_node(
            &mut tree,
            node,
            true,
            None,
            canvas_w as f64,
            &mut id_map,
        );
        root_children.push(nid);
    }

    let root_style = Style {
        display: Display::Block,
        size: Size {
            width: length(canvas_w as f32),
            height: length(canvas_h as f32),
        },
        ..Default::default()
    };

    let root = tree
        .new_with_children(root_style, &root_children)
        .expect("taffy root creation");

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(canvas_w as f32),
            height: AvailableSpace::Definite(canvas_h as f32),
        },
    )
    .expect("taffy layout computation");

    collect_world_boxes(&tree, root, 0.0, 0.0, &id_map, boxes);

    for node in nodes {
        populate_mask_boxes(node, boxes);
    }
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
    parent_direction: Option<FlexDirection>,
    avail_width: f64,
    id_map: &mut HashMap<NodeId, String>,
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
        if grow > 0.0 {
            match parent_direction {
                Some(FlexDirection::Column) => {
                    if node.box_spec.height.is_none() {
                        style.flex_basis = length(0.0_f32);
                        style.min_size.height = length(0.0_f32);
                    }
                }
                _ => {
                    if node.box_spec.width.is_none() {
                        style.flex_basis = length(0.0_f32);
                        style.min_size.width = length(0.0_f32);
                    }
                }
            }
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
                        style.grid_template_columns = vec![fr(1.0_f32); cols];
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

            let child_dir = match layout {
                Some(l) if matches!(l.display, DisplayMode::Flex) => Some(l.direction),
                _ => None,
            };
            let mut child_ids = Vec::with_capacity(children.len());
            for child in children {
                child_ids.push(build_taffy_node(
                    tree,
                    child,
                    group_is_abs,
                    child_dir,
                    child_avail_w,
                    id_map,
                ));
            }
            let nid = tree
                .new_with_children(style, &child_ids)
                .expect("taffy group node");
            id_map.insert(nid, node.id.clone());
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
            decimals,
            prefix,
            suffix,
            ..
        } => {
            let max_w = explicit_w.unwrap_or(avail_width);
            let track = tracking
                .as_ref()
                .map(|a| a.eval(node.time_in).max(a.eval(node.time_out)))
                .unwrap_or(0.0)
                .max(0.0);
            let w_val = weight.as_ref().map(|a| a.eval(1e9)).unwrap_or(400.0);
            let sample_text = if let Some(num) = number {
                let v = num.eval(1e9);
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
            let (est_w, est_h) = estimate_text_bounds_for_font(
                &sample_text,
                font.as_deref(),
                *size,
                *line_height,
                max_w,
                track,
                w_val,
            );
            style.size = Size {
                width: length(explicit_w.unwrap_or(est_w) as f32),
                height: length(explicit_h.unwrap_or(est_h) as f32),
            };
            let nid = tree.new_leaf(style).expect("taffy text leaf");
            id_map.insert(nid, node.id.clone());
            nid
        }
        ResolvedContent::Rect { .. }
        | ResolvedContent::Ellipse { .. }
        | ResolvedContent::Path { .. }
        | ResolvedContent::Image { .. }
        | ResolvedContent::Video { .. }
        | ResolvedContent::Svg { .. }
        | ResolvedContent::Lottie { .. }
        | ResolvedContent::Code { .. }
        | ResolvedContent::Captions { .. }
        | ResolvedContent::Gpu { .. } => {
            if node.fill_parent {
                style.size = Size {
                    width: percent(1.0_f32),
                    height: percent(1.0_f32),
                };
            } else {
                style.size = Size {
                    width: explicit_w.map(|w| length(w as f32)).unwrap_or_else(auto),
                    height: explicit_h.map(|h| length(h as f32)).unwrap_or_else(auto),
                };
            }
            let nid = tree.new_leaf(style).expect("taffy leaf");
            id_map.insert(nid, node.id.clone());
            nid
        }
    }
}

fn collect_world_boxes(
    tree: &TaffyTree<()>,
    node_id: NodeId,
    parent_x: f64,
    parent_y: f64,
    id_map: &HashMap<NodeId, String>,
    out: &mut BTreeMap<String, RectBox>,
) {
    let layout = tree.layout(node_id).expect("taffy layout");
    let world_x = parent_x + layout.location.x as f64;
    let world_y = parent_y + layout.location.y as f64;

    if let Some(name) = id_map.get(&node_id) {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontInfo {
    pub alias: String,
    pub family: String,
    pub style: String,
    pub notes: String,
}

pub fn bundled_fonts() -> Vec<FontInfo> {
    let entry = |alias: &str, family: &str, style: &str, notes: &str| FontInfo {
        alias: alias.to_string(),
        family: family.to_string(),
        style: style.to_string(),
        notes: notes.to_string(),
    };
    vec![
        entry(
            "ultrafast:sans",
            "Geist",
            "sans-serif",
            "Geist Sans, variable weight. Measured advance per em: lowercase 0.515 at 400, 0.575 at 800; uppercase 0.647 to 0.695; digits 0.572 to 0.627.",
        ),
        entry(
            "ultrafast:display",
            "Fraunces",
            "serif display",
            "Fraunces, a soft high-contrast display serif with variable weight. Narrow lowercase (0.436 em at 400, 0.488 at 800) and wide capitals (0.624 to 0.674 em).",
        ),
        entry(
            "ultrafast:serif",
            "Instrument Serif",
            "serif",
            "Instrument Serif, condensed editorial serif with one regular weight: weight does not change width. Lowercase 0.388 em, uppercase 0.473 em. Italic available with style.",
        ),
        entry(
            "ultrafast:mono",
            "Geist Mono",
            "monospace",
            "Geist Mono, every glyph advances 0.6 em at every weight, including spaces and punctuation.",
        ),
        entry(
            "ultrafast:wide",
            "Unbounded",
            "wide display sans",
            "Unbounded, extended geometric display sans with variable weight. Widest face: lowercase 0.685 to 0.745 em, uppercase 0.853 to 0.901 em.",
        ),
    ]
}

pub const BUNDLED_FONT_IDS: &[&str] = &[
    "ultrafast:sans",
    "ultrafast:display",
    "ultrafast:serif",
    "ultrafast:mono",
    "ultrafast:wide",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontClass {
    Sans,
    Serif,
    Mono,
    Display,
    Wide,
}

pub fn font_class(font: Option<&str>) -> FontClass {
    let Some(f) = font else {
        return FontClass::Sans;
    };
    let f = f.to_ascii_lowercase();
    if f.contains("mono") {
        FontClass::Mono
    } else if f.contains("display") || f.contains("fraunces") {
        FontClass::Display
    } else if f.contains("wide") || f.contains("unbounded") {
        FontClass::Wide
    } else if f.contains("sans") || f.contains("geist") {
        FontClass::Sans
    } else if f.contains("serif") || f.contains("instrument") {
        FontClass::Serif
    } else {
        FontClass::Sans
    }
}

#[derive(Debug, Clone, Copy)]
struct GlyphRatios {
    lower: f64,
    upper: f64,
    digit: f64,
    space: f64,
    punct: f64,
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn glyph_ratios(class: FontClass, weight: f64) -> GlyphRatios {
    let (light, heavy) = match class {
        FontClass::Sans => (
            [0.515, 0.647, 0.572, 0.250, 0.300],
            [0.575, 0.695, 0.627, 0.224, 0.320],
        ),
        FontClass::Serif => (
            [0.388, 0.473, 0.386, 0.170, 0.250],
            [0.388, 0.473, 0.386, 0.170, 0.250],
        ),
        FontClass::Mono => ([0.6; 5], [0.6; 5]),
        FontClass::Display => (
            [0.436, 0.624, 0.510, 0.168, 0.250],
            [0.488, 0.674, 0.569, 0.155, 0.270],
        ),
        FontClass::Wide => (
            [0.685, 0.853, 0.773, 0.265, 0.320],
            [0.745, 0.901, 0.826, 0.248, 0.340],
        ),
    };
    let t = ((weight - 400.0) / 400.0).clamp(0.0, 1.0);
    GlyphRatios {
        lower: lerp(light[0], heavy[0], t),
        upper: lerp(light[1], heavy[1], t),
        digit: lerp(light[2], heavy[2], t),
        space: lerp(light[3], heavy[3], t),
        punct: lerp(light[4], heavy[4], t),
    }
}

fn char_advance(c: char, r: &GlyphRatios, class: FontClass) -> f64 {
    if class == FontClass::Mono {
        return if is_wide_char(c) { 1.2 } else { 0.6 };
    }
    if c.is_whitespace() {
        r.space
    } else if c.is_ascii_digit() {
        r.digit
    } else if c.is_uppercase() {
        r.upper
    } else if c.is_alphabetic() {
        if is_wide_char(c) {
            1.0
        } else {
            r.lower
        }
    } else if is_wide_char(c) {
        1.0
    } else {
        r.punct
    }
}

fn is_wide_char(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0x1F300..=0x1FAFF)
}

const ESTIMATE_SAFETY: f64 = 1.03;
const MEASURED_SAFETY: f64 = 1.01;

struct LineMetrics {
    class: FontClass,
    ratios: GlyphRatios,
    rows: Vec<(&'static [u16], f64)>,
}

impl LineMetrics {
    fn new(font: Option<&str>, size: f64, weight: f64) -> Self {
        let class = font_class(font);
        let bundled = font.is_none_or(|f| BUNDLED_FONT_IDS.contains(&f));
        let rows = if bundled {
            measured_rows(class, size, weight)
        } else {
            Vec::new()
        };
        Self {
            class,
            ratios: glyph_ratios(class, weight),
            rows,
        }
    }

    fn advance(&self, c: char) -> f64 {
        if !self.rows.is_empty() {
            if let Some(i) = crate::font_metrics::CHARS.chars().position(|k| k == c) {
                let em: f64 = self.rows.iter().map(|(row, k)| f64::from(row[i]) * k).sum();
                return em / 1000.0 * MEASURED_SAFETY;
            }
        }
        let safety = if self.class == FontClass::Mono && self.rows.is_empty() {
            MEASURED_SAFETY
        } else {
            ESTIMATE_SAFETY
        };
        char_advance(c, &self.ratios, self.class) * safety
    }
}

fn axis_blend(stops: &[f64], value: f64) -> Vec<(f64, f64)> {
    let last = stops.len() - 1;
    if value <= stops[0] {
        return vec![(stops[0], 1.0)];
    }
    if value >= stops[last] {
        return vec![(stops[last], 1.0)];
    }
    let hi = stops.iter().position(|s| *s >= value).unwrap_or(last).max(1);
    let k = (value - stops[hi - 1]) / (stops[hi] - stops[hi - 1]);
    vec![(stops[hi - 1], 1.0 - k), (stops[hi], k)]
}

fn measured_rows(class: FontClass, size: f64, weight: f64) -> Vec<(&'static [u16], f64)> {
    let (sizes, weights): (&[f64], &[f64]) = match class {
        FontClass::Display => (
            &[12.0, 24.0, 36.0, 48.0, 72.0, 96.0, 144.0],
            &[100.0, 400.0, 700.0, 900.0],
        ),
        FontClass::Sans | FontClass::Wide => (&[0.0], &[100.0, 400.0, 700.0, 900.0]),
        FontClass::Serif => (&[0.0], &[400.0]),
        FontClass::Mono => return Vec::new(),
    };
    let mut out = Vec::new();
    for (s, sk) in axis_blend(sizes, size) {
        for (w, wk) in axis_blend(weights, weight) {
            if let Some(row) = crate::font_metrics::ROWS
                .iter()
                .find(|r| r.class == class && r.size == s && r.weight == w)
            {
                out.push((row.advances, sk * wk));
            }
        }
    }
    out
}

pub fn measure_line_width(text: &str, font: Option<&str>, size: f64, weight: f64, tracking: f64) -> f64 {
    let metrics = LineMetrics::new(font, size, weight);
    let clean = strip_text_markup(text);
    let mut w = 0.0;
    let mut n = 0usize;
    for c in clean.chars() {
        w += metrics.advance(c) * size;
        n += 1;
    }
    w + tracking * n.saturating_sub(1) as f64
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
    let font = if is_mono {
        Some("ultrafast:mono")
    } else if is_display {
        Some("ultrafast:display")
    } else {
        Some("ultrafast:sans")
    };
    estimate_text_bounds_for_font(text, font, size, line_height, max_width, tracking, weight)
}

fn measure_text_lines_bounds(
    text: &str,
    font: Option<&str>,
    size: f64,
    line_height: f64,
    max_width: f64,
    tracking: f64,
    weight: f64,
) -> (f64, f64) {
    let clean = strip_text_markup(text);
    let metrics = LineMetrics::new(font, size, weight);
    let word_width = |w: &str| -> f64 {
        let n = w.chars().count();
        w.chars().map(|c| metrics.advance(c) * size).sum::<f64>() + tracking * n as f64
    };
    let space_w = metrics.advance(' ') * size + tracking;

    let mut line_count = 0usize;
    let mut widest_line = 0.0_f64;
    for paragraph in clean.split('\n') {
        if paragraph.trim().is_empty() {
            line_count += 1;
            continue;
        }
        let mut current = 0.0_f64;
        let mut has_word = false;
        for word in paragraph.split(' ') {
            let ww = word_width(word);
            if !has_word {
                current = ww;
                has_word = true;
            } else if current + space_w + ww - tracking.max(0.0) <= max_width + 0.5 {
                current += space_w + ww;
            } else {
                widest_line = widest_line.max(current);
                line_count += 1;
                current = ww;
            }
        }
        if has_word {
            widest_line = widest_line.max(current - tracking.max(0.0));
            line_count += 1;
        }
    }

    let lines = line_count.max(1);
    let height = (lines as f64) * size * line_height;
    (widest_line.max(size * 0.5), height)
}

pub fn estimate_text_bounds_for_font(
    text: &str,
    font: Option<&str>,
    size: f64,
    line_height: f64,
    max_width: f64,
    tracking: f64,
    weight: f64,
) -> (f64, f64) {
    let (widest, height) =
        measure_text_lines_bounds(text, font, size, line_height, max_width, tracking, weight);
    (widest.min(max_width).max(size * 0.5), height)
}

pub fn estimate_line_count(
    text: &str,
    font: Option<&str>,
    size: f64,
    line_height: f64,
    max_width: f64,
    tracking: f64,
    weight: f64,
) -> usize {
    let (_, h) = estimate_text_bounds_for_font(text, font, size, line_height, max_width, tracking, weight);
    let line = (size * line_height).max(1e-6);
    (h / line).round().max(1.0) as usize
}

pub fn text_ink_box(layout_box: RectBox, size: f64, line_height: f64) -> RectBox {
    let leading = ((line_height - 1.0) * size * 0.5).max(0.0);
    let trim = leading.min((layout_box.height * 0.5 - 1.0).max(0.0));
    RectBox {
        x: layout_box.x,
        y: layout_box.y + trim,
        width: layout_box.width,
        height: (layout_box.height - 2.0 * trim).max(0.0),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn text_measured_ink_box(
    layout_box: RectBox,
    text: &str,
    font: Option<&str>,
    size: f64,
    weight: f64,
    line_height: f64,
    tracking: f64,
    align: TextAlign,
) -> RectBox {
    let wrap_w = if layout_box.width > 1.0 {
        layout_box.width
    } else {
        1e6
    };
    let (est_w, est_h) =
        measure_text_lines_bounds(text, font, size, line_height, wrap_w, tracking, weight);
    let ink_w = if est_w > 0.5 { est_w } else { layout_box.width };
    let x = match align {
        TextAlign::Left => layout_box.x,
        TextAlign::Center => layout_box.x + (layout_box.width - ink_w) * 0.5,
        TextAlign::Right => layout_box.right() - ink_w,
    };
    let leading = ((line_height - 1.0) * size * 0.5).max(0.0);
    let raw_h = est_h.max(size);
    let trim = leading.min((raw_h * 0.5 - 1.0).max(0.0));
    RectBox {
        x,
        y: layout_box.y + trim,
        width: ink_w,
        height: (raw_h - 2.0 * trim).max(size * 0.6),
    }
}

pub fn project_25d_corners(rect: RectBox, tr: &ResolvedTransform, t: f64) -> [f64; 8] {
    let [dx, dy] = tr.translate.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
    let [sx, sy] = tr.scale.as_ref().map(|a| a.eval(t)).unwrap_or([1.0, 1.0]);
    let rz = tr.rotation.as_ref().map(|a| a.eval(t)).unwrap_or(0.0).to_radians();
    let rx = tr.rotate_x.as_ref().map(|a| a.eval(t)).unwrap_or(0.0).to_radians();
    let ry = tr.rotate_y.as_ref().map(|a| a.eval(t)).unwrap_or(0.0).to_radians();
    let dz = tr.z.as_ref().map(|a| a.eval(t)).unwrap_or(0.0);
    let persp = tr.perspective.unwrap_or(1200.0).max(100.0);

    let ax = rect.x + rect.width * tr.anchor[0];
    let ay = rect.y + rect.height * tr.anchor[1];

    let corners = [
        [rect.x, rect.y],
        [rect.right(), rect.y],
        [rect.right(), rect.bottom()],
        [rect.x, rect.bottom()],
    ];

    let (cz, sz) = (rz.cos(), rz.sin());
    let (cx_r, sx_r) = (rx.cos(), rx.sin());
    let (cy_r, sy_r) = (ry.cos(), ry.sin());

    let mut out = [0.0; 8];
    for (i, [px0, py0]) in corners.into_iter().enumerate() {
        let lx = (px0 - ax) * sx;
        let ly = (py0 - ay) * sy;

        let x1 = lx * cz - ly * sz;
        let y1 = lx * sz + ly * cz;

        let y2 = y1 * cx_r;
        let z2 = y1 * sx_r;

        let x3 = x1 * cy_r + z2 * sy_r;
        let y3 = y2;
        let z3 = -x1 * sy_r + z2 * cy_r + dz;

        let denom = (1.0 - z3 / persp).max(0.05);
        out[i * 2] = ax + dx + x3 / denom;
        out[i * 2 + 1] = ay + dy + y3 / denom;
    }
    out
}

pub fn apply_transform_to_box(rect: RectBox, transform: Option<&ResolvedTransform>, t: f64) -> RectBox {
    let Some(tr) = transform else {
        return rect;
    };
    if tr.has_perspective_3d() {
        let pts = project_25d_corners(rect, tr, t);
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for i in 0..4 {
            let x = pts[i * 2];
            let y = pts[i * 2 + 1];
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        return RectBox {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
        };
    }
    let [dx, dy] = tr.translate.as_ref().map(|a| a.eval(t)).unwrap_or([0.0, 0.0]);
    let [sx, sy] = tr.scale.as_ref().map(|a| a.eval(t)).unwrap_or([1.0, 1.0]);
    let rot_deg = tr.rotation.as_ref().map(|a| a.eval(t)).unwrap_or(0.0);
    let skew_tan = tr
        .skew
        .as_ref()
        .map(|a| a.eval(t).to_radians().tan())
        .unwrap_or(0.0);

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

pub fn apply_ancestor_transforms(
    mut rect: RectBox,
    ancestors: &[(&ResolvedTransform, RectBox)],
    t: f64,
) -> RectBox {
    for &(tr, parent_rect) in ancestors.iter().rev() {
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
        rect = RectBox {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
        };
    }
    rect
}

pub fn path_ink_box(origin_box: RectBox, d: &str, stroke_width: f64) -> Option<RectBox> {
    let bytes = d.as_bytes();
    let mut i = 0usize;
    let skip_sep = |idx: &mut usize| {
        while *idx < bytes.len()
            && (bytes[*idx].is_ascii_whitespace() || bytes[*idx] == b',')
        {
            *idx += 1;
        }
    };
    let read_num = |idx: &mut usize| -> Option<f64> {
        skip_sep(idx);
        let start = *idx;
        if *idx < bytes.len() && (bytes[*idx] == b'+' || bytes[*idx] == b'-') {
            *idx += 1;
        }
        let mut has_digit = false;
        while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
            has_digit = true;
            *idx += 1;
        }
        if *idx < bytes.len() && bytes[*idx] == b'.' {
            *idx += 1;
            while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
                has_digit = true;
                *idx += 1;
            }
        }
        if !has_digit {
            *idx = start;
            return None;
        }
        if *idx < bytes.len() && (bytes[*idx] == b'e' || bytes[*idx] == b'E') {
            let exp_start = *idx;
            *idx += 1;
            if *idx < bytes.len() && (bytes[*idx] == b'+' || bytes[*idx] == b'-') {
                *idx += 1;
            }
            let mut exp_digits = false;
            while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
                exp_digits = true;
                *idx += 1;
            }
            if !exp_digits {
                *idx = exp_start;
            }
        }
        std::str::from_utf8(&bytes[start..*idx]).ok()?.parse().ok()
    };
    let read_flag = |idx: &mut usize| -> Option<f64> {
        skip_sep(idx);
        if *idx < bytes.len() && (bytes[*idx] == b'0' || bytes[*idx] == b'1') {
            let v = if bytes[*idx] == b'1' { 1.0 } else { 0.0 };
            *idx += 1;
            Some(v)
        } else {
            None
        }
    };

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut push_pt = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    let mut cmd: Option<u8> = None;
    let mut cx = 0.0_f64;
    let mut cy = 0.0_f64;
    let mut sx = 0.0_f64;
    let mut sy = 0.0_f64;

    loop {
        skip_sep(&mut i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = Some(bytes[i]);
            i += 1;
        }
        let Some(c) = cmd else {
            break;
        };
        match c {
            b'Z' | b'z' => {
                cx = sx;
                cy = sy;
                cmd = None;
            }
            b'M' | b'm' => {
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else {
                    break;
                };
                if c == b'm' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                sx = cx;
                sy = cy;
                push_pt(cx, cy);
                cmd = Some(if c == b'm' { b'l' } else { b'L' });
            }
            b'L' | b'l' | b'T' | b't' => {
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else {
                    break;
                };
                if c.is_ascii_lowercase() {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                push_pt(cx, cy);
            }
            b'H' | b'h' => {
                let Some(x) = read_num(&mut i) else {
                    break;
                };
                cx = if c == b'h' { cx + x } else { x };
                push_pt(cx, cy);
            }
            b'V' | b'v' => {
                let Some(y) = read_num(&mut i) else {
                    break;
                };
                cy = if c == b'v' { cy + y } else { y };
                push_pt(cx, cy);
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) else {
                    break;
                };
                if c == b'c' {
                    push_pt(cx + x1, cy + y1);
                    push_pt(cx + x2, cy + y2);
                    cx += x;
                    cy += y;
                } else {
                    push_pt(x1, y1);
                    push_pt(x2, y2);
                    cx = x;
                    cy = y;
                }
                push_pt(cx, cy);
            }
            b'S' | b's' | b'Q' | b'q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) else {
                    break;
                };
                if c.is_ascii_lowercase() {
                    push_pt(cx + x1, cy + y1);
                    cx += x;
                    cy += y;
                } else {
                    push_pt(x1, y1);
                    cx = x;
                    cy = y;
                }
                push_pt(cx, cy);
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(_rot), Some(_large), Some(_sweep), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_flag(&mut i),
                    read_flag(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) else {
                    break;
                };
                let (px, py) = (cx, cy);
                if c == b'a' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                push_pt(cx, cy);
                let mx = (px + cx) * 0.5;
                let my = (py + cy) * 0.5;
                let arx = rx.abs();
                let ary = ry.abs();
                push_pt(mx - arx, my - ary);
                push_pt(mx + arx, my + ary);
            }
            _ => break,
        }
    }

    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    let pad = (stroke_width * 0.5).max(0.0);
    Some(RectBox {
        x: origin_box.x + min_x - pad,
        y: origin_box.y + min_y - pad,
        width: (max_x - min_x + 2.0 * pad).max(1.0),
        height: (max_y - min_y + 2.0 * pad).max(1.0),
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn within(est: f64, real: f64, tol: f64) -> bool {
        ((est - real) / real).abs() <= tol
    }

    #[test]
    fn calibrated_widths_match_uf_measure() {
        let cases = [
            ("Entrada libre", "ultrafast:display", 58.0, 400.0, 336.0),
            ("Entrada libre", "ultrafast:display", 58.0, 700.0, 363.6),
            ("Visitas guiadas", "ultrafast:display", 58.0, 400.0, 378.3),
            ("MAQUETAS · PLANOS · FOTO", "ultrafast:mono", 20.0, 400.0, 288.0),
            ("MAQUETAS · PLANOS · FOTO", "ultrafast:sans", 20.0, 700.0, 275.3),
        ];
        for (text, font, size, weight, real) in cases {
            let est = measure_line_width(text, Some(font), size, weight, 0.0);
            assert!(within(est, real, 0.08), "{text} {font} {weight}: est {est:.1} vs real {real}");
        }
    }

    #[test]
    fn narrow_and_wide_letters_are_measured_per_glyph() {
        let cases = [
            ("Drink it in 12 minutes", "ultrafast:sans", 36.0, 400.0, 344.1),
            ("Drink it in 12 minutes", "ultrafast:sans", 36.0, 700.0, 367.8),
            ("Drink it in 12 minutes", "ultrafast:display", 20.0, 400.0, 200.4),
            ("Drink it in 12 minutes", "ultrafast:display", 150.0, 700.0, 1319.7),
            ("Drink it in 12 minutes", "ultrafast:serif", 36.0, 400.0, 261.6),
            ("Drink it in 12 minutes", "ultrafast:wide", 72.0, 900.0, 962.1),
            ("Drink it in 12 minutes", "ultrafast:mono", 36.0, 400.0, 475.2),
        ];
        for (text, font, size, weight, real) in cases {
            let est = measure_line_width(text, Some(font), size, weight, 0.0);
            assert!(est >= real, "{font} {size} {weight}: est {est:.1} < real {real}");
            assert!(within(est, real, 0.035), "{font} {size} {weight}: est {est:.1} vs real {real}");
        }
    }

    #[test]
    fn entrada_libre_stays_on_one_line() {
        let lines = estimate_line_count("Entrada libre", Some("ultrafast:display"), 58.0, 1.1, 380.0, 0.0, 400.0);
        assert_eq!(lines, 1);
        let lines = estimate_line_count("Visitas guiadas", Some("ultrafast:display"), 58.0, 1.1, 420.0, 0.0, 400.0);
        assert_eq!(lines, 1);
        let lines = estimate_line_count("MAQUETAS · PLANOS · FOTO", Some("ultrafast:mono"), 20.0, 1.3, 320.0, 0.0, 400.0);
        assert_eq!(lines, 1);
        let (w, h) = estimate_text_bounds_for_font("Entrada libre", Some("ultrafast:display"), 58.0, 1.1, 380.0, 0.0, 400.0);
        assert!(w < 380.0 && w > 320.0);
        assert!((h - 58.0 * 1.1).abs() < 1e-6);
    }

    #[test]
    fn long_text_still_wraps() {
        let lines = estimate_line_count(
            "Entrada libre para todas las visitas guiadas del museo",
            Some("ultrafast:display"),
            58.0,
            1.1,
            380.0,
            0.0,
            400.0,
        );
        assert!(lines >= 4);
    }

    #[test]
    fn font_classes_resolve_aliases_and_families() {
        assert_eq!(font_class(Some("ultrafast:display")), FontClass::Display);
        assert_eq!(font_class(Some("ultrafast:serif")), FontClass::Serif);
        assert_eq!(font_class(Some("ultrafast:sans")), FontClass::Sans);
        assert_eq!(font_class(Some("ultrafast:mono")), FontClass::Mono);
        assert_eq!(font_class(Some("ultrafast:wide")), FontClass::Wide);
        assert_eq!(font_class(Some("Instrument Serif")), FontClass::Serif);
        assert_eq!(font_class(Some("Geist Mono")), FontClass::Mono);
        assert_eq!(font_class(None), FontClass::Sans);
    }

    #[test]
    fn bundled_fonts_lists_the_five_ultrafast_faces() {
        let fonts = bundled_fonts();
        let find = |alias: &str| fonts.iter().find(|f| f.alias == alias).unwrap().family.clone();
        assert_eq!(fonts.len(), 5);
        assert_eq!(find("ultrafast:display"), "Fraunces");
        assert_eq!(find("ultrafast:serif"), "Instrument Serif");
        assert_eq!(find("ultrafast:sans"), "Geist");
        assert_eq!(find("ultrafast:mono"), "Geist Mono");
        assert_eq!(find("ultrafast:wide"), "Unbounded");
        let json = serde_json::to_string(&fonts).unwrap();
        let back: Vec<FontInfo> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, fonts);
    }

    #[test]
    fn ink_box_trims_line_height_air() {
        let b = RectBox { x: 0.0, y: 100.0, width: 300.0, height: 58.0 * 1.4 };
        let ink = text_ink_box(b, 58.0, 1.4);
        assert!((ink.y - (100.0 + 58.0 * 0.2)).abs() < 1e-6);
        assert!((ink.height - 58.0).abs() < 1e-6);
        let tight = text_ink_box(b, 58.0, 0.9);
        assert_eq!(tight, b);
    }
}
