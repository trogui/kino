use crate::compile::compile_to_ultrafast;
use anyhow::{anyhow, Context, Result};
use kino_core::{
    Backend, BackendInfo, FrameOptions, RenderOptions, RenderResult, ResolvedScene, SheetOptions,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Deserialize)]
pub struct UfCheckIssue {
    pub severity: String,
    pub message: String,
    #[serde(default)]
    pub node: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceoverResult {
    pub audio: String,
    pub words_file: String,
    pub word_count: usize,
    pub duration: f64,
    pub fallback_aligned: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UfCheckReport {
    pub ok: bool,
    #[serde(default)]
    pub issues: Vec<UfCheckIssue>,
}

pub struct UltrafastBackend {
    binary: Option<PathBuf>,
}

impl UltrafastBackend {
    pub fn discover() -> Self {
        Self {
            binary: find_uf_binary(),
        }
    }

    pub fn with_binary(path: PathBuf) -> Self {
        Self { binary: Some(path) }
    }

    pub fn is_available(&self) -> bool {
        self.binary.is_some()
    }

    pub fn generate_voiceover(
        &self,
        text: &str,
        out_wav: &Path,
        out_words: &Path,
        voice: Option<&str>,
        rate: Option<f64>,
    ) -> Result<VoiceoverResult> {
        let bin = self.require_binary()?;
        if let Some(parent) = out_wav.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        if let Some(parent) = out_words.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut cmd = Command::new(bin);
        cmd.arg("voiceover")
            .arg(text)
            .arg(out_wav)
            .arg(out_words);
        if let Some(v) = voice {
            cmd.arg("--voice").arg(v);
        }
        if let Some(r) = rate {
            let norm = if r > 2.0 {
                ((r - 90.0) / 180.0).clamp(0.15, 0.85)
            } else {
                r.clamp(0.0, 1.0)
            };
            cmd.arg("--rate").arg(format!("{norm:.3}"));
        }
        let output = cmd.output().context("failed to invoke uf voiceover")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(anyhow!("uf voiceover failed: {stderr}{stdout}"));
        }

        let raw = std::fs::read_to_string(out_words)
            .with_context(|| format!("failed to read voiceover words file {}", out_words.display()))?;
        let mut doc: serde_json::Value =
            serde_json::from_str(&raw).context("failed to parse voiceover words JSON")?;
        let duration = doc
            .get("duration")
            .and_then(|v| v.as_f64())
            .filter(|&d| d > 0.0)
            .or_else(|| read_wav_duration(out_wav))
            .unwrap_or(0.0);
        let existing_words = doc
            .get("words")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);

        let (word_count, fallback_aligned) = if existing_words == 0 && duration > 0.0 {
            let aligned = align_words_fallback(text, duration);
            let count = aligned.len();
            if let Some(obj) = doc.as_object_mut() {
                obj.insert("duration".to_string(), serde_json::json!(round3(duration)));
                obj.insert("words".to_string(), serde_json::Value::Array(aligned));
            }
            std::fs::write(out_words, serde_json::to_string_pretty(&doc)?)?;
            (count, true)
        } else {
            (existing_words, false)
        };

        Ok(VoiceoverResult {
            audio: out_wav.display().to_string(),
            words_file: out_words.display().to_string(),
            word_count,
            duration: round3(duration),
            fallback_aligned,
        })
    }

    pub fn check_compiled(&self, scene: &ResolvedScene, base_dir: &Path) -> Result<UfCheckReport> {
        let bin = self.require_binary()?;
        let doc = self.write_temp_doc(scene, base_dir)?;
        let output = Command::new(bin)
            .arg("check")
            .arg(&doc.path)
            .output()
            .context("failed to invoke uf check")?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Ok(parsed) = serde_json::from_str::<UfCheckReport>(stdout.trim()) {
            return Ok(parsed);
        }
        if output.status.success() {
            return Ok(UfCheckReport {
                ok: true,
                issues: Vec::new(),
            });
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(anyhow!("uf check failed: {stderr}{stdout}"))
    }

    fn require_binary(&self) -> Result<&Path> {
        self.binary.as_deref().ok_or_else(|| {
            anyhow!(
                "ultrafast binary (`uf`) not found. Install ultrafast or set KINO_UF_BIN=/path/to/uf"
            )
        })
    }

    fn write_temp_doc(&self, scene: &ResolvedScene, base_dir: &Path) -> Result<TempDoc> {
        let compiled = compile_to_ultrafast(scene);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = if base_dir.is_dir() {
            base_dir.to_path_buf()
        } else {
            std::env::temp_dir()
        };
        let path = dir.join(format!(".kino_uf_{}_{}.json", std::process::id(), stamp));
        let text = serde_json::to_string(&compiled)?;
        std::fs::write(&path, text)
            .with_context(|| format!("failed to write compiled ultrafast graph to {}", path.display()))?;
        Ok(TempDoc { path })
    }
}

struct TempDoc {
    path: PathBuf,
}

impl Drop for TempDoc {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Backend for UltrafastBackend {
    fn info(&self) -> BackendInfo {
        let Some(bin) = &self.binary else {
            return BackendInfo {
                name: "ultrafast".to_string(),
                available: false,
                gpu: false,
                detail: "uf binary not found (set KINO_UF_BIN or install ultrafast)".to_string(),
            };
        };

        match Command::new(bin).arg("info").output() {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout).trim().replace('\n', ", ");
                BackendInfo {
                    name: "ultrafast".to_string(),
                    available: true,
                    gpu: true,
                    detail: format!("{} ({})", bin.display(), text),
                }
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                BackendInfo {
                    name: "ultrafast".to_string(),
                    available: false,
                    gpu: false,
                    detail: format!("{} failed info: {}", bin.display(), err),
                }
            }
            Err(e) => BackendInfo {
                name: "ultrafast".to_string(),
                available: false,
                gpu: false,
                detail: format!("failed to execute {}: {e}", bin.display()),
            },
        }
    }

    fn render_frame(
        &self,
        scene: &ResolvedScene,
        out: &Path,
        opts: &FrameOptions,
    ) -> Result<RenderResult> {
        let bin = self.require_binary()?;
        let doc = self.write_temp_doc(scene, &opts.base_dir)?;
        let started = Instant::now();

        let build_cmd = || {
            let mut cmd = Command::new(bin);
            cmd.arg("render")
                .arg(&doc.path)
                .arg("--at")
                .arg(format!("{:.6}", opts.at))
                .arg("--out")
                .arg(out);
            if let Some(size) = &opts.size {
                cmd.arg("--size").arg(size);
            }
            if opts.alpha {
                cmd.arg("--alpha");
            }
            cmd
        };

        let (output, recovered) = run_png_command(build_cmd, out, "uf render")?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mut detail = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if recovered {
            if !detail.is_empty() {
                detail.push_str(" ");
            }
            detail.push_str("(recovered valid PNG after uf teardown abort)");
        }

        Ok(RenderResult {
            output: out.display().to_string(),
            backend: "ultrafast".to_string(),
            elapsed_ms,
            detail,
        })
    }

    fn render_sheet(
        &self,
        scene: &ResolvedScene,
        out: &Path,
        opts: &SheetOptions,
    ) -> Result<RenderResult> {
        let bin = self.require_binary()?;
        let doc = self.write_temp_doc(scene, &opts.base_dir)?;
        let started = Instant::now();

        let build_cmd = || {
            let mut cmd = Command::new(bin);
            cmd.arg("sheet").arg(&doc.path).arg("--out").arg(out);
            if let Some(times) = &opts.times {
                let joined = times
                    .iter()
                    .map(|t| format!("{t:.4}"))
                    .collect::<Vec<_>>()
                    .join(",");
                cmd.arg("--at").arg(joined);
            } else {
                cmd.arg("--count").arg(opts.count.to_string());
            }
            if let Some(cols) = opts.columns {
                cmd.arg("--columns").arg(cols.to_string());
            }
            cmd
        };

        let (output, recovered) = run_png_command(build_cmd, out, "uf sheet")?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mut detail = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if recovered {
            if !detail.is_empty() {
                detail.push_str(" ");
            }
            detail.push_str("(recovered valid PNG after uf teardown abort)");
        }

        Ok(RenderResult {
            output: out.display().to_string(),
            backend: "ultrafast".to_string(),
            elapsed_ms,
            detail,
        })
    }

    fn render_video(
        &self,
        scene: &ResolvedScene,
        out: &Path,
        opts: &RenderOptions,
    ) -> Result<RenderResult> {
        let bin = self.require_binary()?;
        let doc = self.write_temp_doc(scene, &opts.base_dir)?;
        let started = Instant::now();

        let eff_fps = opts.fps.unwrap_or(scene.canvas.fps);
        let is_mp4_h264 = out
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| matches!(e.to_ascii_lowercase().as_str(), "mp4" | "mov"))
            .unwrap_or(false)
            && opts
                .codec
                .as_deref()
                .map(|c| c.eq_ignore_ascii_case("h264"))
                .unwrap_or(true);
        let auto_h264_crf = is_mp4_h264
            && opts.crf.is_none()
            && opts.bitrate.is_none()
            && !opts.alpha
            && !opts.quality.eq_ignore_ascii_case("draft")
            && eff_fps >= 48.0
            && (scene.canvas.width >= 1920 || scene.canvas.height >= 1080);
        let effective_crf = opts.crf.or_else(|| {
            if auto_h264_crf {
                Some(if opts.quality.eq_ignore_ascii_case("high")
                    || opts.quality.eq_ignore_ascii_case("master")
                {
                    15
                } else {
                    17
                })
            } else {
                None
            }
        });
        let effective_max_bitrate = opts.max_bitrate.clone().or_else(|| {
            if auto_h264_crf {
                Some("12M".to_string())
            } else {
                None
            }
        });

        let build_cmd = |workers_override: Option<&str>, keep_parts_override: bool| {
            let mut cmd = Command::new(bin);
            cmd.arg("export")
                .arg(&doc.path)
                .arg(out)
                .arg("--quality")
                .arg(&opts.quality);
            if let Some(size) = &opts.size {
                cmd.arg("--size").arg(size);
            }
            if let Some(fps) = opts.fps {
                cmd.arg("--fps").arg(format!("{fps}"));
            }
            if let Some(codec) = &opts.codec {
                cmd.arg("--codec").arg(codec);
            }
            if let Some(crf) = effective_crf {
                cmd.arg("--crf").arg(crf.to_string());
            }
            if let Some(bitrate) = &opts.bitrate {
                cmd.arg("--bitrate").arg(bitrate);
            }
            if let Some(max_bitrate) = &effective_max_bitrate {
                cmd.arg("--max-bitrate").arg(max_bitrate);
            }
            if let Some(workers) = workers_override {
                cmd.arg("--workers").arg(workers);
            }
            if opts.keep_parts || keep_parts_override {
                cmd.arg("--keep-parts");
            }
            if opts.alpha {
                cmd.arg("--alpha");
            }
            cmd
        };

        let mut output = build_cmd(opts.workers.as_deref(), false)
            .output()
            .context("failed to invoke uf export")?;
        let mut recovered_note = String::new();

        if !output.status.success() && is_teardown_abort(&output.status) {
            if opts.workers.is_some() {
                output = build_cmd(Some("1"), false)
                    .output()
                    .context("failed to invoke uf export fallback")?;
                if output.status.success() {
                    recovered_note = " (recovered from multi-worker abort via 1-worker resume)".to_string();
                }
            } else {
                let intact = out.is_file()
                    && std::fs::metadata(out)
                        .map(|m| m.len() > 1024)
                        .unwrap_or(false);
                if intact {
                    recovered_note = " (recovered valid output after uf teardown abort)".to_string();
                    let elapsed_ms = started.elapsed().as_millis() as u64;
                    return Ok(RenderResult {
                        output: out.display().to_string(),
                        backend: "ultrafast".to_string(),
                        elapsed_ms,
                        detail: format!(
                            "{}{recovered_note}",
                            String::from_utf8_lossy(&output.stdout).trim()
                        ),
                    });
                }
                output = build_cmd(Some("1"), false)
                    .output()
                    .context("failed to invoke uf export retry")?;
                if output.status.success() {
                    recovered_note = " (recovered from teardown abort via retry)".to_string();
                }
            }
        }

        let elapsed_ms = started.elapsed().as_millis() as u64;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let status_desc = format_exit_status(&output.status);
            return Err(anyhow!("uf export failed ({status_desc}): {stderr}{stdout}"));
        }

        Ok(RenderResult {
            output: out.display().to_string(),
            backend: "ultrafast".to_string(),
            elapsed_ms,
            detail: format!("{}{recovered_note}", String::from_utf8_lossy(&output.stdout).trim()),
        })
    }

    fn extract_beats(&self, audio: &Path) -> Result<serde_json::Value> {
        let bin = self.require_binary()?;
        let output = Command::new(bin)
            .arg("beats")
            .arg(audio)
            .output()
            .context("failed to invoke uf beats")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(anyhow!("uf beats failed: {stderr}{stdout}"));
        }
        let parsed: serde_json::Value = serde_json::from_slice(&output.stdout)
            .context("failed to parse uf beats JSON output")?;
        Ok(parsed)
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn read_wav_duration(path: &Path) -> Option<f64> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let byte_rate = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as f64;
    if byte_rate <= 0.0 {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        if id == b"data" {
            return Some(size as f64 / byte_rate);
        }
        pos = pos.saturating_add(8).saturating_add(size);
    }
    None
}

pub fn align_words_fallback(text: &str, duration: f64) -> Vec<serde_json::Value> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() || duration <= 0.0 {
        return Vec::new();
    }
    let weights: Vec<(f64, f64)> = tokens
        .iter()
        .map(|tok| {
            let core_chars = tok.chars().filter(|c| c.is_alphanumeric()).count() as f64;
            let speak_w = core_chars.max(2.0);
            let pause_w = match tok.chars().last() {
                Some('.' | '!' | '?') => 4.5,
                Some(',' | ';' | ':') => 2.2,
                _ => 0.4,
            };
            (speak_w, pause_w)
        })
        .collect();
    let total_w: f64 = weights.iter().map(|(s, p)| s + p).sum::<f64>().max(1.0);
    let pad_start = (duration * 0.03).min(0.08);
    let usable = (duration - pad_start - (duration * 0.02).min(0.06)).max(duration * 0.8);
    let mut cursor = pad_start;
    let mut out = Vec::with_capacity(tokens.len());
    for (i, tok) in tokens.iter().enumerate() {
        let (sw, pw) = weights[i];
        let speak_dur = usable * (sw / total_w);
        let pause_dur = usable * (pw / total_w);
        let start = cursor;
        let end = (start + speak_dur.max(0.04)).min(duration);
        out.push(serde_json::json!({
            "word": tok,
            "start": round3(start),
            "end": round3(end),
        }));
        cursor = (start + speak_dur + pause_dur).min(duration);
    }
    out
}

fn find_uf_binary() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("KINO_UF_BIN") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in ["uf", "ultrafast"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        for rel in [
            ".local/bin/uf",
            ".local/bin/ultrafast",
            ".local/share/ultrafast/uf",
            ".local/share/ultrafast/ultrafast",
            ".ultrafast/bin/uf",
            ".ultrafast/bin/ultrafast",
        ] {
            let candidate = home.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn format_exit_status(status: &std::process::ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("exit code {code}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return format!("signal {sig}");
        }
    }
    status.to_string()
}

fn is_teardown_abort(status: &std::process::ExitStatus) -> bool {
    if matches!(status.code(), Some(134) | Some(139)) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if matches!(status.signal(), Some(6) | Some(11)) {
            return true;
        }
    }
    false
}

pub(crate) fn is_valid_png(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 33 || &bytes[0..8] != SIG {
        return false;
    }
    let mut pos = 8usize;
    let mut saw_ihdr = false;
    let mut saw_idat = false;
    let mut saw_iend = false;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let next = pos.saturating_add(12).saturating_add(len);
        if next > bytes.len() {
            return false;
        }
        match kind {
            b"IHDR" => saw_ihdr = len == 13,
            b"IDAT" => saw_idat = true,
            b"IEND" => {
                saw_iend = len == 0;
                break;
            }
            _ => {}
        }
        pos = next;
    }
    saw_ihdr && saw_idat && saw_iend
}

fn run_png_command<F>(
    build_cmd: F,
    out: &Path,
    label: &str,
) -> Result<(std::process::Output, bool)>
where
    F: Fn() -> Command,
{
    let mut attempt = 0;
    loop {
        let _ = std::fs::remove_file(out);
        let output = build_cmd()
            .output()
            .with_context(|| format!("failed to invoke {label}"))?;
        if output.status.success() {
            return Ok((output, false));
        }
        if is_teardown_abort(&output.status) && is_valid_png(out) {
            return Ok((output, true));
        }
        if is_teardown_abort(&output.status) && attempt == 0 {
            attempt += 1;
            continue;
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let status_desc = format_exit_status(&output.status);
        return Err(anyhow!("{label} failed ({status_desc}): {stderr}{stdout}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_complete_vs_truncated_png() {
        let dir = std::env::temp_dir();
        let good = dir.join(format!("kino_png_ok_{}.png", std::process::id()));
        let bad = dir.join(format!("kino_png_bad_{}.png", std::process::id()));

        let mut png_bytes = Vec::new();
        png_bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png_bytes.extend_from_slice(&13u32.to_be_bytes());
        png_bytes.extend_from_slice(b"IHDR");
        png_bytes.extend_from_slice(&[0u8; 13]);
        png_bytes.extend_from_slice(&[0u8; 4]);
        png_bytes.extend_from_slice(&1u32.to_be_bytes());
        png_bytes.extend_from_slice(b"IDAT");
        png_bytes.extend_from_slice(&[0u8; 1]);
        png_bytes.extend_from_slice(&[0u8; 4]);
        png_bytes.extend_from_slice(&0u32.to_be_bytes());
        png_bytes.extend_from_slice(b"IEND");
        png_bytes.extend_from_slice(&[0u8; 4]);

        std::fs::write(&good, &png_bytes).unwrap();
        std::fs::write(&bad, &png_bytes[..png_bytes.len() - 6]).unwrap();

        assert!(is_valid_png(&good));
        assert!(!is_valid_png(&bad));

        let _ = std::fs::remove_file(&good);
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn align_words_fallback_generates_monotonic_word_timings() {
        let words = align_words_fallback("Ship fast, ship clean. Every frame counts!", 3.2);
        assert_eq!(words.len(), 7);
        let mut prev_start = -1.0;
        for w in &words {
            let s = w["start"].as_f64().unwrap();
            let e = w["end"].as_f64().unwrap();
            assert!(s >= prev_start, "non-monotonic start {s} < {prev_start}");
            assert!(e > s, "empty word span {s}..{e}");
            assert!(e <= 3.2 + 1e-6);
            prev_start = s;
        }
        assert_eq!(words[0]["word"].as_str(), Some("Ship"));
        assert_eq!(words[6]["word"].as_str(), Some("counts!"));
    }
}
