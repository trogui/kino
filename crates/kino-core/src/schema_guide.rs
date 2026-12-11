use crate::sfx::sfx_catalog_by_use;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const LEGEND: &[(&str, &str)] = &[
    ("time", "seconds (1.5), negative seconds (-0.5, before t=0 for motion already underway at a cut), or \"@marker + 0.3s\". `@in`/`@out` are the node's own window. Inside a shot, 0 is the start of that shot"),
    ("keys", "[{\"t\": time, \"v\": value, \"ease\": ease}, ...]. `ease` shapes the move that STARTS at its key, so put it on the earlier key; on the last key it does nothing"),
    ("ease", "linear (default), hold, snappy, heavy_settle, snap_overshoot, whip, whip_in, spring, on_twos, on_threes, in_|out_|in_out_ + quad|cubic|sine|expo|back, out_elastic, out_bounce, {\"bezier\": [x1,y1,x2,y2]}, {\"spring\": [damping, cycles]}, {\"steps\": n}"),
    ("color", "#rgb, #rrggbb or #rrggbbaa. CSS names do not work"),
    ("paint", "color, or {\"kind\": \"linear|radial|conic\", \"angle\": degrees (180 = top to bottom, 90 = left to right), \"stops\": [{\"at\": 0..1, \"color\": color}]}"),
    ("node", "any node; see topic `nodes`"),
];

const NOTES: &[(&str, &str)] = &[
    ("Node.id", "unique name, used by check, inspect, masks and camera.follow"),
    ("Node.in", "when the node appears"),
    ("Node.out", "when it disappears; omit to keep it until the end"),
    ("Node.box", "px from the top left of the canvas; inside a flex group, x and y are ignored. Omit width and height on text and groups to fit the content"),
    ("Node.opacity", "0..1"),
    ("Node.depth", "parallax with a moving camera: 0 fixed, <1 far, 1 subject, >1 near"),
    ("Node.mask", "{\"mode\", \"node\"}: shows this node only where `node` is. `node.box` uses canvas coordinates (not relative to this node); omit `x`/`y`/`width`/`height` to match this node's box"),
    ("Node.hidden", "not drawn, but usable as a gpu input"),
    ("TransformSpec.translate", "px, added to the box position"),
    ("TransformSpec.scale", "1 = full size; [x, y] for bars and wipes"),
    ("TransformSpec.rotation", "degrees"),
    ("TransformSpec.anchor", "fixed point of scale and rotation, 0..1 of the box: [0.5, 1] grows up from the bottom"),
    ("TransformSpec.perspective", "px, for rotate_x, rotate_y and z"),
    ("LayoutSpec.padding", "px: all, [vertical, horizontal] or [top, right, bottom, left]"),
    ("LayoutSpec.columns", "for display grid"),
    ("group.layout", "flex or grid for the children; omit to place them with their own box, relative to the group"),
    ("group.clip", "hides what leaves the box"),
    ("text.text", "\\n breaks lines, *stars* emphasize"),
    ("text.font", "ultrafast:sans|display|serif|mono|wide, an installed family, or a .ttf/.otf path"),
    ("text.size", "px"),
    ("text.line_height", "multiple of size"),
    ("text.tracking", "extra px between letters"),
    ("text.number", "animated value shown instead of `text`, with decimals, prefix and suffix: use it for counters"),
    ("text.reveal", "letters shown so far, as a count: animate 0 to the text length"),
    ("text.scramble", "0 = random characters, 1 = the real text"),
    ("text.glyphs", "per-letter entrance; key times count from each letter's own start"),
    ("text.on_path", "SVG path data the text follows"),
    ("text.skim", "true = label nobody must read; skips the reading-time check"),
    ("GlyphAnimSpec.stagger", "seconds between letters"),
    ("GlyphAnimSpec.order", "forward, reverse, center or random"),
    ("path.d", "SVG path data, in px from the top left of `box`. Use `to` + `morph` to morph into another shape"),
    ("path.to", "target SVG path data to morph toward; separate multiple shapes with `|`"),
    ("path.morph", "0 = `d`, 1 = first shape in `to`, 2 = second, ...; animate with keys to morph"),
    ("path.trim_start", "0..1 of the line"),
    ("path.trim_end", "0..1 of the line: animate 0 to 1 to draw it"),
    ("image.src", "path relative to the scene file"),
    ("video.src", "path relative to the scene file"),
    ("video.trim_in", "seconds skipped at the start of the file"),
    ("video.time", "keys of source seconds, for time remapping"),
    ("use.def", "name in top-level `defs`"),
    ("use.vars", "values for {{name}} inside the def"),
    ("repeat.def", "name in top-level `defs`, or give `template` inline"),
    ("repeat.items", "one copy for each item; use {{item.field}}, {{i}} and {{count}} inside the def"),
    ("repeat.stagger", "seconds added to every time of each next copy; write key times relative to @in"),
    ("pointer.style", "arrow, dot, ring, crosshair, hand, or none"),
    ("pointer.events", "clip name from events_file. The cursor follows the captured clicks and maps itself onto the video of that clip, wherever the video is"),
    ("pointer.click_sfx", "sfx preset for each captured click; keep it quiet"),
    ("window_frame.chrome", "macos (default), macos_mono, windows, minimal, or none"),
    ("window_frame.box", "includes the title bar (38 px), so use video height + 38"),
    ("window_frame.children", "placed below the title bar"),
    ("captions.words", "[{\"word\": \"Why\", \"start\": 0.3, \"end\": 0.6}, ...], or text with one line per word: \"0.3 0.6 Why\\n0.6 1.0 bread\". Times are scene seconds. Pages automatically break at sentence ends, >=0.45s pauses, and separate SRT/VTT cues, and balance to avoid single-word orphan pages"),
    ("captions.src", "word JSON, .srt or .vtt file, instead of words"),
    ("captions.style", "karaoke (default), pop, reveal or plain"),
    ("captions.background", "box behind the words; set it when captions play over video or images"),
    ("captions.safe", "none, auto, social or margin: area the words are kept inside, even if that moves them away from `box`. Default: none with a box position, auto without one"),
    ("captions.linger", "seconds a page stays after its last word, default 0.6; use 0 when another captions node follows"),
    ("spotlight.target", "name from targets_file, or [x, y, width, height]; everything else is dimmed"),
    ("code.type_speed", "characters per second; 0 shows all"),
    ("code.highlight", "lines, such as \"2,5-7\""),
    ("gpu.op", "an op of the ultrafast engine; query topic `gpu` for the list and `gpu:<op>` (e.g. `gpu:render3d`, `gpu:mesh`) for exact params and ports"),
    ("gpu.params", "op parameters; animated values accept kino keyframes `[{\"t\": \"@marker\", \"v\": ..., \"ease\": \"heavy_settle\"}]` or `{\"keys\": [...]}` (markers and kino eases resolve automatically)"),
    ("Canvas.duration", "seconds; with shots, cover the end of the last shot"),
    ("scene.vars", "any values; use {{name}} anywhere"),
    ("scene.markers", "named times, such as {\"hit\": 1.2, \"end\": \"@hit + 0.8s\"}"),
    ("scene.defs", "reusable nodes for `use` and `repeat`"),
    ("scene.nodes", "drawn in order, later on top"),
    ("scene.shots", "edited scenes with their own clock; use instead of `nodes`"),
    ("scene.hud", "nodes over all shots, not moved by the camera"),
    ("scene.events_file", "events.json from a capture"),
    ("scene.mix", "loudness, true_peak, and settings for each bus; see topic `audio`"),
    ("scene.audio", "optional, and most videos need none: add it when the user asks for sound, when the project has real audio (`src`), or for quiet clicks in a captured demo"),
    ("scene.sound_seed", "pin per-video SFX variation (integer or string) so a series shares identical preset character; omit to derive from scene structure"),
    ("ShotSpec.duration", "seconds; shots play one after the other"),
    ("ShotSpec.transition", "how this shot comes in"),
    ("ShotTransition.sfx", "optional sfx preset; most shot changes need no sound"),
    ("ShotTransition.direction", "degrees"),
    ("CameraSpec.pan", "px from the canvas center that the camera looks at: positive x moves the camera right (content shifts left), positive y moves the camera down (content shifts up)"),
    ("CameraSpec.zoom", "1 = full frame"),
    ("CameraSpec.frame", "camera keys that fit a target in the screen. Targets named in a capture follow the video of their clip"),
    ("CameraFrameKey.padding", "px around the target; defaults to 80, or 0 when the target covers the full canvas"),
    ("CameraFrameKey.clamp_to_canvas", "true keeps the framed view inside the canvas when zoomed in so no void shows outside the edges"),
    ("CameraSpec.drift", "slow handheld movement"),
    ("CameraFollowSpec.pointer", "id of a pointer node"),
    ("CameraFollowSpec.zoom", "zoom between clicks; use keys to open and close wide"),
    ("CameraFollowSpec.click_zoom", "zoom on each click"),
    ("CameraFollowSpec.click_hold", "seconds, default 1.1"),
    ("CameraFollowSpec.dead_zone", "px the cursor can move before the camera does, default 110"),
    ("CameraFollowSpec.smoothing", "seconds, default 0.32"),
    ("AudioTrack.src", "file path, or use sfx"),
    ("AudioTrack.sfx", "built-in preset name or sculpted object; topic `sfx` lists presets and sculpting params. Synthetic, so use at most 3 quiet ones, or put them under real `src` audio"),
    ("AudioTrack.bus", "name of a bus in `mix`; sfx tracks default to `sfx`"),
    ("AudioTrack.trim_in", "seconds skipped at the start of the file"),
    ("AudioTrack.volume", "1 = as recorded"),
    ("AudioMixSpec.loudness", "LUFS; -14 or -16 for a mix with music or voice. With only a few effects, omit it or use -20 to -22, or they become too loud"),
    ("AudioMixSpec.true_peak", "dBTP, such as -1.5"),
    ("AudioDuckSpec.under", "bus that makes this one quieter"),
    ("AudioDuckSpec.by", "dB"),
];

fn note(owner: &str, field: &str) -> Option<&'static str> {
    let key = format!("{owner}.{field}");
    NOTES.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn ref_name(schema: &Value) -> Option<&str> {
    schema.get("$ref")?.as_str()?.strip_prefix("#/definitions/")
}

fn type_label(schema: &Value, defs: &Map<String, Value>, used: &mut BTreeSet<String>) -> String {
    if let Some(name) = ref_name(schema) {
        return match name {
            "TimeSpec" => "time".to_string(),
            "FillSpec" => "paint".to_string(),
            "Node" => "node".to_string(),
            "Ease" => "ease".to_string(),
            "TargetRect" => "target name | [x, y, width, height]".to_string(),
            "TargetsFileSpec" => "path | [path]".to_string(),
            "PaddingSpec" => "number | [number]".to_string(),
            "ScaleValue" => "number | [x, y]".to_string(),
            "Anim_for_double" => "number | keys".to_string(),
            "Anim_for_Array_size_2_of_double" => "[x, y] | keys".to_string(),
            "Anim_for_ScaleValue" => "number | [x, y] | keys".to_string(),
            _ => {
                if let Some(values) = defs.get(name).and_then(|d| d.get("enum")).and_then(Value::as_array) {
                    return values.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("|");
                }
                used.insert(name.to_string());
                name.to_string()
            }
        };
    }
    for key in ["anyOf", "oneOf", "allOf"] {
        if let Some(arr) = schema.get(key).and_then(Value::as_array) {
            let parts: Vec<String> = arr
                .iter()
                .filter(|s| s.get("type").and_then(Value::as_str) != Some("null"))
                .map(|s| type_label(s, defs, used))
                .collect();
            return parts.join(" | ");
        }
    }
    let kind = match schema.get("type") {
        Some(Value::String(s)) => s.as_str(),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).find(|s| *s != "null").unwrap_or("any"),
        _ => "any",
    };
    match kind {
        "array" => {
            let item = schema.get("items").map(|i| type_label(i, defs, used)).unwrap_or_else(|| "any".to_string());
            match schema.get("maxItems").and_then(Value::as_u64) {
                Some(n) => format!("[{}]", vec![item; n as usize].join(", ")),
                None => format!("[{item}]"),
            }
        }
        "object" => match schema.get("additionalProperties") {
            Some(v) if v.is_object() => format!("{{name: {}}}", type_label(v, defs, used)),
            _ => "{name: any}".to_string(),
        },
        "boolean" => "bool".to_string(),
        other => other.to_string(),
    }
}

pub(crate) fn fields(
    owner: &str,
    schema: &Value,
    defs: &Map<String, Value>,
    used: &mut BTreeSet<String>,
) -> Value {
    let mut out = Map::new();
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Value::Object(out);
    };
    for (name, prop) in props {
        if name == "type" && prop.get("enum").is_some() {
            continue;
        }
        let mut label = type_label(prop, defs, used);
        let is_color = name.contains("color")
            || matches!(
                (owner, name.as_str()),
                ("pointer", "fill" | "stroke") | ("captions", "highlight" | "spoken" | "highlight_background" | "background")
                    | ("qr", "fg" | "bg") | ("spotlight", "dim") | ("path", "fill")
            );
        if is_color && label == "string" {
            label = "color".to_string();
        }
        if let Some(d) = prop.get("default").filter(|d| !d.is_null() && **d != json!([]) && **d != json!(false) && **d != json!("")) {
            label.push_str(&format!(" = {}", d.as_str().map(str::to_string).unwrap_or_else(|| d.to_string().trim_end_matches(".0").to_string())));
        }
        if required.contains(&name.as_str()) {
            label.push_str(", required");
        }
        if let Some(n) = note(owner, name) {
            label.push_str(&format!(" - {n}"));
        }
        out.insert(name.clone(), json!(label));
    }
    Value::Object(out)
}

pub(crate) fn types(mut queue: BTreeSet<String>, skip: &[&str], defs: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    let mut seen: BTreeSet<String> = skip.iter().map(|s| s.to_string()).collect();
    while let Some(name) = queue.pop_first() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some(def) = defs.get(&name) else { continue };
        let mut used = BTreeSet::new();
        let value = match def.get("oneOf").and_then(Value::as_array) {
            Some(variants) => {
                let mut map = Map::new();
                for v in variants {
                    if let Some(tag) = v.pointer("/properties/type/enum/0").and_then(Value::as_str) {
                        map.insert(tag.to_string(), fields(&name, v, defs, &mut used));
                    }
                }
                Value::Object(map)
            }
            None => fields(&name, def, defs, &mut used),
        };
        queue.extend(used);
        out.insert(name, value);
    }
    Value::Object(out)
}

pub(crate) fn legend() -> Value {
    Value::Object(LEGEND.iter().map(|(k, v)| (k.to_string(), json!(v))).collect())
}

pub(crate) fn example(topic: &str) -> Option<Value> {
    let parse = |raw: &str| serde_json::from_str::<Value>(raw).unwrap_or(Value::Null);
    match topic {
        "example" => Some(json!({
            "topic": "example",
            "about": "Counters, growing bars, one `def` repeated with a stagger, and a pill that fits its text. It is silent on purpose. Topics `example:demo` and `example:captions` have more.",
            "sounds": {
                "rule": "Silent is the default: this scene has no `audio`. Add sound only when the user asks for it, when the project has real audio (music, voice or recordings as `src`), or for quiet clicks in a captured demo. You cannot hear the render, and synthetic sounds over silence often sound cheap: toy notes (`marimba`, `kalimba`, `harp_pluck`), noise brushes (`cloth_brush`, `paper_rustle`), hums (`tape_hum`) and chains of clicks. If the video needs effects, use at most 3 quiet ones (`gain_db` -8 or lower) on the main moments, chosen from what the video shows, or put them 10 to 18 dB under real music or voice. Do not reuse `pop`, `whoosh` and `chime` by habit. With only a few effects, leave out `mix.loudness` or use -20 to -22. Topic `sfx` has durations/peaks and the controls.",
                "if_needed": [{ "sfx": "ratchet", "in": "@bars", "pitch": -3, "gain_db": -10 }],
                "presets": sfx_catalog_by_use().into_iter().map(|g| (g.use_group.to_string(), json!(g.presets))).collect::<Map<String, Value>>(),
            },
            "scene": parse(include_str!("guide/basic.kino.json")),
        })),
        "example:demo" => Some(json!({
            "topic": "example:demo",
            "about": "A product demo from a real web page. Save `capture` as capture.json, run the capture action with it (kino_utils {\"action\": \"capture\", \"spec\": \"capture.json\"} or `kino capture capture.json`), then render `scene` from the same folder. The only sound is a quiet tap on each real cursor click (`click_sfx`), and `mix` has no `loudness`, because loudness normalization makes a few quiet clicks too loud.",
            "capture": parse(include_str!("guide/demo.capture.json")),
            "scene": parse(include_str!("guide/demo.kino.json")),
        })),
        "example:captions" => Some(json!({
            "topic": "example:captions",
            "about": "A vertical video with word-by-word captions, a real music bed that ducks under the effects, and one sound that fits the subject (a bread crust). It needs your own music.wav. `loudness: -14` is right here because the mix has music.",
            "scene": parse(include_str!("guide/captions.kino.json")),
        })),
        _ => None,
    }
}
