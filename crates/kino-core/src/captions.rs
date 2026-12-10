use crate::layout::measure_line_width;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionWord {
    pub word: String,
    pub start: f64,
    pub end: f64,
    pub cue: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionPage {
    pub words: Vec<CaptionWord>,
    pub start: f64,
    pub end: f64,
}

pub fn parse_caption_words(raw: &str) -> Vec<CaptionWord> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            let parsed = parse_json_words(&val);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    if trimmed.contains("-->") {
        let parsed = parse_srt_vtt(trimmed);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    parse_line_words(trimmed)
}

fn parse_json_word_obj(item: &Value, cue: usize) -> Option<CaptionWord> {
    let start = item.get("start")?.as_f64()?;
    let end = item.get("end")?.as_f64()?;
    let word = item
        .get("word")
        .or_else(|| item.get("text"))
        .and_then(Value::as_str)?
        .trim();
    if word.is_empty() {
        return None;
    }
    Some(CaptionWord {
        word: word.to_string(),
        start,
        end: end.max(start + 0.01),
        cue,
    })
}

fn parse_json_words(val: &Value) -> Vec<CaptionWord> {
    let mut out = Vec::new();
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(w) = parse_json_word_obj(item, 0) {
                out.push(w);
            }
        }
        return out;
    }
    if let Some(segments) = val.get("segments").and_then(Value::as_array) {
        for (cue, seg) in segments.iter().enumerate() {
            if let Some(words) = seg.get("words").and_then(Value::as_array) {
                for item in words {
                    if let Some(w) = parse_json_word_obj(item, cue) {
                        out.push(w);
                    }
                }
            } else if let (Some(start), Some(end), Some(text)) = (
                seg.get("start").and_then(Value::as_f64),
                seg.get("end").and_then(Value::as_f64),
                seg.get("text").and_then(Value::as_str),
            ) {
                push_interpolated_cue(&mut out, text, start, end, cue);
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    if let Some(words) = val.get("words").and_then(Value::as_array) {
        for item in words {
            if let Some(w) = parse_json_word_obj(item, 0) {
                out.push(w);
            }
        }
    }
    out
}

fn parse_timestamp(raw: &str) -> Option<f64> {
    let s = raw.trim().split_whitespace().next()?.replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let sec: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let sec: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + sec)
        }
        1 => parts[0].parse().ok(),
        _ => None,
    }
}

fn strip_simple_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for c in input.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn push_interpolated_cue(
    out: &mut Vec<CaptionWord>,
    text: &str,
    start: f64,
    end: f64,
    cue: usize,
) {
    let clean = strip_simple_tags(text);
    let words: Vec<&str> = clean.split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    let dur = (end - start).max(0.05);
    let weights: Vec<f64> = words
        .iter()
        .map(|w| (w.chars().count() as f64 + 1.0).max(1.0))
        .collect();
    let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
    let mut cursor = start;
    for (w, wt) in words.into_iter().zip(weights) {
        let seg = dur * (wt / total_w);
        let w_end = (cursor + seg).min(end).max(cursor + 0.01);
        out.push(CaptionWord {
            word: w.to_string(),
            start: cursor,
            end: w_end,
            cue,
        });
        cursor = w_end;
    }
}

fn parse_srt_vtt(raw: &str) -> Vec<CaptionWord> {
    let mut out = Vec::new();
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0usize;
    let mut cue = 0usize;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some((lhs, rhs)) = line.split_once("-->") {
            if let (Some(start), Some(end)) = (parse_timestamp(lhs), parse_timestamp(rhs)) {
                i += 1;
                let mut body = Vec::new();
                while i < lines.len() && !lines[i].trim().is_empty() {
                    body.push(lines[i].trim());
                    i += 1;
                }
                let joined = body.join(" ");
                if !joined.trim().is_empty() {
                    push_interpolated_cue(&mut out, &joined, start, end, cue);
                    cue += 1;
                }
                continue;
            }
        }
        i += 1;
    }
    out
}

fn parse_line_words(raw: &str) -> Vec<CaptionWord> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(s_raw) = parts.next() else { continue };
        let Some(e_raw) = parts.next() else { continue };
        let (Ok(start), Ok(end)) = (s_raw.parse::<f64>(), e_raw.parse::<f64>()) else {
            continue;
        };
        let rest: Vec<&str> = parts.collect();
        if rest.is_empty() {
            continue;
        }
        let word = rest.join(" ");
        out.push(CaptionWord {
            word,
            start,
            end: end.max(start + 0.01),
            cue: 0,
        });
    }
    out
}

pub fn caption_time_span(raw: &str) -> Option<(f64, f64)> {
    let words = parse_caption_words(raw);
    let start = words.iter().map(|w| w.start).fold(f64::INFINITY, f64::min);
    let end = words.iter().map(|w| w.end).fold(f64::NEG_INFINITY, f64::max);
    (start < end).then_some((start, end))
}

fn ends_sentence(word: &str) -> bool {
    let trimmed = word.trim_end_matches(|c: char| matches!(c, '"' | '\'' | ')' | ']' | '”' | '’'));
    let Some(last) = trimmed.chars().last() else {
        return false;
    };
    if matches!(last, '!' | '?' | '…') {
        return true;
    }
    if last != '.' {
        return false;
    }
    let stem = trimmed.trim_end_matches('.');
    if stem.is_empty() {
        return false;
    }
    if stem.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let lower = stem.to_ascii_lowercase();
    if lower.len() == 1 && lower.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    !matches!(
        lower.as_str(),
        "mr" | "mrs" | "ms" | "dr" | "prof" | "sr" | "jr" | "st" | "vs" | "etc" | "e.g" | "i.e"
    )
}

fn ends_clause(word: &str) -> bool {
    let trimmed = word.trim_end_matches(|c: char| matches!(c, '"' | '\'' | ')' | ']' | '”' | '’'));
    matches!(trimmed.chars().last(), Some(',' | ';' | ':' | '—' | '–'))
}

#[allow(clippy::too_many_arguments)]
pub fn split_caption_pages(
    raw: &str,
    font: Option<&str>,
    size: f64,
    weight: f64,
    tracking: f64,
    uppercase: bool,
    max_width: f64,
    max_lines: usize,
) -> Vec<CaptionPage> {
    let words = parse_caption_words(raw);
    if words.is_empty() {
        return Vec::new();
    }
    let max_lines = max_lines.max(1);
    let max_w = max_width.max(size * 2.0);
    let space_w = measure_line_width(" ", font, size, weight, tracking).max(size * 0.2);

    let mut phrases: Vec<Vec<CaptionWord>> = Vec::new();
    let mut cur: Vec<CaptionWord> = Vec::new();
    for w in words {
        let hard_break = cur.last().is_some_and(|prev| {
            w.cue != prev.cue
                || (w.start - prev.end) >= 0.45
                || ends_sentence(&prev.word)
        });
        if hard_break && !cur.is_empty() {
            phrases.push(std::mem::take(&mut cur));
        }
        cur.push(w);
    }
    if !cur.is_empty() {
        phrases.push(cur);
    }

    let mut pages = Vec::new();
    for phrase in phrases {
        let widths: Vec<f64> = phrase
            .iter()
            .map(|w| {
                let s = if uppercase {
                    w.word.to_uppercase()
                } else {
                    w.word.clone()
                };
                measure_line_width(&s, font, size, weight, tracking)
            })
            .collect();
        for slice in balance_phrase_pages(&phrase, &widths, space_w, max_w, max_lines) {
            if let (Some(first), Some(last)) = (slice.first(), slice.last()) {
                pages.push(CaptionPage {
                    start: first.start,
                    end: last.end,
                    words: slice,
                });
            }
        }
    }
    pages
}

fn lines_needed(widths: &[f64], space_w: f64, max_w: f64) -> usize {
    if widths.is_empty() {
        return 0;
    }
    let mut lines = 1usize;
    let mut cur = widths[0];
    for &w in &widths[1..] {
        if cur + space_w + w <= max_w + 0.5 {
            cur += space_w + w;
        } else {
            lines += 1;
            cur = w;
        }
    }
    lines
}

fn greedy_split_indices(widths: &[f64], space_w: f64, max_w: f64, max_lines: usize) -> Vec<(usize, usize)> {
    let n = widths.len();
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < n {
        let mut end = start + 1;
        while end < n && lines_needed(&widths[start..=end], space_w, max_w) <= max_lines {
            end += 1;
        }
        out.push((start, end));
        start = end;
    }
    out
}

fn balance_phrase_pages(
    phrase: &[CaptionWord],
    widths: &[f64],
    space_w: f64,
    max_w: f64,
    max_lines: usize,
) -> Vec<Vec<CaptionWord>> {
    let n = phrase.len();
    if n == 0 {
        return Vec::new();
    }
    if lines_needed(widths, space_w, max_w) <= max_lines {
        return vec![phrase.to_vec()];
    }
    let greedy = greedy_split_indices(widths, space_w, max_w, max_lines);
    let k = greedy.len();
    if k <= 1 || n < 3 {
        return greedy
            .into_iter()
            .map(|(a, b)| phrase[a..b].to_vec())
            .collect();
    }

    let total_w: f64 = widths.iter().sum::<f64>() + space_w * (n.saturating_sub(1) as f64);
    let target_w = (total_w / k as f64).max(1.0);
    let inf = 1e18_f64;
    let mut dp = vec![vec![inf; n + 1]; k + 1];
    let mut prev = vec![vec![0usize; n + 1]; k + 1];
    dp[0][0] = 0.0;

    for p in 1..=k {
        for end in p..=n {
            for start in (p - 1)..end {
                if dp[p - 1][start] >= inf * 0.5 {
                    continue;
                }
                let slice_w = &widths[start..end];
                let fits = lines_needed(slice_w, space_w, max_w) <= max_lines || end - start == 1;
                if !fits {
                    continue;
                }
                let count = end - start;
                let w_sum: f64 = slice_w.iter().sum::<f64>()
                    + space_w * (count.saturating_sub(1) as f64);
                let ratio_diff = (w_sum - target_w) / target_w;
                let mut cost = ratio_diff * ratio_diff;
                if count == 1 {
                    cost += 1000.0;
                }
                if p < k && ends_clause(&phrase[end - 1].word) {
                    cost -= 0.15;
                }
                let cand = dp[p - 1][start] + cost;
                if cand < dp[p][end] {
                    dp[p][end] = cand;
                    prev[p][end] = start;
                }
            }
        }
    }

    if dp[k][n] >= inf * 0.5 {
        return greedy
            .into_iter()
            .map(|(a, b)| phrase[a..b].to_vec())
            .collect();
    }

    let mut ranges = Vec::with_capacity(k);
    let mut cur_end = n;
    for p in (1..=k).rev() {
        let start = prev[p][cur_end];
        ranges.push((start, cur_end));
        cur_end = start;
    }
    ranges.reverse();
    ranges
        .into_iter()
        .map(|(a, b)| phrase[a..b].to_vec())
        .collect()
}

pub fn page_words_json(page: &CaptionPage) -> String {
    let arr: Vec<Value> = page
        .words
        .iter()
        .map(|w| {
            json!({
                "word": w.word,
                "start": (w.start * 1000.0).round() / 1000.0,
                "end": (w.end * 1000.0).round() / 1000.0,
            })
        })
        .collect();
    serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
}
