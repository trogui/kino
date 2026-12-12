use crate::compile::compile_to_ultrafast_with_sources;
use anyhow::{anyhow, Context, Result};
use kino_core::{
    scene::{ResolvedContent, ResolvedNode},
    Backend, BackendInfo, FrameOptions, RenderOptions, RenderResult, ResolvedScene, SheetOptions,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const ULTRAFAST_VERSION: &str = "0.3.0";
pub const ULTRAFAST_REPO: &str = "ultrafastmov/ultrafast";
pub const KINO_RELEASE_REPO: &str = "trogui/kino";
pub const KINO_VERSION: &str = env!("CARGO_PKG_VERSION");
const WINDOWS_FFMPEG_VERSION: &str = "8.1";

#[derive(Debug, Clone, Deserialize)]
pub struct UfCheckIssue {
    pub severity: String,
    pub message: String,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(skip)]
    pub source_node: Option<String>,
    #[serde(skip)]
    pub pointer: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UfCheckReport {
    pub ok: bool,
    #[serde(default)]
    pub issues: Vec<UfCheckIssue>,
}

pub struct UltrafastBackend {
    binary: OnceLock<PathBuf>,
    auto_fetch: bool,
}

impl UltrafastBackend {
    pub fn discover() -> Self {
        let cell = OnceLock::new();
        if let Some(p) = find_uf_binary() {
            let _ = cell.set(p);
        }
        Self {
            binary: cell,
            auto_fetch: !env_flag("KINO_NO_AUTO_FETCH"),
        }
    }

    pub fn with_binary(path: PathBuf) -> Self {
        let cell = OnceLock::new();
        let _ = cell.set(path);
        Self {
            binary: cell,
            auto_fetch: false,
        }
    }

    pub fn is_available(&self) -> bool {
        self.binary.get().is_some()
    }

    pub fn binary_path(&self) -> Option<&Path> {
        self.binary.get().map(PathBuf::as_path)
    }

    pub fn install_ultrafast(&self) -> Result<PathBuf> {
        if let Some(p) = self.binary.get() {
            let cached = cached_ultrafast_dir();
            if p.parent() == Some(cached.as_path()) {
                ensure_windows_ffmpeg(&cached);
            }
            return Ok(p.clone());
        }
        let installed = fetch_and_install_ultrafast()?;
        let _ = self.binary.set(installed.clone());
        Ok(self.binary.get().cloned().unwrap_or(installed))
    }

    pub fn check_compiled(&self, scene: &ResolvedScene, base_dir: &Path) -> Result<UfCheckReport> {
        let bin = self.require_binary()?;
        let (doc, sources) = self.write_temp_doc_with_sources(scene, base_dir)?;
        let mut parsed = check_document(bin, &doc.path)?;
        for issue in &mut parsed.issues {
            if let Some((src_id, ptr)) = issue.node.as_ref().and_then(|id| sources.get(id)) {
                issue.source_node = Some(src_id.clone());
                issue.pointer = Some(ptr.clone());
            }
        }
        Ok(parsed)
    }

    pub fn ops_index(&self) -> Result<String> {
        let bin = self.require_binary()?;
        let output = Command::new(bin)
            .args(["ops", "--index"])
            .output()
            .context("failed to invoke uf ops --index")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("uf ops --index failed: {stderr}"));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn op_detail(&self, op: &str) -> Result<String> {
        let bin = self.require_binary()?;
        let output = Command::new(bin)
            .args(["ops", op])
            .output()
            .context("failed to invoke uf ops")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(anyhow!("uf ops `{op}` failed: {stderr}{stdout}"));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn font_falls_back(&self, font: &str) -> Option<bool> {
        let bin = self.binary.get()?;
        let advance = |name: &str| -> Option<f64> {
            let params = serde_json::json!({ "text": "Hamburgefonstiv 0123456789 WMil", "font": name, "size": 100 });
            let output = Command::new(bin).arg("measure").arg(params.to_string()).output().ok()?;
            serde_json::from_slice::<serde_json::Value>(&output.stdout)
                .ok()?
                .get("advance")?
                .as_f64()
        };
        Some((advance(font)? - advance("kino-missing-font")?).abs() < 1e-6)
    }

    fn require_binary(&self) -> Result<&Path> {
        if let Some(p) = self.binary.get() {
            return Ok(p.as_path());
        }
        if self.auto_fetch {
            let installed = fetch_and_install_ultrafast()?;
            let _ = self.binary.set(installed);
            if let Some(p) = self.binary.get() {
                return Ok(p.as_path());
            }
        }
        Err(anyhow!(
            "ultrafast binary (`uf`) not found. Run `kino doctor --install`, install ultrafast from https://ultrafast.mov, or set KINO_UF_BIN=/path/to/uf"
        ))
    }

    fn write_temp_doc_with_sources(
        &self,
        scene: &ResolvedScene,
        base_dir: &Path,
    ) -> Result<(TempDoc, BTreeMap<String, (String, String)>)> {
        let (compiled, sources) = compile_to_ultrafast_with_sources(scene);
        let doc = self.write_temp_value(&compiled, base_dir)?;
        Ok((doc, sources))
    }

    fn write_temp_value(&self, compiled: &serde_json::Value, base_dir: &Path) -> Result<TempDoc> {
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
        let text = serde_json::to_string(compiled)?;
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
        let Some(bin) = self.binary.get() else {
            return BackendInfo {
                name: "ultrafast".to_string(),
                available: false,
                gpu: false,
                detail: format!(
                    "uf binary not found (auto-downloads ultrafast v{ULTRAFAST_VERSION} on first render, or run `kino doctor --install`)"
                ),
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
        let (doc, sources) = self.write_temp_doc_with_sources(scene, &opts.base_dir)?;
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
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Some(err_msg) = extract_slang_stderr_error(&stderr, &sources) {
            let _ = std::fs::remove_file(out);
            return Err(anyhow!("{err_msg}"));
        }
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
        let (doc, sources) = self.write_temp_doc_with_sources(scene, &opts.base_dir)?;
        if scene_has_slang_gpu(scene) {
            check_doc_slang_errors(bin, &doc.path, &sources)?;
        }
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
            let frame_count = opts.times.as_ref().map(|t| t.len()).unwrap_or(opts.count);
            let cols = opts.columns.unwrap_or_else(|| default_sheet_columns(frame_count));
            cmd.arg("--columns").arg(cols.to_string());
            cmd
        };

        let (output, recovered) = run_png_command(build_cmd, out, "uf sheet")?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Some(err_msg) = extract_slang_stderr_error(&stderr, &sources) {
            let _ = std::fs::remove_file(out);
            return Err(anyhow!("{err_msg}"));
        }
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
        let range = opts
            .shot
            .as_deref()
            .map(|id| {
                let shot = scene
                    .shots
                    .iter()
                    .find(|shot| shot.id == id)
                    .ok_or_else(|| anyhow!("unknown shot `{id}`"))?;
                let start = shot.start.max(0.0);
                let end = (shot.start + shot.duration).min(scene.canvas.duration);
                if start >= end {
                    return Err(anyhow!("shot `{id}` has no time inside the scene"));
                }
                Ok((start, end))
            })
            .transpose()?;
        let bin = self.require_binary()?;
        let (doc, sources) = self.write_temp_doc_with_sources(scene, &opts.base_dir)?;
        if scene_has_slang_gpu(scene) {
            check_doc_slang_errors(bin, &doc.path, &sources)?;
        }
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
        let auto_h264_bitrate = is_mp4_h264
            && opts.crf.is_none()
            && opts.bitrate.is_none()
            && !opts.alpha
            && !opts.quality.eq_ignore_ascii_case("draft")
            && eff_fps >= 48.0
            && (scene.canvas.width >= 1920 || scene.canvas.height >= 1080);
        let high_q = opts.quality.eq_ignore_ascii_case("high")
            || opts.quality.eq_ignore_ascii_case("master");
        let effective_crf = opts.crf;
        let effective_bitrate = opts.bitrate.clone().or_else(|| {
            if auto_h264_bitrate {
                Some(if high_q { "14M" } else { "10M" }.to_string())
            } else {
                None
            }
        });
        let effective_max_bitrate = opts.max_bitrate.clone().or_else(|| {
            if auto_h264_bitrate {
                Some(if high_q { "16M" } else { "12M" }.to_string())
            } else {
                None
            }
        });

        let build_cmd = |workers_override: Option<&str>, fresh: bool| {
            let mut cmd = Command::new(bin);
            cmd.arg("export")
                .arg(&doc.path)
                .arg(out)
                .arg("--quality")
                .arg(&opts.quality);
            if let Some((start, end)) = range {
                cmd.arg("--from")
                    .arg(start.to_string())
                    .arg("--to")
                    .arg(end.to_string());
            }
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
            if let Some(bitrate) = &effective_bitrate {
                cmd.arg("--bitrate").arg(bitrate);
            }
            if let Some(max_bitrate) = &effective_max_bitrate {
                cmd.arg("--max-bitrate").arg(max_bitrate);
            }
            if let Some(workers) = workers_override {
                cmd.arg("--workers").arg(workers);
            }
            if fresh {
                cmd.arg("--fresh");
            }
            if opts.keep_parts {
                cmd.arg("--keep-parts");
            }
            if opts.alpha {
                cmd.arg("--alpha");
            }
            cmd
        };

        let (output, recovered_note) =
            run_export_command(build_cmd, out, opts.workers.as_deref(), opts.keep_parts)?;
        let elapsed_ms = started.elapsed().as_millis() as u64;

        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Some(err_msg) = extract_slang_stderr_error(&stderr, &sources) {
            let _ = std::fs::remove_file(out);
            return Err(anyhow!("{err_msg}"));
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

pub fn default_sheet_columns(count: usize) -> usize {
    match count {
        0..=1 => 1,
        2 => 2,
        3 => 3,
        4 => 2,
        5..=9 => 3,
        10..=16 => 4,
        _ => 5,
    }
}

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

pub fn kino_cache_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("KINO_CACHE_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let trimmed = local.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("kino");
            }
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("kino");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".cache").join("kino");
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".cache").join("kino");
        }
    }
    std::env::temp_dir().join("kino-cache")
}

pub fn cached_ultrafast_dir() -> PathBuf {
    kino_cache_dir().join("ultrafast").join(ULTRAFAST_VERSION)
}

fn uf_binary_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["uf.exe", "ultrafast.exe", "uf", "ultrafast"]
    } else {
        &["uf", "ultrafast"]
    }
}

fn cached_ultrafast_binary(dir: &Path) -> Option<PathBuf> {
    for name in uf_binary_names() {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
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
            for name in uf_binary_names() {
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
            ".ultrafast/uf",
            ".ultrafast/ultrafast",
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

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let profile = PathBuf::from(profile);
        for rel in [
            "ultrafast/ultrafast.exe",
            "ultrafast/uf.exe",
            ".ultrafast/ultrafast.exe",
            ".ultrafast/uf.exe",
        ] {
            let candidate = profile.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if let Some(cached) = cached_ultrafast_binary(&cached_ultrafast_dir()) {
        return Some(cached);
    }

    None
}

struct UltrafastReleaseSpec {
    target: &'static str,
    ext: &'static str,
    pinned_sha256: Option<&'static str>,
}

fn ultrafast_asset_for_target(target: &str) -> Option<UltrafastReleaseSpec> {
    match target {
        "aarch64-apple-darwin" => Some(UltrafastReleaseSpec {
            target: "aarch64-apple-darwin",
            ext: "tar.gz",
            pinned_sha256: Some("6d5ae19a9eac709243d9aa54e3eb8750dc0bab55cc2db5b161e83acd93c5cea8"),
        }),
        "x86_64-unknown-linux-gnu" => Some(UltrafastReleaseSpec {
            target: "x86_64-unknown-linux-gnu",
            ext: "tar.gz",
            pinned_sha256: Some("a7b101f5bce4f2c5ba35bbe75f6b5ef5a303f5f9569cada1976ed67a90e210f4"),
        }),
        "x86_64-pc-windows-gnu" => Some(UltrafastReleaseSpec {
            target: "x86_64-pc-windows-gnu",
            ext: "zip",
            pinned_sha256: None,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PlatformSupport {
    pub os: String,
    pub arch: String,
    pub supported: bool,
    pub target: Option<String>,
    pub note: String,
}

pub fn platform_support_for(os: &str, arch: &str, rosetta: bool) -> PlatformSupport {
    match (os, arch) {
        ("macos", "aarch64") => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: true,
            target: Some("aarch64-apple-darwin".to_string()),
            note: "macOS Apple Silicon (Metal + VideoToolbox)".to_string(),
        },
        ("macos", "x86_64") if rosetta => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: true,
            target: Some("aarch64-apple-darwin".to_string()),
            note: "macOS Apple Silicon via Rosetta (Metal + VideoToolbox)".to_string(),
        },
        ("macos", "x86_64") => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: "macOS requires Apple Silicon (M1 or later) for GPU rendering; Intel Macs (x86_64) are not supported.".to_string(),
        },
        ("linux", "x86_64") => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: true,
            target: Some("x86_64-unknown-linux-gnu".to_string()),
            note: "Linux x86_64 (requires a Vulkan GPU driver and ffmpeg; note: WSL2 lacks NVIDIA Vulkan drivers — use native Windows kino.exe for GPU)".to_string(),
        },
        ("linux", "aarch64") => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: "Linux arm64 has no prebuilt ultrafast binary (requires a Vulkan GPU, ffmpeg, and building ultrafast from source or setting KINO_UF_BIN).".to_string(),
        },
        ("windows", "x86_64") => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: true,
            target: Some("x86_64-pc-windows-gnu".to_string()),
            note: "Windows x86_64 (experimental: requires a Vulkan GPU driver; NVENC hardware encode on NVIDIA, libx264 on the CPU with other GPUs)".to_string(),
        },
        ("windows", _) => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: "Windows arm64 has no prebuilt Vulkan/ultrafast binary; Windows x86_64 with a Vulkan GPU is required.".to_string(),
        },
        _ => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: format!(
                "unsupported platform {os}/{arch} for GPU rendering. Supported platforms: macOS Apple Silicon (arm64), Linux x86_64 with a Vulkan GPU, and Windows x86_64 (experimental) with a Vulkan GPU."
            ),
        },
    }
}

pub fn check_platform_support() -> PlatformSupport {
    let rosetta = if cfg!(target_os = "macos") && cfg!(target_arch = "x86_64") {
        Command::new("sysctl")
            .args(["-n", "sysctl.proc_translated"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
            .unwrap_or(false)
    } else {
        false
    };
    platform_support_for(std::env::consts::OS, std::env::consts::ARCH, rosetta)
}

fn current_ultrafast_target() -> Result<UltrafastReleaseSpec> {
    let support = check_platform_support();
    let target = support
        .target
        .as_deref()
        .ok_or_else(|| anyhow!("{}", support.note))?;
    ultrafast_asset_for_target(target)
        .ok_or_else(|| anyhow!("no ultrafast release asset configured for target `{target}`"))
}

struct TempDirGuard {
    path: PathBuf,
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn download_file(url: &str, dest: &Path) -> Result<()> {
    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let curl = Command::new(curl_bin)
        .args(["--proto", "=https", "--tlsv1.2", "-fsSL", "--retry", "3", "-o"])
        .arg(dest)
        .arg(url)
        .output();
    if let Ok(out) = curl {
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!("curl download failed for {url}: {err}"));
    }
    if cfg!(windows) {
        return run_powershell(
            "$ProgressPreference = 'SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol = 'Tls12'; Invoke-WebRequest -UseBasicParsing -Uri $env:KINO_PS_URL -OutFile $env:KINO_PS_DEST",
            &[
                ("KINO_PS_URL", std::ffi::OsStr::new(url)),
                ("KINO_PS_DEST", dest.as_os_str()),
            ],
        )
        .with_context(|| format!("curl.exe is unavailable and the powershell download failed for {url}"));
    }
    let wget = Command::new("wget")
        .args(["-q", "--https-only", "-O"])
        .arg(dest)
        .arg(url)
        .output()
        .context("failed to run curl or wget to download ultrafast")?;
    if !wget.status.success() {
        let err = String::from_utf8_lossy(&wget.stderr).trim().to_string();
        return Err(anyhow!("wget download failed for {url}: {err}"));
    }
    Ok(())
}

fn parse_sha256_output(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?;
    if token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)
        .with_context(|| format!("failed to open {} to verify download", path.display()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)
        .with_context(|| format!("failed to read {} to verify download", path.display()))?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn run_powershell(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<()> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("$ErrorActionPreference = 'Stop'; {script}"))
        .envs(vars.iter().copied())
        .env_remove("PSModulePath")
        .output()
        .context("failed to run powershell")?;
    if !out.status.success() {
        return Err(anyhow!("{}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

fn expand_zip_with_powershell(archive: &Path, dest: &Path) -> Result<()> {
    run_powershell(
        "Expand-Archive -LiteralPath $env:KINO_PS_SRC -DestinationPath $env:KINO_PS_DEST -Force",
        &[
            ("KINO_PS_SRC", archive.as_os_str()),
            ("KINO_PS_DEST", dest.as_os_str()),
        ],
    )
}

fn extract_archive(archive: &Path, dest: &Path, is_zip: bool) -> Result<()> {
    let tar_flag = if is_zip { "-xf" } else { "-xzf" };
    if let Ok(out) = Command::new("tar")
        .arg(tar_flag)
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .output()
    {
        if out.status.success() {
            return Ok(());
        }
        if !is_zip || !cfg!(windows) {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(anyhow!("failed to extract archive {}: {err}", archive.display()));
        }
    }
    if is_zip && cfg!(windows) {
        return expand_zip_with_powershell(archive, dest)
            .context("failed to extract zip archive with tar or Expand-Archive");
    }
    Err(anyhow!("failed to extract archive {}", archive.display()))
}

fn ensure_windows_ffmpeg(install_dir: &Path) {
    if !cfg!(windows) || env_flag("KINO_NO_AUTO_FFMPEG") {
        return;
    }
    if install_dir.join("ffmpeg.exe").is_file() && install_dir.join("ffprobe.exe").is_file() {
        return;
    }
    if Command::new("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false) {
        return;
    }
    let name = format!("ffmpeg-n{WINDOWS_FFMPEG_VERSION}-latest-win64-gpl-{WINDOWS_FFMPEG_VERSION}");
    let url = format!("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/{name}.zip");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_dir = install_dir.join(format!(".tmp-ffmpeg-{}-{stamp}", std::process::id()));
    if std::fs::create_dir_all(&tmp_dir).is_err() {
        return;
    }
    let _guard = TempDirGuard {
        path: tmp_dir.clone(),
    };
    let zip_path = tmp_dir.join("ffmpeg.zip");
    eprintln!("kino: downloading ffmpeg {WINDOWS_FFMPEG_VERSION} for Windows...");
    if let Err(e) = download_file(&url, &zip_path) {
        eprintln!("kino: optional ffmpeg auto-fetch failed ({e}); install ffmpeg manually (e.g. `winget install Gyan.FFmpeg`)");
        return;
    }
    if let Err(e) = extract_archive(&zip_path, &tmp_dir, true) {
        eprintln!("kino: failed to extract ffmpeg zip ({e})");
        return;
    }
    let bin_dir = tmp_dir.join(&name).join("bin");
    for exe in ["ffmpeg.exe", "ffprobe.exe"] {
        let src = bin_dir.join(exe);
        let dst = install_dir.join(exe);
        if src.is_file() && !dst.is_file() {
            let _ = std::fs::copy(&src, &dst);
        }
    }
}

fn fetch_and_install_ultrafast() -> Result<PathBuf> {
    let install_dir = cached_ultrafast_dir();
    if let Some(existing) = cached_ultrafast_binary(&install_dir) {
        ensure_windows_ffmpeg(&install_dir);
        return Ok(existing);
    }

    let spec = current_ultrafast_target()?;
    let target = spec.target;
    let ext = spec.ext;
    let is_zip = ext == "zip";
    let archive_stem = format!("ultrafast-{ULTRAFAST_VERSION}-{target}");
    let url = if target == "x86_64-pc-windows-gnu" {
        if let Ok(custom) = std::env::var("KINO_ULTRAFAST_WIN_URL") {
            custom.trim().to_string()
        } else {
            let repo = std::env::var("KINO_RELEASE_REPO")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| KINO_RELEASE_REPO.to_string());
            format!(
                "https://github.com/{repo}/releases/download/v{KINO_VERSION}/{archive_stem}.{ext}"
            )
        }
    } else {
        format!(
            "https://github.com/{ULTRAFAST_REPO}/releases/download/v{ULTRAFAST_VERSION}/{archive_stem}.{ext}"
        )
    };

    let parent = install_dir
        .parent()
        .ok_or_else(|| anyhow!("invalid cache path {}", install_dir.display()))?;
    std::fs::create_dir_all(parent)
        .with_context(|| format!("failed to create cache dir {}", parent.display()))?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_dir = parent.join(format!(".tmp-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir)?;
    let _guard = TempDirGuard {
        path: tmp_dir.clone(),
    };

    eprintln!(
        "kino: ultrafast not found; downloading v{ULTRAFAST_VERSION} ({target}) to {}...",
        install_dir.display()
    );
    let archive = tmp_dir.join(format!("{archive_stem}.{ext}"));
    download_file(&url, &archive)?;

    let expected_sha = if let Some(pinned) = spec.pinned_sha256 {
        pinned.to_string()
    } else {
        let sha_path = tmp_dir.join(format!("{archive_stem}.{ext}.sha256"));
        let sha_url = format!("{url}.sha256");
        download_file(&sha_url, &sha_path)?;
        let raw = std::fs::read_to_string(&sha_path)?;
        parse_sha256_output(&raw)
            .ok_or_else(|| anyhow!("invalid sha256 file downloaded from {sha_url}"))?
    };

    let got_sha = sha256_file(&archive)?;
    if got_sha != expected_sha {
        return Err(anyhow!(
            "SHA-256 mismatch for {archive_stem}.{ext}: expected {expected_sha}, got {got_sha}"
        ));
    }

    extract_archive(&archive, &tmp_dir, is_zip)?;

    let extracted = tmp_dir.join(&archive_stem);
    if cached_ultrafast_binary(&extracted).is_none() {
        return Err(anyhow!(
            "extracted archive {} did not contain `uf` or `ultrafast`",
            extracted.display()
        ));
    }

    if let Err(rename_err) = std::fs::rename(&extracted, &install_dir) {
        if let Some(existing) = cached_ultrafast_binary(&install_dir) {
            ensure_windows_ffmpeg(&install_dir);
            return Ok(existing);
        }
        return Err(anyhow!(
            "failed to move extracted ultrafast into {}: {rename_err}",
            install_dir.display()
        ));
    }

    ensure_windows_ffmpeg(&install_dir);

    let bin = cached_ultrafast_binary(&install_dir)
        .ok_or_else(|| anyhow!("installed ultrafast directory missing binary"))?;
    eprintln!("kino: cached ultrafast v{ULTRAFAST_VERSION} at {}", bin.display());
    Ok(bin)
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

fn is_crash_signal(status: &std::process::ExitStatus) -> bool {
    if matches!(
        status.code(),
        Some(132) | Some(133) | Some(134) | Some(135) | Some(136) | Some(138) | Some(139)
    ) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if matches!(
            status.signal(),
            Some(4) | Some(5) | Some(6) | Some(7) | Some(8) | Some(10) | Some(11)
        ) {
            return true;
        }
    }
    false
}

fn uses_multi_worker(workers: Option<&str>) -> bool {
    match workers.map(str::trim) {
        None | Some("") => true,
        Some(w) if w.eq_ignore_ascii_case("auto") => true,
        Some(w) => w.parse::<usize>().map(|n| n > 1).unwrap_or(true),
    }
}

fn parts_dir_for_output(out: &Path) -> Option<PathBuf> {
    out.file_name()?;
    if out.is_dir() {
        return None;
    }
    let parts = out.with_extension("parts");
    if parts == out {
        return None;
    }
    Some(parts)
}

fn remove_stale_parts_dir(out: &Path) {
    if let Some(parts) = parts_dir_for_output(out) {
        if parts.is_dir() {
            let _ = std::fs::remove_dir_all(&parts);
        }
    }
}

fn output_mentions_incremental_parts(output: &std::process::Output) -> bool {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let has_marker = |s: &str| {
        s.contains("from earlier") || s.contains(".parts") || s.contains("kept from earlier")
    };
    has_marker(&stderr) || has_marker(&stdout)
}

fn run_export_command<F>(
    build_cmd: F,
    out: &Path,
    workers: Option<&str>,
    keep_parts: bool,
) -> Result<(std::process::Output, String)>
where
    F: Fn(Option<&str>, bool) -> Command,
{
    let had_parts_before = parts_dir_for_output(out).is_some_and(|p| p.exists());
    let first_output = build_cmd(workers, false)
        .output()
        .context("failed to invoke uf export")?;

    if first_output.status.success() {
        return Ok((first_output, String::new()));
    }

    let has_parts_after = parts_dir_for_output(out).is_some_and(|p| p.exists());
    let should_retry = is_crash_signal(&first_output.status)
        && (uses_multi_worker(workers)
            || had_parts_before
            || has_parts_after
            || keep_parts
            || output_mentions_incremental_parts(&first_output)
            || is_teardown_abort(&first_output.status));

    if should_retry {
        let first_status = format_exit_status(&first_output.status);
        let first_detail = format!(
            "{}{}",
            String::from_utf8_lossy(&first_output.stderr),
            String::from_utf8_lossy(&first_output.stdout)
        );
        if !keep_parts {
            remove_stale_parts_dir(out);
        }
        let retry_output = build_cmd(Some("1"), true)
            .output()
            .context("failed to invoke uf export retry")?;
        if retry_output.status.success() {
            if !keep_parts {
                remove_stale_parts_dir(out);
            }
            return Ok((
                retry_output,
                format!(" (recovered from {first_status} via --workers 1 --fresh retry)"),
            ));
        }
        if !keep_parts {
            remove_stale_parts_dir(out);
        }
        let retry_status = format_exit_status(&retry_output.status);
        let retry_detail = format!(
            "{}{}",
            String::from_utf8_lossy(&retry_output.stderr),
            String::from_utf8_lossy(&retry_output.stdout)
        );
        let combined_detail = if retry_detail.trim().is_empty() {
            first_detail
        } else {
            retry_detail
        };
        let hint = if combined_detail.trim().is_empty() {
            " (ultrafast exited without a message; run `kino check` on this scene to check for missing fonts, assets, or shader errors)"
        } else {
            ""
        };
        return Err(anyhow!(
            "uf export failed ({retry_status}) after --workers 1 --fresh retry (initial failure: {first_status}): {combined_detail}{hint}"
        ));
    }

    let stderr = String::from_utf8_lossy(&first_output.stderr);
    let stdout = String::from_utf8_lossy(&first_output.stdout);
    let status_desc = format_exit_status(&first_output.status);
    let detail = format!("{stderr}{stdout}");
    let hint = if detail.trim().is_empty() {
        " (ultrafast exited without a message; run `kino check` on this scene to check for missing fonts, assets, or shader errors)"
    } else {
        ""
    };
    Err(anyhow!("uf export failed ({status_desc}): {detail}{hint}"))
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

fn nodes_have_slang_gpu(nodes: &[ResolvedNode]) -> bool {
    nodes.iter().any(|n| match &n.content {
        ResolvedContent::Gpu { op, .. } => {
            matches!(op.as_str(), "shader" | "feedback" | "raymarch")
        }
        ResolvedContent::Group { children, .. } => nodes_have_slang_gpu(children),
        _ => false,
    })
}

fn scene_has_slang_gpu(scene: &ResolvedScene) -> bool {
    nodes_have_slang_gpu(&scene.nodes)
        || scene.shots.iter().any(|s| nodes_have_slang_gpu(&s.nodes))
        || nodes_have_slang_gpu(&scene.hud)
}

fn remap_uf_node_ids(text: &str, sources: &BTreeMap<String, (String, String)>) -> String {
    let mut out = text.to_string();
    for (uf_id, (kino_id, ptr)) in sources {
        let needle = format!("`{uf_id}`");
        if out.contains(&needle) {
            out = out.replace(&needle, &format!("`{kino_id}` ({ptr})"));
        }
    }
    out
}

fn extract_slang_stderr_error(
    stderr: &str,
    sources: &BTreeMap<String, (String, String)>,
) -> Option<String> {
    let marker_idx = stderr.find("slang compile failed:")?;
    let line_start = stderr[..marker_idx]
        .rfind('\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let snippet = stderr[line_start..].trim();
    Some(format!(
        "shader compile failed:\n{}",
        remap_uf_node_ids(snippet, sources)
    ))
}

fn parse_usable_check_report(output: &std::process::Output) -> Option<UfCheckReport> {
    let report = serde_json::from_slice::<UfCheckReport>(&output.stdout).ok()?;
    let completed_ok = report.ok && (output.status.success() || is_teardown_abort(&output.status));
    let has_error_issues = report
        .issues
        .iter()
        .any(|i| i.severity.eq_ignore_ascii_case("error"));
    if completed_ok || has_error_issues {
        Some(report)
    } else {
        None
    }
}

fn check_document(bin: &Path, doc_path: &Path) -> Result<UfCheckReport> {
    let run = || {
        Command::new(bin)
            .arg("check")
            .arg(doc_path)
            .output()
            .context("failed to invoke uf check")
    };
    let mut output = run()?;
    if let Some(report) = parse_usable_check_report(&output) {
        return Ok(report);
    }
    if is_teardown_abort(&output.status) {
        output = run()?;
        if let Some(report) = parse_usable_check_report(&output) {
            return Ok(report);
        }
    }
    Err(anyhow!(
        "uf check failed ({}): {}{}",
        format_exit_status(&output.status),
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    ))
}

fn check_doc_slang_errors(
    bin: &Path,
    doc_path: &Path,
    sources: &BTreeMap<String, (String, String)>,
) -> Result<()> {
    let parsed = check_document(bin, doc_path)?;
    let slang_errors: Vec<String> = parsed
        .issues
        .into_iter()
        .filter(|i| {
            i.severity.eq_ignore_ascii_case("error")
                && i.message.to_ascii_lowercase().contains("slang")
        })
        .map(|i| {
            let loc = i
                .node
                .as_deref()
                .and_then(|uf_id| sources.get(uf_id))
                .map(|(kino_id, ptr)| format!("node `{kino_id}` ({ptr}): "))
                .or_else(|| i.node.as_deref().map(|n| format!("node `{n}`: ")))
                .unwrap_or_default();
            format!("{loc}{}", i.message.trim())
        })
        .collect();
    if slang_errors.is_empty() {
        return Ok(());
    }
    Err(anyhow!(
        "shader compile failed:\n{}",
        slang_errors.join("\n")
    ))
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
    fn resolves_pinned_ultrafast_targets_and_parses_sha256() {
        let mac = ultrafast_asset_for_target("aarch64-apple-darwin").unwrap();
        assert_eq!(mac.target, "aarch64-apple-darwin");
        assert_eq!(mac.ext, "tar.gz");
        assert_eq!(mac.pinned_sha256.unwrap().len(), 64);

        let lin = ultrafast_asset_for_target("x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(lin.target, "x86_64-unknown-linux-gnu");
        assert_eq!(lin.ext, "tar.gz");
        assert_eq!(lin.pinned_sha256.unwrap().len(), 64);

        let win = ultrafast_asset_for_target("x86_64-pc-windows-gnu").unwrap();
        assert_eq!(win.target, "x86_64-pc-windows-gnu");
        assert_eq!(win.ext, "zip");

        assert!(ultrafast_asset_for_target("unknown-target").is_none());

        let parsed = parse_sha256_output(
            "6D5AE19A9EAC709243D9AA54E3EB8750DC0BAB55CC2DB5B161E83ACD93C5CEA8  ultrafast.tar.gz\n",
        );
        assert_eq!(parsed.as_deref(), mac.pinned_sha256);
        assert!(parse_sha256_output("not-a-hash file").is_none());
    }

    #[test]
    fn hashes_files_without_external_tools() {
        let path = std::env::temp_dir().join(format!("kino sha {}.bin", std::process::id()));
        std::fs::write(&path, b"hello").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(windows)]
    #[test]
    fn powershell_fallback_expands_zip_in_path_with_spaces_and_quotes() {
        let dir = std::env::temp_dir().join(format!("kino ps o'test {}", std::process::id()));
        let dest = dir.join("out dir");
        std::fs::create_dir_all(&dest).unwrap();
        let src = dir.join("hello.txt");
        let zip = dir.join("hello.zip");
        std::fs::write(&src, b"hello").unwrap();
        run_powershell(
            "Compress-Archive -LiteralPath $env:KINO_PS_SRC -DestinationPath $env:KINO_PS_DEST",
            &[("KINO_PS_SRC", src.as_os_str()), ("KINO_PS_DEST", zip.as_os_str())],
        )
        .unwrap();
        expand_zip_with_powershell(&zip, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("hello.txt")).unwrap(), b"hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_auto_fetch_returns_clear_error_without_binary() {
        let backend = UltrafastBackend {
            binary: OnceLock::new(),
            auto_fetch: false,
        };
        assert!(!backend.is_available());
        let err = backend.require_binary().unwrap_err().to_string();
        assert!(err.contains("kino doctor --install"));
    }

    #[test]
    fn platform_support_messages_are_honest_per_os_and_arch() {
        let mac_arm = platform_support_for("macos", "aarch64", false);
        assert!(mac_arm.supported);
        assert_eq!(mac_arm.target.as_deref(), Some("aarch64-apple-darwin"));

        let mac_rosetta = platform_support_for("macos", "x86_64", true);
        assert!(mac_rosetta.supported);
        assert_eq!(mac_rosetta.target.as_deref(), Some("aarch64-apple-darwin"));

        let mac_intel = platform_support_for("macos", "x86_64", false);
        assert!(!mac_intel.supported);
        assert!(mac_intel.note.contains("Apple Silicon"));
        assert!(!mac_intel.note.contains("cargo install"));

        let win_x64 = platform_support_for("windows", "x86_64", false);
        assert!(win_x64.supported);
        assert_eq!(win_x64.target.as_deref(), Some("x86_64-pc-windows-gnu"));
        assert!(win_x64.note.contains("Vulkan"));

        let win_arm = platform_support_for("windows", "aarch64", false);
        assert!(!win_arm.supported);
        assert!(win_arm.note.contains("x86_64"));

        let lin_x64 = platform_support_for("linux", "x86_64", false);
        assert!(lin_x64.supported);
        assert_eq!(lin_x64.target.as_deref(), Some("x86_64-unknown-linux-gnu"));

        let lin_arm = platform_support_for("linux", "aarch64", false);
        assert!(!lin_arm.supported);
        assert!(lin_arm.note.contains("Vulkan"));
        assert!(lin_arm.note.contains("KINO_UF_BIN"));
    }

    #[test]
    fn default_sheet_columns_avoids_empty_columns_for_small_counts() {
        assert_eq!(default_sheet_columns(1), 1);
        assert_eq!(default_sheet_columns(2), 2);
        assert_eq!(default_sheet_columns(3), 3);
        assert_eq!(default_sheet_columns(4), 2);
        assert_eq!(default_sheet_columns(6), 3);
        assert_eq!(default_sheet_columns(9), 3);
        assert_eq!(default_sheet_columns(12), 4);
    }

    #[test]
    fn slang_stderr_detector_remaps_node_ids_and_detects_slang_nodes() {
        let mut sources = BTreeMap::new();
        sources.insert(
            "comp_rm_2".to_string(),
            ("hero_rm".to_string(), "/nodes/0".to_string()),
        );
        let stderr = "  30/30 frames\nwarning: node `comp_rm_2`: slang compile failed:\nerror[E30015]: undefined identifier 'nope'\n";
        let err = extract_slang_stderr_error(stderr, &sources).unwrap();
        assert!(err.contains("`hero_rm` (/nodes/0)"), "{err}");
        assert!(err.contains("undefined identifier 'nope'"), "{err}");
        assert!(extract_slang_stderr_error("30/30 frames\n", &sources).is_none());

        let scene_rm = kino_core::resolve_scene(
            &kino_core::parse_scene(
                r##"{ "canvas": { "width": 320, "height": 180, "duration": 1 },
                      "nodes": [{ "id": "rm", "type": "gpu", "op": "raymarch", "params": { "scene": "" } }] }"##,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(scene_has_slang_gpu(&scene_rm));

        let scene_2d = kino_core::resolve_scene(
            &kino_core::parse_scene(
                r##"{ "canvas": { "width": 320, "height": 180, "duration": 1 },
                      "nodes": [{ "id": "r", "type": "rect", "box": { "width": 100, "height": 100 }, "fill": "#ffffff" }] }"##,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(!scene_has_slang_gpu(&scene_2d));
    }

    #[test]
    fn multi_worker_and_parts_dir_helpers_cover_expected_cases() {
        assert!(uses_multi_worker(None));
        assert!(uses_multi_worker(Some("")));
        assert!(uses_multi_worker(Some("auto")));
        assert!(uses_multi_worker(Some("AUTO")));
        assert!(uses_multi_worker(Some("4")));
        assert!(!uses_multi_worker(Some("1")));
        assert!(!uses_multi_worker(Some(" 1 ")));

        assert_eq!(
            parts_dir_for_output(Path::new("/tmp/astra.mp4")).as_deref(),
            Some(Path::new("/tmp/astra.parts"))
        );
        assert_eq!(
            parts_dir_for_output(Path::new("/tmp/my.video.mov")).as_deref(),
            Some(Path::new("/tmp/my.video.parts"))
        );
        assert!(parts_dir_for_output(Path::new("/tmp/out.parts")).is_none());
    }

    #[cfg(unix)]
    fn write_test_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn check_document_recovers_valid_json_on_teardown_abort_without_masking_failures() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kino_uf_check_test_{}_{}", std::process::id(), stamp));
        std::fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard { path: dir.clone() };
        let doc = dir.join("doc.json");
        std::fs::write(&doc, "{}").unwrap();

        let abort_ok = write_test_script(
            &dir,
            "uf_abort_ok",
            r#"printf '{"issues":[],"ok":true}\n'
kill -ABRT $$"#,
        );
        let report = check_document(&abort_ok, &doc).unwrap();
        assert!(report.ok);
        assert!(report.issues.is_empty());

        let abort_not_ok = write_test_script(
            &dir,
            "uf_abort_not_ok",
            r#"printf '{"issues":[],"ok":false}\n'
kill -ABRT $$"#,
        );
        let err = check_document(&abort_not_ok, &doc).unwrap_err().to_string();
        assert!(err.contains("uf check failed (signal 6)"), "{err}");

        let exit1_ok = write_test_script(
            &dir,
            "uf_exit1_ok",
            r#"printf '{"issues":[],"ok":true}\n'
exit 1"#,
        );
        let err = check_document(&exit1_ok, &doc).unwrap_err().to_string();
        assert!(err.contains("uf check failed (exit code 1)"), "{err}");

        let abort_with_error = write_test_script(
            &dir,
            "uf_abort_error",
            r#"printf '{"issues":[{"severity":"error","message":"broken shader","node":"n1"}],"ok":false}\n'
kill -ABRT $$"#,
        );
        let report = check_document(&abort_with_error, &doc).unwrap();
        assert!(!report.ok);
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].message, "broken shader");

        let count_file = dir.join("check_count");
        let abort_empty_then_ok = write_test_script(
            &dir,
            "uf_abort_empty_then_ok",
            &format!(
                r#"if [ ! -f "{0}" ]; then
  echo 1 > "{0}"
  kill -ABRT $$
fi
printf '{{"issues":[],"ok":true}}\n'
exit 0"#,
                count_file.display()
            ),
        );
        let report = check_document(&abort_empty_then_ok, &doc).unwrap();
        assert!(report.ok);
    }

    #[cfg(unix)]
    #[test]
    fn export_crash_retries_with_single_worker_fresh_and_cleans_stale_parts() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kino_uf_export_test_{}_{}", std::process::id(), stamp));
        std::fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard { path: dir.clone() };
        let out = dir.join("astra.mp4");
        let parts = dir.join("astra.parts");
        let log = dir.join("args.log");

        let fake_uf = write_test_script(
            &dir,
            "uf_export_recover",
            &format!(
                r#"echo "$*" >> "{log}"
case " $* " in
  *" --fresh "*)
    if [ -d "{parts}" ]; then
      echo "stale parts were not cleaned" >&2
      exit 2
    fi
    printf "exported ok\n"
    touch "{out}"
    exit 0
    ;;
  *)
    mkdir -p "{parts}"
    touch "{parts}/part0000000.mp4"
    echo "ultrafast: 559 of 840 frames are there already, from earlier" >&2
    kill -ABRT $$
    ;;
esac"#,
                log = log.display(),
                parts = parts.display(),
                out = out.display()
            ),
        );

        let build_cmd = |workers_override: Option<&str>, fresh: bool| {
            let mut cmd = Command::new(&fake_uf);
            cmd.arg("export").arg("doc.json").arg(&out);
            if let Some(w) = workers_override {
                cmd.arg("--workers").arg(w);
            }
            if fresh {
                cmd.arg("--fresh");
            }
            cmd
        };

        let (output, note) = run_export_command(build_cmd, &out, Some("auto"), false).unwrap();
        assert!(output.status.success());
        assert!(note.contains("--workers 1 --fresh"), "{note}");
        assert!(!parts.exists());
        assert!(out.exists());

        let invocations = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = invocations.lines().collect();
        assert_eq!(lines.len(), 2, "{invocations}");
        assert!(lines[0].contains("--workers auto"), "{}", lines[0]);
        assert!(!lines[0].contains("--fresh"), "{}", lines[0]);
        assert!(lines[1].contains("--workers 1"), "{}", lines[1]);
        assert!(lines[1].contains("--fresh"), "{}", lines[1]);
    }

    #[cfg(unix)]
    #[test]
    fn export_retry_failure_cleans_parts_and_surfaces_both_failures() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kino_uf_export_fail_{}_{}", std::process::id(), stamp));
        std::fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard { path: dir.clone() };
        let out = dir.join("clip.mp4");
        let parts = dir.join("clip.parts");

        let fake_uf = write_test_script(
            &dir,
            "uf_export_always_crash",
            &format!(
                r#"mkdir -p "{parts}"
touch "{parts}/part0000001.mp4"
case " $* " in
  *" --fresh "*)
    echo "retry encoder error" >&2
    exit 1
    ;;
  *)
    kill -ABRT $$
    ;;
esac"#,
                parts = parts.display()
            ),
        );

        let build_cmd = |workers_override: Option<&str>, fresh: bool| {
            let mut cmd = Command::new(&fake_uf);
            cmd.arg("export").arg("doc.json").arg(&out);
            if let Some(w) = workers_override {
                cmd.arg("--workers").arg(w);
            }
            if fresh {
                cmd.arg("--fresh");
            }
            cmd
        };

        let err = run_export_command(build_cmd, &out, None, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("after --workers 1 --fresh retry"), "{err}");
        assert!(err.contains("initial failure: signal 6"), "{err}");
        assert!(err.contains("retry encoder error"), "{err}");
        assert!(!parts.exists());
    }

    #[cfg(unix)]
    #[test]
    fn export_non_crash_exit_does_not_retry() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kino_uf_export_noret_{}_{}", std::process::id(), stamp));
        std::fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard { path: dir.clone() };
        let out = dir.join("clip.mp4");
        let log = dir.join("calls.log");

        let fake_uf = write_test_script(
            &dir,
            "uf_export_exit1",
            &format!(
                r#"echo "$*" >> "{log}"
echo "invalid codec" >&2
exit 1"#,
                log = log.display()
            ),
        );

        let build_cmd = |workers_override: Option<&str>, fresh: bool| {
            let mut cmd = Command::new(&fake_uf);
            cmd.arg("export").arg("doc.json").arg(&out);
            if let Some(w) = workers_override {
                cmd.arg("--workers").arg(w);
            }
            if fresh {
                cmd.arg("--fresh");
            }
            cmd
        };

        let err = run_export_command(build_cmd, &out, Some("auto"), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("invalid codec"), "{err}");
        assert!(!err.contains("retry"), "{err}");
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(calls.lines().count(), 1, "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn export_single_worker_with_keep_parts_retries_fresh_without_deleting_parts_dir() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kino_uf_export_keep_{}_{}", std::process::id(), stamp));
        std::fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard { path: dir.clone() };
        let out = dir.join("clip.mp4");
        let parts = dir.join("clip.parts");
        std::fs::create_dir_all(&parts).unwrap();
        std::fs::write(parts.join("part0000000.mp4"), b"stale").unwrap();
        let log = dir.join("calls.log");

        let fake_uf = write_test_script(
            &dir,
            "uf_export_keep",
            &format!(
                r#"echo "$*" >> "{log}"
case " $* " in
  *" --fresh "*)
    if [ ! -d "{parts}" ]; then
      echo "keep_parts should not pre-delete parts dir" >&2
      exit 2
    fi
    printf "exported fresh\n"
    exit 0
    ;;
  *)
    kill -ABRT $$
    ;;
esac"#,
                log = log.display(),
                parts = parts.display()
            ),
        );

        let build_cmd = |workers_override: Option<&str>, fresh: bool| {
            let mut cmd = Command::new(&fake_uf);
            cmd.arg("export").arg("doc.json").arg(&out);
            if let Some(w) = workers_override {
                cmd.arg("--workers").arg(w);
            }
            if fresh {
                cmd.arg("--fresh");
            }
            cmd.arg("--keep-parts");
            cmd
        };

        let (output, note) = run_export_command(build_cmd, &out, Some("1"), true).unwrap();
        assert!(output.status.success());
        assert!(note.contains("--workers 1 --fresh"), "{note}");
        assert!(parts.exists());
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(calls.lines().count(), 2, "{calls}");
    }
}
