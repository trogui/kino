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
    ("image.filter", "linear (default) or nearest (crisp pixel edges for pixel art, retro games, and terminal/UI close-ups; requires GPU)"),
    ("video.src", "path relative to the scene file"),
    ("video.filter", "linear (default) or nearest (crisp pixel edges for pixel art, retro games, and terminal/UI close-ups; requires GPU)"),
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
    ("gpu.op", "an op of the ultrafast engine; query topic `gpu` for the list and `gpu:<op>` or bare `<op>` (e.g. `shader`, `particles`, `bloom`, `render3d`) for exact params and ports"),
    ("gpu.params", "op parameters; animated values accept kino keyframes `[{\"t\": \"@marker\", \"v\": ..., \"ease\": \"heavy_settle\"}]` or `{\"keys\": [...]}` (markers and kino eases resolve automatically)"),
    ("gpu.inputs", "wire kino node ids or `\"$backdrop\"` to op ports; e.g. `{\"source\": \"<shader_id>\"}` for `bloom`/`grade`, or `{\"in0\": \"<node_id>\"}` for a downstream `shader` (read via `input(0, pos)` in Slang)"),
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

const KNOWN_GPU_OPS: &[&str] = &[
    "solid", "gradient", "shape", "checker", "noise", "image", "video", "path", "text", "shader",
    "opacity", "over", "blend", "composite", "mask", "mix", "adjust", "levels", "color_matrix",
    "lut", "invert", "tint", "threshold", "crop", "transform", "corner_pin", "wave", "twirl",
    "tile", "displace", "blur", "scene2d", "camera2d", "sequence", "group", "snap", "touch",
    "mesh", "light", "camera", "render3d", "pin3d", "swarm", "particles", "instances", "fluid",
    "feedback", "sky", "clouds", "stars", "fire", "smoke", "rain", "snowfall", "water", "raymarch",
    "transition", "block", "lottie", "code", "stack", "clip_camera", "captions", "svg", "audio",
    "toon", "relight", "light_pool", "cast_shadow", "moon", "milky_way", "aurora", "torch",
    "embers", "ripples", "splashes", "drip_curtain", "lightning", "spindrift", "breath", "frost",
    "mist", "steam", "rig", "drop_shadow", "glow", "vignette", "stroke_outline", "bloom", "grain",
    "aberration", "repeater", "chroma_key", "halftone", "glitch", "crt", "dot_matrix",
    "glass_pane", "marble", "starfield", "grade", "lens_flare", "light_leak", "film_look",
    "engrave",
];

const GPU_OP_ALIASES: &[(&str, &str)] = &[("text_particles", "swarm")];

pub(crate) fn resolve_gpu_op(raw: &str) -> Option<(&'static str, Option<&'static str>)> {
    if let Some(&(alias, target)) = GPU_OP_ALIASES.iter().find(|(a, _)| *a == raw) {
        return Some((target, Some(alias)));
    }
    KNOWN_GPU_OPS.iter().copied().find(|op| *op == raw).map(|op| (op, None))
}

pub(crate) fn gpu_op_note(op: &str) -> Option<&'static str> {
    match op {
        "shader" => Some("Write `float4 shade(float2 pos, float px)` in Slang; `kino` injects `srgb()`/`srgb3()` and expands `srgb(\"#HEX\")`. Read wired inputs with `input(0, pos)`..`input(3, pos)` via `inputs: {\"in0\": \"<id>\"}` (or `\"$backdrop\"`). Chain a shader into a downstream shader via `inputs: {\"in0\": \"<shader_id>\"}` or into `gpu:bloom` / `gpu:grade` via `inputs: {\"source\": \"<shader_id>\"}` (or attach `effects: [{\"type\": \"bloom\"}, {\"type\": \"grade\"}]` directly on the shader). Recipe: [{\"id\": \"fx\", \"type\": \"gpu\", \"op\": \"shader\", \"hidden\": true, \"params\": {\"code\": \"float4 shade(float2 pos, float px) { return float4(srgb(\\\"#0F172A\\\"), 1.0); }\"}}, {\"id\": \"lit\", \"type\": \"gpu\", \"op\": \"bloom\", \"inputs\": {\"source\": \"fx\"}, \"params\": {\"threshold\": 0.6, \"intensity\": 0.5}}, {\"id\": \"post\", \"type\": \"gpu\", \"op\": \"shader\", \"inputs\": {\"in0\": \"lit\"}, \"params\": {\"code\": \"float4 shade(float2 pos, float px) { return input(0, pos); }\"}}]. For particle effects, prefer native `gpu:particles` (emitters/bursts) and `gpu:swarm` (alias `text_particles`, particles assembling into text or SVG paths) over hand-coding particles in Slang."),
        "particles" => Some("Native deterministic GPU particle system (scrub anywhere). Key `rate` for bursts, use negative `emit_start` to pre-warm, or pass SVG path data to `emitter` to emit along shapes. For particles that assemble into text or logos, use `gpu:swarm` (alias `text_particles`)."),
        "swarm" => Some("Native text and path particle system (alias `text_particles`): particles assemble into `text` or SVG path `d` as `progress` animates 0..1. Set `count`, `scatter`, `turbulence`, `particle_size`, `color`, and `blend: \"add\"`."),
        "bloom" => Some("Wire a hidden node or Slang shader via `inputs: {\"source\": \"<shader_id>\"}` (or `\"$backdrop\"`), or attach `effects: [{\"type\": \"bloom\", \"threshold\": 0.6, \"intensity\": 0.5, \"radius\": 32}]` directly on the shader node."),
        "grade" => Some("Wire a hidden node or Slang shader via `inputs: {\"source\": \"<shader_id>\"}` (or `\"$backdrop\"`) with `look` (0..4) and `amount` (0..1), or attach `effects: [{\"type\": \"grade\", \"look\": 1, \"amount\": 0.6}]` directly on the node."),
        "mesh" => Some("`primitive: \"path\"` auto-centers each SVG path at (0,0,0) individually; offset multi-part marks by each path's SVG bbox center relative to the viewBox center divided by `units` (SVG Y-down -> 3D Y-up). Animated params accept kino keyframes, `@markers`, and kino named eases."),
        "render3d" => Some("Default 3D path (fast GPU rasterization). Wire a procedural equirectangular `shader` or image to `inputs.environment` for realistic metallic specular reflections. `pin3d.inputs.scene` automatically resolves to the raw unwrapped `render3d` node even if `effects` or `opacity` are applied."),
        "pin3d" => Some("Pins a `hidden: true` 2D kino node (`inputs.source`) to a 3D world point of a `render3d` node (`inputs.scene`). `kino check` validates typography and internal layout inside `pin3d` sources automatically."),
        "raymarch" => Some("Reserve for sculptural SDF / glossy reflection hero shots. `raymarch` has NO `motion_blur` param and inherits `canvas.motion_blur` (~8x slower): omit `canvas.motion_blur` (or set `shutter: 0`). `kino` injects `srgb()`/`srgb3()` and expands `srgb(\"#HEX\")`. Common Slang signatures: `sdBox(float3 p, float3 b, float r)`, `fbm3(float3 p, int oct)`. `pin3d` does not attach to `raymarch`."),
        _ => None,
    }
}

pub(crate) fn gpu_op_fallback_spec(op: &str) -> String {
    match op {
        "shader" => "## shader(in0, in1, in2, in3)\nagent-written Slang: float4 shade(float2 pos, float px)\n- `code`: text - Slang source defining shade()\n- `resolution`: number = 1\n- `u`: number[] / `u0`..`u15`: number\n- `motion_blur`: bool = false".to_string(),
        "particles" => "## particles(sprite)\ndeterministic particle system (closed form: scrub anywhere), drawn as sprites\n- `seed`, `rate`, `max`, `life`, `position`, `emitter_size`, `emitter`, `emitter_fill`, `direction`, `spread`, `speed`, `gravity`, `drag`, `size`, `color_start`, `color_end`, `shape`, `stretch`, `blend`, `emit_start`, `emit_end`".to_string(),
        "swarm" => "## swarm\nparticles that assemble into text (or a path) and scatter: progress 0..1\n- `text`, `d`, `font`, `weight`, `size`, `position`, `align`, `count`, `progress`, `stagger`, `scatter`, `origin`, `turbulence`, `particle_size`, `color`, `color_scatter`, `shimmer`, `stretch`, `seed`, `blend`".to_string(),
        "bloom" => "## bloom(source)\nlight bleeding from bright areas\n- `threshold`: number = 0.75\n- `intensity`: number = 0.6\n- `radius`: number = 32.0\n- `wide`: number = 0.3".to_string(),
        "grade" => "## grade(source)\ncolor grade looks 0..4\n- `look`: number = 0.0\n- `amount`: number = 1.0".to_string(),
        "render3d" => "## render3d(camera, environment, ...)\nGPU 3D scene rasterizer\n- `background`, `ambient`, `exposure`, `shadows`".to_string(),
        "raymarch" => "## raymarch\nSDF raymarching shader\n- `scene`, `camera`, `target`, `fov`, `u0`..`u15`".to_string(),
        other => format!("## {other}\nUltrafast GPU op `{other}`. Run `kino doctor --install` to inspect live params and defaults."),
    }
}
