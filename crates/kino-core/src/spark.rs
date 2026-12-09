use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparkPrompt {
    pub seed: u64,
    pub lens: String,
    pub framing: String,
    pub rhythm: String,
    pub color_polarity: String,
    pub finish: String,
}

const LENSES: &[&str] = &[
    "swiss-editorial",
    "analog-print",
    "technical-brutalist",
    "essay-atmospheric",
    "tactile-elastic",
];

const FRAMINGS: &[&str] = &[
    "Asymmetric 70/30 left-weighted grid with wide open right margin",
    "Edge-bleeding giant display typography cropped by the frame edge",
    "Split vertical diptych contrasting motion on one side against stillness on the other",
    "Corner-anchored micro-typography surrounded by 75% negative space",
    "Cinematic 2.39:1 horizontal band with foreground/background depth separation",
    "Tight modular data grid with hairline dividers and zero rounded cards",
];

const RHYTHMS: &[&str] = &[
    "Long still hold -> 180ms whip cut -> long still hold",
    "Stepped 12fps on-twos print cadence with sudden smooth camera push",
    "Beat-locked percussive staccato with silence drop before the final title",
    "Slow continuous drift interrupted by one sharp snappy scale impact",
    "Fast staggered cascade followed by a 1.5s completely frozen reading hold",
];

const POLARITIES: &[&str] = &[
    "Warm bone paper (#F2EFE9) + carbon ink (#111111) + single vermilion accent (#E63218)",
    "Newsprint cream (#EAE2D0) + Prussian blue (#16386B) + burnt ochre (#C85A28)",
    "Matte charcoal (#0A0B0D) + stark bone (#E8ECEF) + signal chartreuse (#C8FF2E)",
    "Sun-bleached sand (#EFE5D5) + deep forest (#13332B) + terracotta (#D45B3E)",
    "Light cool plaster (#E9ECEF) + obsidian (#0D1117) + cobalt (#1D4ED8)",
    "Warm terracotta & amber light field with frosted glass refraction",
];

const FINISHES: &[&str] = &[
    "Crisp vector edges + light 16mm grain (0.04) + zero drop shadows",
    "Heavy risograph grain (0.09) + subtle vignette + no glow",
    "Chromatic aberration spike on cuts + crisp hairline strokes",
    "Soft cinematic bloom + slow vignette + 8-sample motion blur",
    "Refractive frosted glass over living procedural shader backdrop",
];

pub fn generate_spark(seed: u64) -> SparkPrompt {
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let pick = |s: &mut u64, arr: &[&str]| -> String {
        *s = splitmix64(*s);
        arr[(*s as usize) % arr.len()].to_string()
    };

    SparkPrompt {
        seed,
        lens: pick(&mut state, LENSES),
        framing: pick(&mut state, FRAMINGS),
        rhythm: pick(&mut state, RHYTHMS),
        color_polarity: pick(&mut state, POLARITIES),
        finish: pick(&mut state, FINISHES),
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
