use crate::compile::compile_to_ultrafast;
use anyhow::{anyhow, Context, Result};
use kino_core::{
    Backend, BackendInfo, FrameOptions, RenderOptions, RenderResult, ResolvedScene, SheetOptions,
};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const ULTRAFAST_VERSION: &str = "0.3.0";
pub const ULTRAFAST_REPO: &str = "ultrafastmov/ultrafast";

#[derive(Debug, Clone, Deserialize)]
pub struct UfCheckIssue {
    pub severity: String,
    pub message: String,
    #[serde(default)]
    pub node: Option<String>,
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
            return Ok(p.clone());
        }
        let installed = fetch_and_install_ultrafast()?;
        let _ = self.binary.set(installed.clone());
        Ok(self.binary.get().cloned().unwrap_or(installed))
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
    std::env::temp_dir().join("kino-cache")
}

pub fn cached_ultrafast_dir() -> PathBuf {
    kino_cache_dir().join("ultrafast").join(ULTRAFAST_VERSION)
}

fn cached_ultrafast_binary(dir: &Path) -> Option<PathBuf> {
    for name in ["uf", "ultrafast"] {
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

    if let Some(cached) = cached_ultrafast_binary(&cached_ultrafast_dir()) {
        return Some(cached);
    }

    None
}

fn ultrafast_asset_for_target(target: &str) -> Option<(&'static str, &'static str)> {
    match target {
        "aarch64-apple-darwin" => Some((
            "aarch64-apple-darwin",
            "6d5ae19a9eac709243d9aa54e3eb8750dc0bab55cc2db5b161e83acd93c5cea8",
        )),
        "x86_64-unknown-linux-gnu" => Some((
            "x86_64-unknown-linux-gnu",
            "a7b101f5bce4f2c5ba35bbe75f6b5ef5a303f5f9569cada1976ed67a90e210f4",
        )),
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
            note: "Linux x86_64 (requires a Vulkan GPU driver and ffmpeg for video exports)".to_string(),
        },
        ("linux", "aarch64") => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: "Linux arm64 has no prebuilt ultrafast binary (requires a Vulkan GPU, ffmpeg, and building ultrafast from source or setting KINO_UF_BIN).".to_string(),
        },
        ("windows", _) => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: "native Windows is not supported for GPU rendering. Run kino inside WSL2 with a Vulkan/NVIDIA GPU (treated as Linux x86_64).".to_string(),
        },
        _ => PlatformSupport {
            os: os.to_string(),
            arch: arch.to_string(),
            supported: false,
            target: None,
            note: format!(
                "unsupported platform {os}/{arch} for GPU rendering. Supported platforms: macOS Apple Silicon (arm64) and Linux x86_64 with a Vulkan GPU (or WSL2 on Windows)."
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

fn current_ultrafast_target() -> Result<(&'static str, &'static str)> {
    let support = check_platform_support();
    let target = support
        .target
        .as_deref()
        .ok_or_else(|| anyhow!("{}", support.note))?;
    ultrafast_asset_for_target(target)
        .ok_or_else(|| anyhow!("no pinned ultrafast release asset for target `{target}`"))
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
    let curl = Command::new("curl")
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
    if let Ok(out) = Command::new("shasum").args(["-a", "256"]).arg(path).output() {
        if out.status.success() {
            if let Some(hex) = parse_sha256_output(&String::from_utf8_lossy(&out.stdout)) {
                return Ok(hex);
            }
        }
    }
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .context("neither `shasum` nor `sha256sum` is available to verify ultrafast download")?;
    if !out.status.success() {
        return Err(anyhow!("sha256sum failed for {}", path.display()));
    }
    parse_sha256_output(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| anyhow!("unexpected sha256 output for {}", path.display()))
}

fn fetch_and_install_ultrafast() -> Result<PathBuf> {
    let install_dir = cached_ultrafast_dir();
    if let Some(existing) = cached_ultrafast_binary(&install_dir) {
        return Ok(existing);
    }

    let (target, expected_sha) = current_ultrafast_target()?;
    let archive_stem = format!("ultrafast-{ULTRAFAST_VERSION}-{target}");
    let url = format!(
        "https://github.com/{ULTRAFAST_REPO}/releases/download/v{ULTRAFAST_VERSION}/{archive_stem}.tar.gz"
    );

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
    let archive = tmp_dir.join(format!("{archive_stem}.tar.gz"));
    download_file(&url, &archive)?;

    let got_sha = sha256_file(&archive)?;
    if got_sha != expected_sha {
        return Err(anyhow!(
            "SHA-256 mismatch for {archive_stem}.tar.gz: expected {expected_sha}, got {got_sha}"
        ));
    }

    let tar_out = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&tmp_dir)
        .output()
        .context("failed to run `tar` to extract ultrafast archive")?;
    if !tar_out.status.success() {
        let err = String::from_utf8_lossy(&tar_out.stderr);
        return Err(anyhow!("failed to extract ultrafast archive: {err}"));
    }

    let extracted = tmp_dir.join(&archive_stem);
    if cached_ultrafast_binary(&extracted).is_none() {
        return Err(anyhow!(
            "extracted archive {} did not contain `uf` or `ultrafast`",
            extracted.display()
        ));
    }

    if let Err(rename_err) = std::fs::rename(&extracted, &install_dir) {
        if let Some(existing) = cached_ultrafast_binary(&install_dir) {
            return Ok(existing);
        }
        return Err(anyhow!(
            "failed to move extracted ultrafast into {}: {rename_err}",
            install_dir.display()
        ));
    }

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
    fn resolves_pinned_ultrafast_targets_and_parses_sha256() {
        let (t_mac, s_mac) = ultrafast_asset_for_target("aarch64-apple-darwin").unwrap();
        assert_eq!(t_mac, "aarch64-apple-darwin");
        assert_eq!(s_mac.len(), 64);

        let (t_lin, s_lin) = ultrafast_asset_for_target("x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(t_lin, "x86_64-unknown-linux-gnu");
        assert_eq!(s_lin.len(), 64);

        assert!(ultrafast_asset_for_target("unknown-target").is_none());

        let parsed = parse_sha256_output(
            "6D5AE19A9EAC709243D9AA54E3EB8750DC0BAB55CC2DB5B161E83ACD93C5CEA8  ultrafast.tar.gz\n",
        );
        assert_eq!(parsed.as_deref(), Some(s_mac));
        assert!(parse_sha256_output("not-a-hash file").is_none());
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

        let win = platform_support_for("windows", "x86_64", false);
        assert!(!win.supported);
        assert!(win.note.contains("WSL2"));
        assert!(!win.note.contains("cargo install"));

        let lin_x64 = platform_support_for("linux", "x86_64", false);
        assert!(lin_x64.supported);
        assert_eq!(lin_x64.target.as_deref(), Some("x86_64-unknown-linux-gnu"));

        let lin_arm = platform_support_for("linux", "aarch64", false);
        assert!(!lin_arm.supported);
        assert!(lin_arm.note.contains("Vulkan"));
        assert!(lin_arm.note.contains("KINO_UF_BIN"));
    }
}
