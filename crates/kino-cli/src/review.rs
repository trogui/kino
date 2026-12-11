use crate::{eval_cli_time, parent_dir};
use anyhow::{Result, bail};
use kino_backend_ultrafast::UltrafastBackend;
use kino_core::{Backend, RenderResult, Scene, SheetOptions};
use kino_core::{
    CheckReport, ResolvedAnim, ResolvedContent, ResolvedNode, ResolvedScene, ResolvedShot,
    TransitionKind, captions::caption_time_span, scene::ResolvedCamera,
};
use std::collections::BTreeSet;
use std::path::Path;

fn transition_duration(shot: &ResolvedShot) -> f64 {
    shot.transition
        .as_ref()
        .filter(|t| t.kind != TransitionKind::Cut)
        .map_or(0.0, |t| t.duration.unwrap_or(0.5).clamp(0.0, shot.duration))
}

fn transition_times(scene: &ResolvedScene, pair: &str, count: usize) -> Result<Vec<f64>> {
    let Some((from, to)) = pair.split_once(':') else {
        bail!("expected consecutive shot IDs, for example intro:demo");
    };
    let mut shots = scene.shots.iter().filter(|s| !s.over);
    let Some(first) = shots.find(|s| s.id == from) else {
        bail!("unknown shot `{from}`")
    };
    let Some(next) = shots.next().filter(|s| s.id == to) else {
        bail!("expected consecutive shots, got `{pair}`");
    };
    let frame = 1.0 / scene.canvas.fps;
    if (first.start + first.duration - next.start).abs() > 0.0001 {
        bail!("shots `{pair}` do not share a boundary");
    }
    let duration = transition_duration(next);
    let pad = if duration == 0.0 { 0.15 } else { frame };
    let start = (next.start - pad).max(0.0);
    let end = (next.start + duration + pad).min((scene.canvas.duration - frame).max(0.0));
    if end < start {
        bail!("transition outside the scene");
    }
    if count == 1 {
        return Ok(vec![(start + end) / 2.0]);
    }
    Ok((0..count)
        .map(|i| start + (end - start) * i as f64 / (count - 1) as f64)
        .collect())
}

fn text_times(scene: &ResolvedScene, nodes: &[ResolvedNode], offset: f64, times: &mut Vec<f64>) {
    for node in nodes.iter().filter(|n| !n.hidden) {
        let (start, end) = match &node.content {
            ResolvedContent::Group { children, .. } => {
                text_times(scene, children, offset, times);
                continue;
            }
            ResolvedContent::Text { .. } => (node.time_in, node.time_out),
            ResolvedContent::Captions { words, src, .. } => {
                let raw = words
                    .as_deref()
                    .or_else(|| scene.caption_sources.get(src.as_ref()?).map(String::as_str));
                raw.and_then(caption_time_span)
                    .unwrap_or((node.time_in, node.time_out))
            }
            _ => continue,
        };
        let inset = 0.1_f64.min((end - start) / 2.0);
        times.extend([offset + start + inset, offset + end - inset]);
    }
}

fn peak_zoom(camera: Option<&ResolvedCamera>, offset: f64, times: &mut Vec<f64>) {
    if let Some(ResolvedAnim::Keys(keys)) = camera.and_then(|c| c.zoom.as_ref()) {
        if let Some(key) = keys.iter().max_by(|a, b| a.v.total_cmp(&b.v)) {
            times.push(offset + key.t);
        }
    }
}

fn auto_times(scene: &ResolvedScene, report: &CheckReport, limit: usize) -> Vec<f64> {
    let fps = scene.canvas.fps;
    let duration = scene.canvas.duration;
    let diagnostics: Vec<_> = report.diagnostics.iter().filter_map(|d| d.time).collect();
    let mut key_times = Vec::new();
    let mut text = Vec::new();
    for &click in &scene.click_times {
        key_times.extend([click - 0.05, click, click + 0.15]);
    }
    peak_zoom(scene.camera.as_ref(), 0.0, &mut key_times);
    for shot in &scene.shots {
        peak_zoom(shot.camera.as_ref(), shot.start, &mut key_times);
        if shot.start > 0.0 {
            key_times.push(shot.start + transition_duration(shot) / 2.0);
        }
        text_times(scene, &shot.nodes, shot.start, &mut text);
    }
    text_times(scene, &scene.nodes, 0.0, &mut text);
    text_times(scene, &scene.hud, 0.0, &mut text);

    // Deduplicate on the frame grid. Spread a limited budget across the whole timeline.
    let last = (duration * fps).ceil().max(1.0) as u64 - 1;
    let mut selected = BTreeSet::new();
    for times in [diagnostics, key_times, text] {
        let frames: BTreeSet<_> = times
            .into_iter()
            .filter(|t| *t >= 0.0 && *t <= duration)
            .map(|t| ((t * fps).round() as u64).min(last))
            .collect();
        let candidates: Vec<_> = frames.difference(&selected).copied().collect();
        let count = candidates.len().min(limit - selected.len());
        for i in 0..count {
            selected.insert(candidates[(2 * i + 1) * candidates.len() / (2 * count)]);
        }
    }
    if selected.len() < limit.min(9) {
        let n = limit.min(9) - selected.len();
        for i in 0..n {
            selected.insert(((i as f64 + 0.5) * duration * fps / n as f64) as u64);
        }
    }
    selected
        .into_iter()
        .map(|frame| frame as f64 / fps)
        .collect()
}

pub fn explicit_times<'a>(scene: &Scene, parts: impl Iterator<Item = &'a str>) -> Result<Vec<f64>> {
    let times = parts
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| eval_cli_time(p, scene))
        .collect::<Result<Vec<_>>>()?;
    if times.is_empty() {
        bail!("expected at least one time");
    }
    Ok(times)
}

#[derive(serde::Serialize)]
pub struct SheetResult {
    #[serde(flatten)]
    pub render: RenderResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    times: Option<Vec<f64>>,
}

pub fn render_sheet(
    scene: &ResolvedScene,
    path: &Path,
    out: &Path,
    times: Option<Vec<f64>>,
    frames: Option<usize>,
    columns: Option<usize>,
) -> Result<SheetResult> {
    let options = SheetOptions {
        count: times.as_ref().map_or(frames.unwrap_or(9), Vec::len),
        times,
        columns,
        base_dir: parent_dir(path),
    };
    let render = UltrafastBackend::discover().render_sheet(scene, out, &options)?;
    Ok(SheetResult {
        render,
        times: options.times,
    })
}

pub fn select_times(
    scene: &ResolvedScene,
    report: &CheckReport,
    review: Option<&str>,
    transition: Option<&str>,
    frames: Option<usize>,
) -> Result<Option<Vec<f64>>> {
    if scene.canvas.fps <= 0.0 || scene.canvas.duration <= 0.0 {
        bail!("review requires positive fps and duration");
    }
    match (review, transition) {
        (Some(_), Some(_)) => bail!("choose review or transition"),
        (Some("auto"), None) => Ok(Some(auto_times(scene, report, frames.unwrap_or(24)))),
        (Some(_), None) => bail!("expected review mode auto"),
        (None, Some(pair)) => Ok(Some(transition_times(scene, pair, frames.unwrap_or(9))?)),
        (None, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_core::{Scene, check_scene, resolve_scene};
    use serde_json::json;

    fn example() -> (ResolvedScene, CheckReport) {
        let scene: Scene = serde_json::from_value(json!({
            "canvas":{"width":640,"height":360,"duration":5,"fps":60},
            "shots":[
                {"id":"opening","duration":2,"nodes":[]},
                {"id":"demo","duration":3,"transition":{"kind":"push","duration":0.5},
                 "camera":{"zoom":[{"t":0,"v":1},{"t":2,"v":2},{"t":3,"v":1}]},
                 "nodes":[
                    {"type":"pointer","id":"cursor","clicks":[{"t":1}]},
                    {"type":"text","text":"Demo","in":1.5,"out":2.5}
                ]}
            ]
        }))
        .unwrap();
        (resolve_scene(&scene).unwrap(), check_scene(&scene))
    }

    #[test]
    fn auto_review_uses_global_times_for_shot_events() {
        let (scene, report) = example();
        let times = auto_times(&scene, &report, 24);
        for expected in [2.25, 2.95, 3.0, 3.15, 3.6, 4.0, 4.4] {
            assert!(times.contains(&expected), "missing {expected} in {times:?}");
        }
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(times.iter().all(|t| (0.0..5.0).contains(t)));
        assert_eq!(auto_times(&scene, &report, 3).len(), 3);
    }

    #[test]
    fn timed_diagnostic_has_priority_in_a_small_sheet() {
        let (scene, mut report) = example();
        report.diagnostics = vec![kino_core::Diagnostic {
            severity: kino_core::Severity::Warning,
            code: "text_overlap".into(),
            time: Some(1.25),
            message: String::new(),
            json_pointer: String::new(),
            node_id: None,
            fix_hint: None,
        }];
        assert_eq!(auto_times(&scene, &report, 1), [1.25]);
    }

    #[test]
    fn transition_sheet_covers_both_sides_and_rejects_reversed_order() {
        let (scene, _) = example();
        let times = transition_times(&scene, "opening:demo", 3).unwrap();
        assert!(times[0] < 2.0 && times[2] > 2.5);
        assert_eq!(times[1], 2.25);
        assert!(transition_times(&scene, "demo:opening", 3).is_err());
    }
}
