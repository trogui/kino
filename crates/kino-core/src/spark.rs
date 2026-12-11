use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SparkConstraint {
    pub id: String,
    pub axis: String,
    pub title: String,
    pub rule: String,
    pub cost: u8,
    pub slots: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct SparkOptions {
    pub seed: u64,
    pub duration: Option<f64>,
    pub has_asset: bool,
    pub has_audio: bool,
    pub max_cost: u8,
    pub recent_ids: HashSet<String>,
    pub history_counts: HashMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparkPrompt {
    pub seed: u64,
    pub total_cost: u8,
    pub constraints: Vec<SparkConstraint>,
    pub slots: BTreeMap<String, String>,
}

struct RawConstraint {
    id: &'static str,
    axis: &'static str,
    title: &'static str,
    rule: &'static str,
    cost: u8,
    min_duration: f64,
    needs_asset: bool,
    needs_audio: bool,
    slots: &'static [(&'static str, &'static str)],
}

const CATALOG: &[RawConstraint] = &[
    RawConstraint {
        id: "C1",
        axis: "composition",
        title: "Asymmetric 70/30 Anchor",
        rule: "Pack primary visual mass into one 70% column and keep the opposite 30% open except one micro-index.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("framing", "asymmetric"), ("object.count", "multi")],
    },
    RawConstraint {
        id: "C2",
        axis: "composition",
        title: "Single Hero Monolith",
        rule: "Keep at most one focal object on screen at a time surrounded by at least 65% negative space.",
        cost: 2,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("object.count", "single"), ("framing", "sparse")],
    },
    RawConstraint {
        id: "C3",
        axis: "composition",
        title: "Edge-Bleed Crop",
        rule: "Push the largest typographic or geometric element past at least one canvas border so the frame crops it.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("framing", "bleed")],
    },
    RawConstraint {
        id: "C4",
        axis: "composition",
        title: "Split Diptych Tension",
        rule: "Divide the canvas into two unequal panes where one pane moves while the other holds completely still.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("framing", "diptych"), ("object.count", "multi")],
    },
    RawConstraint {
        id: "C5",
        axis: "composition",
        title: "Corner-Pinned Micro-Grid",
        rule: "Anchor functional labels to opposite outer corners with hairline structural rules and zero rounded cards.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("framing", "grid"), ("surface", "sharp")],
    },
    RawConstraint {
        id: "C6",
        axis: "composition",
        title: "Foreground/Background Depth",
        rule: "Separate a live textured or footage plane behind sharp masked foreground geometry with clear scale parallax.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: true,
        needs_audio: false,
        slots: &[("framing", "layered"), ("object.count", "multi")],
    },
    RawConstraint {
        id: "R1",
        axis: "rhythm",
        title: "Punctuated Stillness",
        rule: "Hold still for at least 1.0s before and after one violent sub-250ms whip transition.",
        cost: 2,
        min_duration: 3.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("transitions", "whip"), ("cadence", "smooth")],
    },
    RawConstraint {
        id: "R2",
        axis: "rhythm",
        title: "12fps On-Twos Print Cadence",
        rule: "Quantize foreground motion onto the global 12fps on_twos grid while keeping the background plane locked.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("cadence", "on_twos"), ("transitions", "stepped")],
    },
    RawConstraint {
        id: "R3",
        axis: "rhythm",
        title: "8fps On-Threes Posterized Cut",
        rule: "Drive graphic reveals on the global 8fps on_threes cadence with hard cuts and zero soft crossfades.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("cadence", "on_threes"), ("transitions", "hard")],
    },
    RawConstraint {
        id: "R4",
        axis: "rhythm",
        title: "Beat-Locked Staccato",
        rule: "Lock every entrance, camera punch, and accent pulse to extracted audio downbeats from kino beats.",
        cost: 2,
        min_duration: 3.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("transitions", "beat_locked"), ("cadence", "smooth")],
    },
    RawConstraint {
        id: "R5",
        axis: "rhythm",
        title: "Slow Build to Sudden Freeze",
        rule: "Escalate motion density toward a sharp climax at 65% duration, then freeze completely for the closing hold.",
        cost: 1,
        min_duration: 4.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("arc", "crescendo")],
    },
    RawConstraint {
        id: "R6",
        axis: "rhythm",
        title: "Elastic Weight Contrast",
        rule: "Pair one snappy_overshoot hero arrival with a long heavy_settle secondary element (duration ratio >= 3:1).",
        cost: 1,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("cadence", "smooth"), ("transitions", "elastic")],
    },
    RawConstraint {
        id: "K1",
        axis: "color",
        title: "High-Key Neutral + Single Chroma",
        rule: "Use a bright neutral ground (L* > 0.85), deep near-black ink, and one narrow-hue accent occupying under 15% of area.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("hue_model", "single_accent"), ("polarity", "light")],
    },
    RawConstraint {
        id: "K2",
        axis: "color",
        title: "Low-Key Complementary Pair",
        rule: "Use a deep low-key ground (L* < 0.18) with one high-luminance text ink and one warm/cool complementary accent; forbid violet-cyan neon.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("hue_model", "complementary"), ("polarity", "dark")],
    },
    RawConstraint {
        id: "K3",
        axis: "color",
        title: "Monochrome Tonal Ladder",
        rule: "Stay inside a single hue family using 4 distinct lightness steps separated by at least 0.20 in OKLab L.",
        cost: 2,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("hue_model", "monochrome")],
    },
    RawConstraint {
        id: "K4",
        axis: "color",
        title: "Duotone Overprint Multiply",
        rule: "Combine two contrasting inks over a light matte substrate using multiply blending so intersections create a third tone.",
        cost: 2,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("hue_model", "duotone"), ("polarity", "light")],
    },
    RawConstraint {
        id: "K5",
        axis: "color",
        title: "Achromatic + Single Rupture",
        rule: "Keep the entire opening purely achromatic greyscale and introduce one saturated color only at the narrative turn.",
        cost: 2,
        min_duration: 3.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("hue_model", "rupture")],
    },
    RawConstraint {
        id: "K6",
        axis: "color",
        title: "Mid-Tone Colored Substrate",
        rule: "Place both dark and light typography on a saturated mid-luminance colored ground (0.35 <= L* <= 0.65) instead of white or black.",
        cost: 2,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("hue_model", "mid_ground"), ("polarity", "mid")],
    },
    RawConstraint {
        id: "M1",
        axis: "camera",
        title: "Locked Architectural Tripod",
        rule: "Keep the camera completely locked at zoom 1.0 and let all spatial energy come strictly from masking and layout motion.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("camera", "locked")],
    },
    RawConstraint {
        id: "M2",
        axis: "camera",
        title: "Slow Continuous Dolly",
        rule: "Apply one uninterrupted slow camera zoom (1.0 -> 1.06) or lateral pan across the full duration with zero whip cuts.",
        cost: 1,
        min_duration: 3.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("camera", "dolly")],
    },
    RawConstraint {
        id: "M3",
        axis: "camera",
        title: "Impact Zoom Punch",
        rule: "Hold camera still until the focal beat, then fire one crisp zoom punch (+5-8%) with a heavy_settle recovery.",
        cost: 2,
        min_duration: 2.5,
        needs_asset: false,
        needs_audio: false,
        slots: &[("camera", "punch")],
    },
    RawConstraint {
        id: "M4",
        axis: "camera",
        title: "Aperture Mask Reveal",
        rule: "Open the main visual plane through an expanding geometric mask window rather than fading opacity.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("transitions", "mask"), ("camera", "dolly")],
    },
    RawConstraint {
        id: "M5",
        axis: "camera",
        title: "Tactile Optical Refraction",
        rule: "Layer a frosted refractive glass container over a moving graphic or shader backdrop (GPU-only).",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("surface", "glass")],
    },
    RawConstraint {
        id: "M6",
        axis: "camera",
        title: "Hard-Edge Zero-FX Purity",
        rule: "Use zero blur, zero glow, zero bloom, and zero drop shadows; rely purely on crisp geometry, contrast, and light grain.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("surface", "sharp")],
    },
    RawConstraint {
        id: "T1",
        axis: "typography",
        title: "Extreme Scale Ratio (>=4:1)",
        rule: "Contrast monumental display numerals or titles against micro uppercase annotations at a 4:1 or greater size ratio.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("type.hierarchy", "extreme")],
    },
    RawConstraint {
        id: "T2",
        axis: "typography",
        title: "Masked Baseline Wipe",
        rule: "Reveal primary headlines rising cleanly from behind an invisible baseline mask with zero opacity fade.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("text_timing", "masked")],
    },
    RawConstraint {
        id: "T3",
        axis: "typography",
        title: "Variable Weight Breathing",
        rule: "Animate font weight across at least 350 units (e.g. 350 -> 800) as the primary kinetic emphasis instead of scaling the box.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("text_timing", "weight")],
    },
    RawConstraint {
        id: "T4",
        axis: "typography",
        title: "Editorial Italic Contrast",
        rule: "Highlight exactly one pivot word per headline using an italic or contrasting serif face rather than colored badges.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("type.voice", "editorial")],
    },
    RawConstraint {
        id: "T5",
        axis: "typography",
        title: "Telemetry Decode & Counters",
        rule: "Drive numbers with animated numeric counters and short metadata headers with scramble decoding.",
        cost: 1,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("type.voice", "technical"), ("text_timing", "decode")],
    },
    RawConstraint {
        id: "T6",
        axis: "typography",
        title: "Curved Path Inscription",
        rule: "Set one secondary label or stamp along an orbital arc or circular SVG path using on_path.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("object.count", "multi")],
    },
    RawConstraint {
        id: "N1",
        axis: "narrative",
        title: "Visual-First Mute Opening",
        rule: "Open with pure motion geometry or footage for at least 1.0s before the first word appears on screen.",
        cost: 1,
        min_duration: 4.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("text_timing", "delayed")],
    },
    RawConstraint {
        id: "N2",
        axis: "narrative",
        title: "Stat-First Hook",
        rule: "Land the hero figure within the first 1.5s and use the remaining duration to unpack its context in staggered beats.",
        cost: 1,
        min_duration: 3.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("arc", "peak_hold")],
    },
    RawConstraint {
        id: "N3",
        axis: "narrative",
        title: "Three-Beat Escalation",
        rule: "Structure the timeline into 3 distinct temporal acts with progressively shorter durations before the final hold.",
        cost: 2,
        min_duration: 5.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("arc", "crescendo")],
    },
    RawConstraint {
        id: "N4",
        axis: "narrative",
        title: "Quiet Closing Tag",
        rule: "End by letting all kinetic elements settle, then reveal one quiet short closing line in a corner.",
        cost: 1,
        min_duration: 4.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("arc", "bookend")],
    },
    RawConstraint {
        id: "N5",
        axis: "narrative",
        title: "Before/After Split Reveal",
        rule: "Contrast two states side-by-side or sequentially across a hard wipe divider to show transformation.",
        cost: 2,
        min_duration: 4.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("framing", "diptych")],
    },
    RawConstraint {
        id: "N6",
        axis: "narrative",
        title: "Single-Sentence Restraint",
        rule: "Keep total on-screen copy under 18 words across the entire video so typography reads instantaneously.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: false,
        slots: &[("type.density", "minimal")],
    },
    RawConstraint {
        id: "S1",
        axis: "sound",
        title: "Material Foley World",
        rule: "Take the few effects you add from one physical material native to the subject (wood, glass, paper, metal, stone, or water), at most 3 quiet accents under the supplied track, with zero generic electronic clicks or risers.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("sound.world", "material")],
    },
    RawConstraint {
        id: "S2",
        axis: "sound",
        title: "Tuned to the Track",
        rule: "Tune every pitched accent (note or chord) to the key of the supplied music and keep at most 3 quiet notes; never add a toy melody (marimba, kalimba, harp, or glockenspiel runs) on top of it.",
        cost: 1,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("sound.world", "tonal")],
    },
    RawConstraint {
        id: "S3",
        axis: "sound",
        title: "Pre-Climax Vacuum",
        rule: "Cut the supplied music or voice bed to complete silence 200-400ms before the climax hit, then let one climax sound ring in stereo space.",
        cost: 2,
        min_duration: 3.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("sound.space", "vacuum")],
    },
    RawConstraint {
        id: "S4",
        axis: "sound",
        title: "Spatial Stereo Choreography",
        rule: "Pan the few kinetic motion sounds across the stereo field (pan / pan_to) to mirror horizontal staging and depth movement.",
        cost: 1,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("sound.space", "stereo")],
    },
    RawConstraint {
        id: "S5",
        axis: "sound",
        title: "Dry Close-Mic Tactility",
        rule: "Keep every added sound bone-dry (space 0), quiet, and close-mic with pitched micro-variations; forbid cinematic booms and risers.",
        cost: 1,
        min_duration: 0.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("sound.space", "dry")],
    },
    RawConstraint {
        id: "S6",
        axis: "sound",
        title: "One Signature Sound",
        rule: "Design one quiet signature sound from the subject's mechanism (a layered recording, or a soft sine, modal, or filtered-noise synth) and use it at most 3 times; no harsh saw or square sweeps and no novelty tones on serious subjects.",
        cost: 2,
        min_duration: 2.0,
        needs_asset: false,
        needs_audio: true,
        slots: &[("sound.world", "bespoke")],
    },
];

pub fn catalog() -> Vec<SparkConstraint> {
    CATALOG.iter().map(to_constraint).collect()
}

pub fn generate_spark(seed: u64) -> SparkPrompt {
    generate_spark_with_options(&SparkOptions {
        seed,
        max_cost: 5,
        ..Default::default()
    })
}

pub fn generate_spark_with_options(opts: &SparkOptions) -> SparkPrompt {
    let max_cost = if opts.max_cost == 0 { 5 } else { opts.max_cost };
    let mut state = opts.seed ^ 0x9E37_79B9_7F4A_7C15;

    let eligible: Vec<&RawConstraint> = CATALOG
        .iter()
        .filter(|c| {
            if opts.recent_ids.contains(c.id) {
                return false;
            }
            if let Some(dur) = opts.duration {
                if dur + 1e-6 < c.min_duration {
                    return false;
                }
            }
            if c.needs_asset && !opts.has_asset {
                return false;
            }
            if c.needs_audio && !opts.has_audio {
                return false;
            }
            true
        })
        .collect();

    let pool: Vec<&RawConstraint> = if eligible.len() >= 3 {
        eligible
    } else {
        CATALOG
            .iter()
            .filter(|c| {
                if let Some(dur) = opts.duration {
                    if dur + 1e-6 < c.min_duration {
                        return false;
                    }
                }
                if c.needs_asset && !opts.has_asset {
                    return false;
                }
                if c.needs_audio && !opts.has_audio {
                    return false;
                }
                true
            })
            .collect()
    };

    let mut chosen: Vec<SparkConstraint> = Vec::new();
    let mut used_axes: HashSet<&'static str> = HashSet::new();
    let mut active_slots: BTreeMap<String, String> = BTreeMap::new();
    let mut total_cost = 0u8;

    let target_count = 3usize;
    for _ in 0..target_count {
        let candidates: Vec<&RawConstraint> = pool
            .iter()
            .copied()
            .filter(|c| {
                !used_axes.contains(c.axis)
                    && total_cost + c.cost <= max_cost
                    && slots_compatible(&active_slots, c.slots)
            })
            .collect();

        if candidates.is_empty() {
            break;
        }

        let weights: Vec<f64> = candidates
            .iter()
            .map(|c| {
                let freq = opts.history_counts.get(c.id).copied().unwrap_or(0) as f64;
                1.0 / (1.0 + freq)
            })
            .collect();
        let total_w: f64 = weights.iter().sum();

        state = splitmix64(state);
        let r = ((state >> 11) as f64 / ((1u64 << 53) as f64)) * total_w;
        let mut acc = 0.0;
        let mut pick = candidates[0];
        for (c, w) in candidates.iter().zip(weights.iter()) {
            acc += *w;
            if r <= acc {
                pick = c;
                break;
            }
        }

        used_axes.insert(pick.axis);
        total_cost += pick.cost;
        for (k, v) in pick.slots {
            active_slots.insert((*k).to_string(), (*v).to_string());
        }
        chosen.push(to_constraint(pick));
    }

    SparkPrompt {
        seed: opts.seed,
        total_cost,
        constraints: chosen,
        slots: active_slots,
    }
}

fn slots_compatible(
    active: &BTreeMap<String, String>,
    next: &[(&'static str, &'static str)],
) -> bool {
    for (k, v) in next {
        if let Some(existing) = active.get(*k) {
            if existing != v {
                return false;
            }
        }
    }
    true
}

fn to_constraint(c: &RawConstraint) -> SparkConstraint {
    let mut slots = BTreeMap::new();
    for (k, v) in c.slots {
        slots.insert((*k).to_string(), (*v).to_string());
    }
    SparkConstraint {
        id: c.id.to_string(),
        axis: c.axis.to_string(),
        title: c.title.to_string(),
        rule: c.rule.to_string(),
        cost: c.cost,
        slots,
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
