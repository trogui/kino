use anyhow::{anyhow, Context, Result};
use kino_backend_ultrafast::cached_ultrafast_dir;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureSpec {
    pub url: String,
    #[serde(default)]
    pub out_dir: Option<String>,
    #[serde(default = "default_viewport")]
    pub viewport: [u32; 2],
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default)]
    pub clock: Option<String>,
    #[serde(default = "default_true")]
    pub block_writes: bool,
    #[serde(default)]
    pub allow_writes: Vec<String>,
    #[serde(default)]
    pub wait_until: Option<String>,
    #[serde(default)]
    pub storage_state: Option<String>,
    #[serde(default)]
    pub color_scheme: Option<String>,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default)]
    pub shots: Vec<CaptureShot>,
    #[serde(default)]
    pub clips: Vec<CaptureClip>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureDrag {
    #[serde(default)]
    pub from: Option<[f64; 2]>,
    #[serde(default)]
    pub to: Option<[f64; 2]>,
    #[serde(default)]
    pub from_selector: Option<String>,
    #[serde(default)]
    pub to_selector: Option<String>,
    #[serde(default = "default_drag_steps")]
    pub steps: u32,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub frames_dir: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureType {
    #[serde(default)]
    pub selector: Option<String>,
    pub text: String,
    #[serde(default = "default_type_delay")]
    pub delay_ms: u64,
    #[serde(default)]
    pub clear: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureScroll {
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub dx: f64,
    #[serde(default)]
    pub dy: f64,
    #[serde(default = "default_scroll_steps")]
    pub steps: u32,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

fn default_drag_steps() -> u32 {
    30
}

fn default_type_delay() -> u64 {
    45
}

fn default_scroll_steps() -> u32 {
    12
}

fn default_clip_fps() -> u32 {
    60
}

fn default_clip_mode() -> String {
    "realtime".to_string()
}

fn default_settle_ms() -> u64 {
    300
}

fn default_tail_ms() -> u64 {
    600
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureShot {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub wait_until: Option<String>,
    #[serde(default)]
    pub click: Option<String>,
    #[serde(default)]
    pub click_pos: Option<[f64; 2]>,
    #[serde(default)]
    pub hover: Option<String>,
    #[serde(default, rename = "type", alias = "type_text")]
    pub type_text: Option<CaptureType>,
    #[serde(default)]
    pub press: Option<String>,
    #[serde(default)]
    pub scroll: Option<CaptureScroll>,
    #[serde(default)]
    pub eval: Option<String>,
    #[serde(default)]
    pub drag: Option<CaptureDrag>,
    #[serde(default)]
    pub wait_for: Option<String>,
    #[serde(default)]
    pub wait_ms: Option<u64>,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default)]
    pub selectors: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureClip {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub wait_until: Option<String>,
    #[serde(default = "default_clip_fps")]
    pub fps: u32,
    #[serde(default = "default_clip_mode")]
    pub mode: String,
    #[serde(default = "default_settle_ms")]
    pub settle_ms: u64,
    #[serde(default = "default_tail_ms")]
    pub tail_ms: u64,
    #[serde(default)]
    pub share_state: bool,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default)]
    pub selectors: BTreeMap<String, String>,
    #[serde(default)]
    pub steps: Vec<CaptureStep>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum CaptureStep {
    Wait {
        ms: u64,
    },
    WaitFor {
        selector: String,
        #[serde(default)]
        state: Option<String>,
        #[serde(default)]
        timeout_ms: Option<u64>,
    },
    Move {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        to: Option<[f64; 2]>,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    Hover {
        selector: String,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    Click {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        pos: Option<[f64; 2]>,
        #[serde(default)]
        move_ms: Option<u64>,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    Type {
        #[serde(default)]
        selector: Option<String>,
        text: String,
        #[serde(default = "default_type_delay")]
        delay_ms: u64,
        #[serde(default)]
        clear: bool,
    },
    Press {
        key: String,
    },
    Scroll {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        dx: f64,
        #[serde(default)]
        dy: f64,
        #[serde(default = "default_scroll_steps")]
        steps: u32,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    Drag {
        #[serde(default)]
        from: Option<[f64; 2]>,
        #[serde(default)]
        to: Option<[f64; 2]>,
        #[serde(default)]
        from_selector: Option<String>,
        #[serde(default)]
        to_selector: Option<String>,
        #[serde(default = "default_drag_steps")]
        steps: u32,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    Eval {
        script: String,
    },
    Measure {
        selectors: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureReport {
    pub out_dir: String,
    pub boxes_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events_file: Option<String>,
    pub shots: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<String>,
    pub box_count: usize,
    pub blocked_writes: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_selectors: Vec<String>,
    pub elapsed_ms: u64,
}

fn default_viewport() -> [u32; 2] {
    [1920, 1080]
}

fn default_scale() -> f64 {
    2.0
}

fn default_true() -> bool {
    true
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const FFMPEG_EXE: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

fn absolute_path(path: &Path) -> PathBuf {
    let Ok(full) = path.canonicalize() else {
        return path.to_path_buf();
    };
    strip_verbatim_prefix(&full.to_string_lossy())
        .map(PathBuf::from)
        .unwrap_or(full)
}

fn strip_verbatim_prefix(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\")?;
    match rest.strip_prefix(r"UNC\") {
        Some(share) => Some(format!(r"\\{share}")),
        None => Some(rest.to_string()),
    }
}

fn find_ffmpeg_binary() -> Option<String> {
    if let Ok(p) = std::env::var("KINO_FFMPEG_BIN") {
        if Path::new(&p).is_file() {
            return Some(p);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(FFMPEG_EXE);
            if cand.is_file() {
                return Some(cand.display().to_string());
            }
        }
    }
    for cand in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"] {
        if Path::new(cand).is_file() {
            return Some(cand.to_string());
        }
    }
    let beside_ultrafast = cached_ultrafast_dir().join(FFMPEG_EXE);
    beside_ultrafast
        .is_file()
        .then(|| beside_ultrafast.display().to_string())
}

fn has_url_scheme(raw: &str) -> bool {
    let Some(colon) = raw.find(':') else {
        return false;
    };
    if colon < 2 {
        return false;
    }
    let bytes = raw.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    bytes[1..colon]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn path_to_file_url(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!("//{rest}"))
        .or_else(|| raw.strip_prefix(r"\\?\").map(|rest| rest.to_string()))
        .unwrap_or_else(|| raw.into_owned());
    let slashed = trimmed.replace('\\', "/");
    let has_drive = slashed.len() >= 2
        && slashed.as_bytes()[0].is_ascii_alphabetic()
        && slashed.as_bytes()[1] == b':';
    let mut encoded = String::with_capacity(slashed.len() + 16);
    if !slashed.starts_with('/') {
        encoded.push('/');
    }
    for (idx, b) in slashed.bytes().enumerate() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~')
            || (has_drive && idx == 1 && b == b':');
        if keep {
            encoded.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut encoded, "%{b:02X}");
        }
    }
    format!("file://{encoded}")
}

fn resolve_capture_url(raw: &str, base_dir: &Path) -> String {
    if has_url_scheme(raw) {
        return raw.to_string();
    }
    let split_at = raw.find(['?', '#']).unwrap_or(raw.len());
    let (path_part, suffix) = raw.split_at(split_at);
    let candidate = Path::new(path_part);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_dir.join(candidate)
    };
    let resolved = joined.canonicalize().unwrap_or_else(|_| {
        if joined.is_absolute() {
            joined
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&joined))
                .unwrap_or(joined)
        }
    });
    format!("{}{suffix}", path_to_file_url(&resolved))
}

fn validate_clips(spec: &CaptureSpec) -> Result<()> {
    let empty = |s: &Option<String>| s.as_deref().is_none_or(|v| v.trim().is_empty());
    for (i, clip) in spec.clips.iter().enumerate() {
        if !matches!(clip.mode.as_str(), "step" | "realtime") || clip.fps == 0 {
            return Err(anyhow!(
                "/clips/{i}: expected step or realtime mode and positive fps"
            ));
        }
        for (j, step) in clip.steps.iter().enumerate() {
            let problem = match step {
                CaptureStep::Click {
                    selector,
                    pos: None,
                    ..
                } if empty(selector) => "click requires selector or pos",
                CaptureStep::Move {
                    selector, to: None, ..
                } if empty(selector) => "move requires selector or to",
                CaptureStep::Drag {
                    from,
                    to,
                    from_selector,
                    to_selector,
                    ..
                } if (from.is_none() && empty(from_selector))
                    || (to.is_none() && empty(to_selector)) =>
                {
                    "drag requires both endpoints as coordinates or selectors"
                }
                _ => continue,
            };
            return Err(anyhow!("/clips/{i}/steps/{j}: {problem}"));
        }
    }
    Ok(())
}

pub fn run_capture(spec_path: &Path, out_override: Option<&Path>) -> Result<CaptureReport> {
    let started = Instant::now();
    let raw = std::fs::read_to_string(spec_path)
        .with_context(|| format!("failed to read capture spec {}", spec_path.display()))?;
    let mut spec: CaptureSpec = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse capture spec {}", spec_path.display()))?;

    validate_clips(&spec)?;
    let ffmpeg_bin = find_ffmpeg_binary();
    if !spec.clips.is_empty() && ffmpeg_bin.is_none() {
        return Err(anyhow!(
            "ffmpeg not found (required for `clips` video capture). {} or set KINO_FFMPEG_BIN.",
            if cfg!(windows) { "Run `kino doctor --install`, install ffmpeg," } else { "Install ffmpeg" }
        ));
    }

    let base_dir = spec_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    spec.url = resolve_capture_url(&spec.url, base_dir);
    for shot in &mut spec.shots {
        if let Some(u) = &shot.url {
            shot.url = Some(resolve_capture_url(u, base_dir));
        }
    }
    for clip in &mut spec.clips {
        if let Some(u) = &clip.url {
            clip.url = Some(resolve_capture_url(u, base_dir));
        }
    }
    let out_dir: PathBuf = if let Some(o) = out_override {
        o.to_path_buf()
    } else if let Some(rel) = &spec.out_dir {
        let p = Path::new(rel);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base_dir.join(p)
        }
    } else {
        base_dir.join("captures")
    };
    std::fs::create_dir_all(&out_dir)?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let script_path = std::env::temp_dir().join(format!(
        "kino_capture_{}_{}.mjs",
        std::process::id(),
        stamp
    ));
    let config_path = std::env::temp_dir().join(format!(
        "kino_capture_cfg_{}_{}.json",
        std::process::id(),
        stamp
    ));

    let payload = serde_json::json!({
        "spec": spec,
        "base_dir": absolute_path(base_dir),
        "out_dir": absolute_path(&out_dir),
        "ffmpeg_bin": ffmpeg_bin,
    });
    std::fs::write(&config_path, serde_json::to_string(&payload)?)?;
    std::fs::write(&script_path, CAPTURE_SCRIPT)?;
    let _script_guard = TempFileGuard(script_path.clone());
    let _config_guard = TempFileGuard(config_path.clone());

    let mut node_paths: Vec<String> = Vec::new();
    if let Ok(existing) = std::env::var("NODE_PATH") {
        if !existing.is_empty() {
            node_paths.push(existing);
        }
    }
    if let Ok(pw) = std::env::var("KINO_PLAYWRIGHT_PATH") {
        if !pw.is_empty() {
            node_paths.push(pw);
        }
    }
    let mut cur = absolute_path(base_dir);
    for _ in 0..6 {
        let nm = cur.join("node_modules");
        if nm.is_dir() {
            node_paths.push(nm.display().to_string());
        }
        if !cur.pop() {
            break;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let candidates = [
            format!("{home}/.npm-global/lib/node_modules"),
            format!("{home}/.pnpm-global/5/node_modules"),
            "/opt/homebrew/lib/node_modules".to_string(),
            "/usr/local/lib/node_modules".to_string(),
        ];
        for c in candidates {
            if Path::new(&c).is_dir() {
                node_paths.push(c);
            }
        }
        let npx_dir = PathBuf::from(&home).join(".npm/_npx");
        if let Ok(entries) = std::fs::read_dir(&npx_dir) {
            let mut found: Vec<(std::time::SystemTime, String)> = Vec::new();
            for entry in entries.flatten() {
                let nm = entry.path().join("node_modules");
                if nm.join("playwright").is_dir() || nm.join("playwright-core").is_dir() {
                    let mtime = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(UNIX_EPOCH);
                    found.push((mtime, nm.display().to_string()));
                }
            }
            found.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, p) in found {
                node_paths.push(p);
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(appdata).join("npm").join("node_modules");
        if p.is_dir() {
            node_paths.push(p.display().to_string());
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let npx_dir = PathBuf::from(local).join("npm-cache").join("_npx");
        if let Ok(entries) = std::fs::read_dir(&npx_dir) {
            let mut found: Vec<(std::time::SystemTime, String)> = Vec::new();
            for entry in entries.flatten() {
                let nm = entry.path().join("node_modules");
                if nm.join("playwright").is_dir() || nm.join("playwright-core").is_dir() {
                    let mtime = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(UNIX_EPOCH);
                    found.push((mtime, nm.display().to_string()));
                }
            }
            found.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, p) in found {
                node_paths.push(p);
            }
        }
    }

    let mut cmd = Command::new("node");
    cmd.arg(&script_path).arg(&config_path);
    if !node_paths.is_empty() {
        let joined = std::env::join_paths(node_paths.iter().map(PathBuf::from))
            .unwrap_or_else(|_| std::ffi::OsString::from(node_paths.join(":")));
        cmd.env("NODE_PATH", joined);
    }

    let output = cmd.output().context("failed to invoke node for kino capture")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(anyhow!("kino capture failed: {stderr}{stdout}"));
    }

    let mut report: CaptureReport = serde_json::from_slice(&output.stdout)
        .context("failed to parse kino capture JSON output")?;
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(report)
}

const CAPTURE_SCRIPT: &str = r#"
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
let playwright;
try {
  playwright = require('playwright');
} catch {
  try {
    playwright = require('playwright-core');
  } catch {
    console.error('Playwright not found. Install playwright or set NODE_PATH / KINO_PLAYWRIGHT_PATH.');
    process.exit(1);
  }
}

const cfg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const { spec, base_dir, out_dir, ffmpeg_bin } = cfg;

const launchOpts = { headless: true };
if (process.env.KINO_CHROMIUM_BIN) {
  launchOpts.executablePath = process.env.KINO_CHROMIUM_BIN;
}

const findFallbackBrowserBins = () => {
  const bins = [];
  const cacheDirs = [
    process.env.PLAYWRIGHT_BROWSERS_PATH,
    path.join(os.homedir(), 'Library', 'Caches', 'ms-playwright'),
    path.join(os.homedir(), '.cache', 'ms-playwright'),
  ].filter(Boolean);
  for (const dir of cacheDirs) {
    if (!fs.existsSync(dir)) continue;
    const entries = fs.readdirSync(dir)
      .filter((n) => n.startsWith('chromium_headless_shell-') || n.startsWith('chromium-'))
      .sort()
      .reverse();
    for (const name of entries) {
      const root = path.join(dir, name);
      for (const rel of [
        'chrome-headless-shell-mac-arm64/chrome-headless-shell',
        'chrome-headless-shell-mac/chrome-headless-shell',
        'chrome-mac/headless_shell',
        'chrome-linux/headless_shell',
        'chrome-mac/Chromium.app/Contents/MacOS/Chromium',
        'chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing',
        'chrome-linux/chrome',
      ]) {
        const cand = path.join(root, rel);
        if (fs.existsSync(cand)) bins.push(cand);
      }
    }
  }
  for (const sys of [
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
  ]) {
    if (fs.existsSync(sys)) bins.push(sys);
  }
  return bins;
};

const launchBrowser = async () => {
  try {
    return await playwright.chromium.launch(launchOpts);
  } catch (primaryErr) {
    if (launchOpts.executablePath) throw primaryErr;
    for (const bin of findFallbackBrowserBins()) {
      try {
        return await playwright.chromium.launch({ ...launchOpts, executablePath: bin });
      } catch {}
    }
    throw primaryErr;
  }
};

const browser = await launchBrowser();
const dpr = spec.scale || 2;
const ctxOpts = {
  viewport: { width: spec.viewport[0], height: spec.viewport[1] },
  deviceScaleFactor: dpr,
};
if (spec.color_scheme) ctxOpts.colorScheme = spec.color_scheme;
if (spec.storage_state) {
  const sp = path.isAbsolute(spec.storage_state) ? spec.storage_state : path.join(base_dir, spec.storage_state);
  if (fs.existsSync(sp)) ctxOpts.storageState = sp;
}

const context = await browser.newContext(ctxOpts);
const page = await context.newPage();

let blockedWrites = 0;
const allowWrites = Array.isArray(spec.allow_writes) ? spec.allow_writes : [];
const isGraphqlRead = (req) => {
  if (req.method() !== 'POST') return false;
  const raw = req.postData();
  if (!raw) return false;
  try {
    const parsed = JSON.parse(raw);
    if (typeof parsed.query === 'string') {
      return !/^\s*mutation\b/i.test(parsed.query);
    }
  } catch {}
  return false;
};
const attachWriteBlocker = async (targetPage) => {
  if (spec.block_writes === false) return;
  await targetPage.route('**/*', (route) => {
    const req = route.request();
    const m = req.method();
    if (['POST', 'PUT', 'PATCH', 'DELETE'].includes(m)) {
      const u = req.url();
      if (allowWrites.some((pat) => u.includes(pat)) || isGraphqlRead(req)) {
        return route.continue();
      }
      blockedWrites += 1;
      return route.fulfill({ status: 204, body: '' });
    }
    return route.continue();
  });
};

await attachWriteBlocker(page);

let clockInstalled = false;
if (spec.clock && page.clock) {
  await page.clock.install({ time: new Date(spec.clock) });
  clockInstalled = true;
}

const applyHideOn = async (targetPage, sels, scoped) => {
  if (!sels || sels.length === 0) return;
  const css = sels.map((s) => `${s} { display: none !important; visibility: hidden !important; }`).join('\n');
  if (scoped) {
    await targetPage.evaluate((text) => {
      const style = document.createElement('style');
      style.setAttribute('data-kino-shot-hide', '1');
      style.textContent = text;
      document.head.appendChild(style);
    }, css);
  } else {
    await targetPage.addStyleTag({ content: css });
  }
};

const clearShotHideOn = async (targetPage) => {
  await targetPage.evaluate(() => {
    document.querySelectorAll('style[data-kino-shot-hide]').forEach((el) => el.remove());
  });
};

const navigateOn = async (targetPage, targetUrl, waitUntilOpt) => {
  const mode = waitUntilOpt || spec.wait_until || 'networkidle';
  if (waitUntilOpt || spec.wait_until) {
    await targetPage.goto(targetUrl, { waitUntil: mode });
  } else {
    try {
      await targetPage.goto(targetUrl, { waitUntil: 'networkidle', timeout: 12000 });
    } catch {
      await targetPage.waitForLoadState('load', { timeout: 15000 }).catch(() => {});
    }
  }
  await targetPage.evaluate(() => (document.fonts ? document.fonts.ready : Promise.resolve())).catch(() => {});
};

const r2 = (n) => Math.round(n * 100) / 100;
const r3 = (n) => Math.round(n * 1000) / 1000;

const selectorCenterOn = async (targetPage, sel) => {
  const el = await targetPage.$(sel);
  if (!el) return null;
  const b = await el.boundingBox();
  if (!b) return null;
  return [r2(b.x + b.width * 0.5), r2(b.y + b.height * 0.5)];
};

const measureSelectorsOn = async (targetPage, scopeName, selMap, targetBoxes, missingList) => {
  if (!selMap) return;
  for (const [key, sel] of Object.entries(selMap)) {
    const el = await targetPage.$(sel);
    if (el) {
      const b = await el.boundingBox();
      if (b) {
        const rect = [r2(b.x), r2(b.y), r2(b.width), r2(b.height)];
        targetBoxes[key] = rect;
        targetBoxes[`${scopeName}.${key}`] = rect;
      } else {
        missingList.push(`${scopeName}.${key} (${sel}): zero bounding box`);
      }
    } else {
      missingList.push(`${scopeName}.${key} (${sel})`);
    }
  }
};

const nudgeCompositorOn = async (targetPage) => {
  await targetPage.evaluate(() => {
    let el = document.getElementById('__kino_pulse');
    if (!el) {
      el = document.createElement('div');
      el.id = '__kino_pulse';
      el.style.cssText = 'position:fixed;top:0;left:0;width:1px;height:1px;pointer-events:none;z-index:2147483647;background:#808080;opacity:0.004;';
      document.documentElement.appendChild(el);
    }
    el.style.opacity = el.style.opacity === '0.004' ? '0.008' : '0.004';
  });
};

const removePulseOn = async (targetPage) => {
  await targetPage.evaluate(() => {
    const el = document.getElementById('__kino_pulse');
    if (el) el.remove();
  }).catch(() => {});
};

const applyHide = (sels, scoped) => applyHideOn(page, sels, scoped);
const clearShotHide = () => clearShotHideOn(page);
const navigate = (u, w) => navigateOn(page, u, w);
const selectorCenter = (sel) => selectorCenterOn(page, sel);
const measureSelectors = (scopeName, selMap, targetBoxes, missingList) =>
  measureSelectorsOn(page, scopeName, selMap, targetBoxes, missingList);

const hasClips = Array.isArray(spec.clips) && spec.clips.length > 0;
const shotList = (spec.shots && spec.shots.length > 0)
  ? spec.shots
  : (hasClips ? [] : [{ name: 'capture', selectors: {} }]);

if (shotList.length > 0 || (spec.clips || []).some((c) => c.share_state)) {
  await navigate(spec.url, spec.wait_until);
  await applyHide(spec.hide, false);
}

const boxes = {};
const shots = [];
const clips = [];
const eventsClips = {};
const missingSelectors = [];

for (const shot of shotList) {
  if (shot.url) {
    await navigate(shot.url, shot.wait_until);
    await applyHide(spec.hide, false);
  } else {
    await clearShotHide();
  }
  await applyHide(shot.hide, true);
  if (shot.wait_for) {
    await page.waitForSelector(shot.wait_for, { state: 'visible', timeout: 15000 });
  }
  if (shot.hover) {
    await page.hover(shot.hover);
  }
  if (shot.click) {
    await page.click(shot.click);
  }
  if (shot.click_pos) {
    await page.mouse.click(shot.click_pos[0], shot.click_pos[1]);
  }
  if (shot.type) {
    const tcfg = shot.type;
    if (tcfg.selector) {
      await page.click(tcfg.selector);
      if (tcfg.clear) {
        await page.fill(tcfg.selector, '');
      }
    }
    await page.keyboard.type(tcfg.text, { delay: tcfg.delay_ms ?? 45 });
  }
  if (shot.press) {
    await page.keyboard.press(shot.press);
  }
  if (shot.scroll) {
    const sc = shot.scroll;
    let sx = sc.x ?? spec.viewport[0] * 0.5;
    let sy = sc.y ?? spec.viewport[1] * 0.5;
    if (sc.selector) {
      const c = await selectorCenter(sc.selector);
      if (c) { sx = c[0]; sy = c[1]; }
    }
    await page.mouse.move(sx, sy);
    const steps = Math.max(1, sc.steps || 12);
    for (let i = 0; i < steps; i++) {
      await page.mouse.wheel((sc.dx || 0) / steps, (sc.dy || 0) / steps);
      await page.waitForTimeout(16);
    }
  }
  if (shot.drag) {
    const d = shot.drag;
    const from = d.from || (d.from_selector ? await selectorCenter(d.from_selector) : null);
    const to = d.to || (d.to_selector ? await selectorCenter(d.to_selector) : null);
    if (from && to) {
      const steps = d.steps ?? 30;
      const fdir = d.frames_dir ? path.join(out_dir, d.frames_dir) : null;
      if (fdir) fs.mkdirSync(fdir, { recursive: true });
      await page.mouse.move(from[0], from[1]);
      await page.mouse.down();
      for (let i = 0; i <= steps; i++) {
        const u = steps > 0 ? i / steps : 1;
        const x = from[0] + (to[0] - from[0]) * u;
        const y = from[1] + (to[1] - from[1]) * u;
        await page.mouse.move(x, y);
        if (fdir) {
          const fp = path.join(fdir, `frame_${String(i).padStart(4, '0')}.png`);
          await page.screenshot({ path: fp });
        }
      }
      await page.mouse.up();
    }
  }
  if (shot.eval) {
    await page.evaluate(shot.eval);
  }
  if (shot.wait_ms && shot.wait_ms > 0) {
    await page.waitForTimeout(shot.wait_ms);
  }
  await measureSelectors(shot.name, shot.selectors, boxes, missingSelectors);
  const pngPath = path.join(out_dir, `${shot.name}.png`);
  await page.screenshot({ path: pngPath });
  shots.push(pngPath);
}

const easeInOut = (u) => (u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2);

const encodeClipConcat = (ffmpeg, frameEntries, totalDur, fps, outMp4, targetW, targetH) => {
  const listPath = path.join(path.dirname(frameEntries[0].file), 'concat.txt');
  const lines = [];
  for (let i = 0; i < frameEntries.length; i++) {
    const f = frameEntries[i];
    const nextTs = i + 1 < frameEntries.length ? frameEntries[i + 1].ts : totalDur;
    const dur = Math.max(1 / Math.max(fps, 1), nextTs - f.ts);
    const esc = f.file.replace(/'/g, "'\\''");
    lines.push(`file '${esc}'`);
    lines.push(`duration ${dur.toFixed(6)}`);
  }
  const lastEsc = frameEntries[frameEntries.length - 1].file.replace(/'/g, "'\\''");
  lines.push(`file '${lastEsc}'`);
  fs.writeFileSync(listPath, lines.join('\n') + '\n');

  const evenW = Math.floor(targetW / 2) * 2;
  const evenH = Math.floor(targetH / 2) * 2;
  execFileSync(ffmpeg, [
    '-y',
    '-f', 'concat',
    '-safe', '0',
    '-i', listPath,
    '-vf', `scale=${evenW}:${evenH}:flags=lanczos`,
    '-r', String(fps),
    '-vsync', 'cfr',
    '-t', totalDur.toFixed(4),
    '-c:v', 'libx264',
    '-pix_fmt', 'yuv420p',
    '-preset', 'veryfast',
    '-crf', '14',
    '-movflags', '+faststart',
    outMp4,
  ], { stdio: 'pipe' });
};

const encodeClipSeq = (ffmpeg, tmpDir, fps, outMp4, targetW, targetH) => {
  const evenW = Math.floor(targetW / 2) * 2;
  const evenH = Math.floor(targetH / 2) * 2;
  execFileSync(ffmpeg, [
    '-y',
    '-framerate', String(fps),
    '-i', path.join(tmpDir, 'f_%06d.png'),
    '-vf', `scale=${evenW}:${evenH}:flags=lanczos`,
    '-c:v', 'libx264',
    '-pix_fmt', 'yuv420p',
    '-preset', 'veryfast',
    '-crf', '14',
    '-movflags', '+faststart',
    outMp4,
  ], { stdio: 'pipe' });
};

for (const clip of (spec.clips || [])) {
  const isolated = !clip.share_state;
  const clipCtx = isolated ? await browser.newContext(ctxOpts) : context;
  const cPage = isolated ? await clipCtx.newPage() : page;
  let clipClock = isolated ? false : clockInstalled;
  if (isolated) {
    await attachWriteBlocker(cPage);
    if (spec.clock && cPage.clock) {
      await cPage.clock.install({ time: new Date(spec.clock) });
      clipClock = true;
    }
    await navigateOn(cPage, clip.url || spec.url, clip.wait_until);
    await applyHideOn(cPage, spec.hide, false);
  } else if (clip.url) {
    await navigateOn(cPage, clip.url, clip.wait_until);
    await applyHideOn(cPage, spec.hide, false);
  } else {
    await clearShotHideOn(cPage);
  }
  await applyHideOn(cPage, clip.hide, true);

  const fps = Math.max(1, clip.fps || 60);
  const mode = clip.mode || 'realtime';
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), `kino_clip_${clip.name}_`));
  const outMp4 = path.join(out_dir, `${clip.name}.mp4`);

  const clipBoxes = {};
  const waypoints = [];
  const clicks = [];
  const drags = [];
  const keys = [];
  let cursor = [r2(spec.viewport[0] * 0.5), r2(spec.viewport[1] * 0.5)];
  const cSelCenter = (sel) => selectorCenterOn(cPage, sel);
  const cMeasure = (scopeName, selMap) => measureSelectorsOn(cPage, scopeName, selMap, clipBoxes, missingSelectors);

  try {
    await cMeasure(clip.name, clip.selectors);
    Object.assign(boxes, clipBoxes);

    if (mode === 'step') {
      await cPage.addStyleTag({ content: 'html, body, * { scroll-behavior: auto !important; }' }).catch(() => {});
      if (!clipClock && cPage.clock) {
        await cPage.clock.install();
        clipClock = true;
      }
      const dtMs = 1000 / fps;
      let frameIdx = 0;
      // Events affect the next encoded frame, including after an extra snapshot.
      const nextTime = () => r3(frameIdx / fps);

      const snapFrame = async () => {
        const fp = path.join(tmpDir, `f_${String(frameIdx).padStart(6, '0')}.png`);
        await cPage.screenshot({ path: fp });
        frameIdx += 1;
      };

      const stepTime = async (ms) => {
        const n = Math.max(1, Math.round(ms / dtMs));
        for (let i = 0; i < n; i++) {
          if (clipClock && cPage.clock) {
            await cPage.clock.fastForward(dtMs);
          } else {
            await cPage.waitForTimeout(Math.max(1, Math.round(dtMs)));
          }
          await snapFrame();
        }
      };

      const stepMoveTo = async (target, durMs) => {
        const from = [cursor[0], cursor[1]];
        const n = Math.max(1, Math.round((durMs || 360) / dtMs));
        waypoints.push({ t: r3((frameIdx - 1) / fps), pos: [r2(from[0]), r2(from[1])], ease: 'in_out_cubic' });
        for (let i = 1; i <= n; i++) {
          const u = easeInOut(i / n);
          const x = from[0] + (target[0] - from[0]) * u;
          const y = from[1] + (target[1] - from[1]) * u;
          cursor = [r2(x), r2(y)];
          await cPage.mouse.move(x, y);
          if (clipClock && cPage.clock) {
            await cPage.clock.fastForward(dtMs);
          }
          await snapFrame();
        }
        waypoints.push({ t: r3((frameIdx - 1) / fps), pos: [r2(cursor[0]), r2(cursor[1])], ease: 'hold' });
      };

      await cPage.mouse.move(cursor[0], cursor[1]);
      await snapFrame();
      waypoints.push({ t: 0, pos: [cursor[0], cursor[1]], ease: 'hold' });
      if ((clip.settle_ms ?? 300) > 0) {
        await stepTime(clip.settle_ms ?? 300);
      }

      for (const step of (clip.steps || [])) {
        switch (step.action) {
          case 'wait':
            if (step.ms > 0) await stepTime(step.ms);
            break;
          case 'wait_for':
            await cPage.waitForSelector(step.selector, { state: step.state || 'visible', timeout: step.timeout_ms || 15000 });
            await snapFrame();
            break;
          case 'move': {
            const target = step.to || (step.selector ? await cSelCenter(step.selector) : null);
            if (target) await stepMoveTo(target, step.duration_ms ?? 380);
            break;
          }
          case 'hover': {
            const target = await cSelCenter(step.selector);
            if (target) {
              await stepMoveTo(target, step.duration_ms ?? 340);
            } else {
              missingSelectors.push(`${clip.name}.hover (${step.selector})`);
            }
            break;
          }
          case 'click': {
            const target = step.pos || (step.selector ? await cSelCenter(step.selector) : null);
            if (target) {
              await stepMoveTo(target, step.move_ms ?? 340);
              const clickT = nextTime();
              await cPage.mouse.down();
              await stepTime(step.hold_ms ?? 60);
              await cPage.mouse.up();
              clicks.push({ t: clickT, pos: [cursor[0], cursor[1]], target: step.selector || undefined });
              await snapFrame();
            } else if (step.selector) {
              missingSelectors.push(`${clip.name}.click (${step.selector})`);
            }
            break;
          }
          case 'type': {
            if (step.selector) {
              const alreadyFocused = await cPage.evaluate((sel) => {
                const el = document.querySelector(sel);
                return !!el && (document.activeElement === el || el.contains(document.activeElement));
              }, step.selector).catch(() => false);
              if (!alreadyFocused) {
                const target = await cSelCenter(step.selector);
                if (target) {
                  await stepMoveTo(target, 280);
                  const clickT = nextTime();
                  await cPage.click(step.selector);
                  clicks.push({ t: clickT, pos: [cursor[0], cursor[1]], target: step.selector });
                }
              }
              if (step.clear) await cPage.fill(step.selector, '');
            }
            const delay = Math.max(16, step.delay_ms ?? 45);
            for (const ch of step.text) {
              keys.push({ t: nextTime(), key: ch });
              await cPage.keyboard.type(ch, { delay: 0 });
              await stepTime(delay);
            }
            break;
          }
          case 'press': {
            keys.push({ t: nextTime(), key: step.key });
            await cPage.keyboard.press(step.key);
            await stepTime(50);
            break;
          }
          case 'scroll': {
            let sx = step.x ?? cursor[0];
            let sy = step.y ?? cursor[1];
            if (step.selector) {
              const c = await cSelCenter(step.selector);
              if (c) { sx = c[0]; sy = c[1]; }
            }
            await stepMoveTo([sx, sy], 220);
            const totalMs = step.duration_ms || Math.max(240, (step.steps || 12) * 32);
            const framesN = Math.max(1, Math.round(totalMs / dtMs));
            let prevU = 0;
            for (let i = 1; i <= framesN; i++) {
              const u = easeInOut(i / framesN);
              const du = u - prevU;
              prevU = u;
              await cPage.mouse.wheel((step.dx || 0) * du, (step.dy || 0) * du);
              if (clipClock && cPage.clock) {
                await cPage.clock.fastForward(dtMs);
              }
              await snapFrame();
            }
            break;
          }
          case 'drag': {
            const from = step.from || (step.from_selector ? await cSelCenter(step.from_selector) : null);
            const to = step.to || (step.to_selector ? await cSelCenter(step.to_selector) : null);
            if (from && to) {
              await stepMoveTo(from, 280);
              const fromT = nextTime();
              await cPage.mouse.down();
              const dur = step.duration_ms ?? Math.max(240, (step.steps || 30) * 16);
              await stepMoveTo(to, dur);
              const toT = nextTime();
              await cPage.mouse.up();
              drags.push({ from_t: fromT, to_t: toT, from: [r2(from[0]), r2(from[1])], to: [r2(to[0]), r2(to[1])] });
              await snapFrame();
            }
            break;
          }
          case 'eval':
            await cPage.evaluate(step.script);
            await snapFrame();
            break;
          case 'measure':
            await cMeasure(clip.name, step.selectors);
            Object.assign(boxes, clipBoxes);
            break;
        }
      }

      if ((clip.tail_ms ?? 600) > 0) {
        await stepTime(clip.tail_ms ?? 600);
      }

      const targetW = Math.round(spec.viewport[0] * dpr);
      const targetH = Math.round(spec.viewport[1] * dpr);
      encodeClipSeq(ffmpeg_bin, tmpDir, fps, outMp4, targetW, targetH);
      const duration = nextTime();
      clips.push(outMp4);
      eventsClips[clip.name] = {
        video: `${clip.name}.mp4`,
        fps,
        duration,
        viewport: spec.viewport,
        scale: dpr,
        waypoints,
        clicks,
        drags,
        keys,
        boxes: clipBoxes,
      };
    } else {
      const cdp = await clipCtx.newCDPSession(cPage);
      const frames = [];
      let fIdx = 0;
      let startMs = performance.now();
      const nowSec = () => Math.max(0, (performance.now() - startMs) / 1000);

      cdp.on('Page.screencastFrame', (ev) => {
        const ts = nowSec();
        const file = path.join(tmpDir, `f_${String(fIdx++).padStart(6, '0')}.png`);
        fs.writeFileSync(file, Buffer.from(ev.data, 'base64'));
        frames.push({ file, ts });
        cdp.send('Page.screencastFrameAck', { sessionId: ev.sessionId }).catch(() => {});
      });

      const targetW = Math.round(spec.viewport[0] * dpr);
      const targetH = Math.round(spec.viewport[1] * dpr);
      await cdp.send('Page.startScreencast', {
        format: 'png',
        maxWidth: targetW,
        maxHeight: targetH,
        everyNthFrame: 1,
      });
      startMs = performance.now();
      await nudgeCompositorOn(cPage);
      await cPage.mouse.move(cursor[0], cursor[1]);
      waypoints.push({ t: 0, pos: [cursor[0], cursor[1]], ease: 'hold' });

      const smoothMove = async (target, durMs) => {
        const from = [cursor[0], cursor[1]];
        const totalMs = Math.max(40, durMs || 380);
        const stepsN = Math.max(4, Math.round(totalMs / 16));
        const t0 = nowSec();
        waypoints.push({ t: r3(t0), pos: [r2(from[0]), r2(from[1])], ease: 'in_out_cubic' });
        const stepStart = performance.now();
        for (let i = 1; i <= stepsN; i++) {
          const u = easeInOut(i / stepsN);
          const x = from[0] + (target[0] - from[0]) * u;
          const y = from[1] + (target[1] - from[1]) * u;
          cursor = [r2(x), r2(y)];
          await cPage.mouse.move(x, y);
          const want = stepStart + (totalMs * i) / stepsN;
          const rem = want - performance.now();
          if (rem > 2) await cPage.waitForTimeout(rem);
        }
        waypoints.push({ t: r3(nowSec()), pos: [r2(cursor[0]), r2(cursor[1])], ease: 'hold' });
      };

      if ((clip.settle_ms ?? 300) > 0) {
        await cPage.waitForTimeout(clip.settle_ms ?? 300);
      }

      for (const step of (clip.steps || [])) {
        switch (step.action) {
          case 'wait':
            if (step.ms > 0) await cPage.waitForTimeout(step.ms);
            break;
          case 'wait_for':
            await cPage.waitForSelector(step.selector, { state: step.state || 'visible', timeout: step.timeout_ms || 15000 });
            break;
          case 'move': {
            const target = step.to || (step.selector ? await cSelCenter(step.selector) : null);
            if (target) await smoothMove(target, step.duration_ms ?? 380);
            break;
          }
          case 'hover': {
            const target = await cSelCenter(step.selector);
            if (target) {
              await smoothMove(target, step.duration_ms ?? 340);
            } else {
              missingSelectors.push(`${clip.name}.hover (${step.selector})`);
            }
            break;
          }
          case 'click': {
            const target = step.pos || (step.selector ? await cSelCenter(step.selector) : null);
            if (target) {
              await smoothMove(target, step.move_ms ?? 340);
              const clickT = r3(nowSec());
              await cPage.mouse.down();
              await cPage.waitForTimeout(step.hold_ms ?? 55);
              await cPage.mouse.up();
              clicks.push({ t: clickT, pos: [cursor[0], cursor[1]], target: step.selector || undefined });
              await nudgeCompositorOn(cPage);
            } else if (step.selector) {
              missingSelectors.push(`${clip.name}.click (${step.selector})`);
            }
            break;
          }
          case 'type': {
            if (step.selector) {
              const alreadyFocused = await cPage.evaluate((sel) => {
                const el = document.querySelector(sel);
                return !!el && (document.activeElement === el || el.contains(document.activeElement));
              }, step.selector).catch(() => false);
              if (!alreadyFocused) {
                const target = await cSelCenter(step.selector);
                if (target) {
                  await smoothMove(target, 280);
                  const clickT = r3(nowSec());
                  await cPage.click(step.selector);
                  clicks.push({ t: clickT, pos: [cursor[0], cursor[1]], target: step.selector });
                }
              }
              if (step.clear) await cPage.fill(step.selector, '');
            }
            const delay = Math.max(12, step.delay_ms ?? 45);
            for (const ch of step.text) {
              keys.push({ t: r3(nowSec()), key: ch });
              await cPage.keyboard.type(ch, { delay: 0 });
              await cPage.waitForTimeout(delay);
            }
            break;
          }
          case 'press': {
            keys.push({ t: r3(nowSec()), key: step.key });
            await cPage.keyboard.press(step.key);
            await cPage.waitForTimeout(40);
            break;
          }
          case 'scroll': {
            let sx = step.x ?? cursor[0];
            let sy = step.y ?? cursor[1];
            if (step.selector) {
              const c = await cSelCenter(step.selector);
              if (c) { sx = c[0]; sy = c[1]; }
            }
            await smoothMove([sx, sy], 220);
            const totalMs = step.duration_ms || Math.max(240, (step.steps || 12) * 24);
            const stepsN = Math.max(step.steps || 12, Math.round(totalMs / 16));
            const scrollStart = performance.now();
            let prevU = 0;
            for (let i = 1; i <= stepsN; i++) {
              const u = easeInOut(i / stepsN);
              const du = u - prevU;
              prevU = u;
              await cPage.mouse.wheel((step.dx || 0) * du, (step.dy || 0) * du);
              const want = scrollStart + (totalMs * i) / stepsN;
              const rem = want - performance.now();
              if (rem > 2) await cPage.waitForTimeout(rem);
            }
            break;
          }
          case 'drag': {
            const from = step.from || (step.from_selector ? await cSelCenter(step.from_selector) : null);
            const to = step.to || (step.to_selector ? await cSelCenter(step.to_selector) : null);
            if (from && to) {
              await smoothMove(from, 280);
              const fromT = r3(nowSec());
              await cPage.mouse.down();
              const dur = step.duration_ms ?? Math.max(260, (step.steps || 30) * 16);
              await smoothMove(to, dur);
              const toT = r3(nowSec());
              await cPage.mouse.up();
              drags.push({ from_t: fromT, to_t: toT, from: [r2(from[0]), r2(from[1])], to: [r2(to[0]), r2(to[1])] });
              await nudgeCompositorOn(cPage);
            }
            break;
          }
          case 'eval':
            await cPage.evaluate(step.script);
            await nudgeCompositorOn(cPage);
            break;
          case 'measure':
            await cMeasure(clip.name, step.selectors);
            Object.assign(boxes, clipBoxes);
            break;
        }
      }

      if ((clip.tail_ms ?? 600) > 0) {
        await cPage.waitForTimeout(clip.tail_ms ?? 600);
      }
      await nudgeCompositorOn(cPage);
      await cPage.waitForTimeout(60);
      const totalDur = Math.max(0.1, nowSec());
      await cdp.send('Page.stopScreencast');
      await cdp.detach().catch(() => {});
      await removePulseOn(cPage);

      if (frames.length === 0) {
        const fp = path.join(tmpDir, 'f_000000.png');
        await cPage.screenshot({ path: fp });
        frames.push({ file: fp, ts: 0 });
      }
      frames[0].ts = 0;
      encodeClipConcat(ffmpeg_bin, frames, totalDur, fps, outMp4, targetW, targetH);

      clips.push(outMp4);
      eventsClips[clip.name] = {
        video: `${clip.name}.mp4`,
        fps,
        duration: r3(totalDur),
        viewport: spec.viewport,
        scale: dpr,
        waypoints,
        clicks,
        drags,
        keys,
        boxes: clipBoxes,
      };
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
    if (isolated) {
      await clipCtx.close().catch(() => {});
    }
  }
}

const boxesPath = path.join(out_dir, 'boxes.json');
fs.writeFileSync(boxesPath, JSON.stringify({ viewport: spec.viewport, scale: dpr, boxes }, null, 2));

let eventsFile = null;
if (Object.keys(eventsClips).length > 0) {
  eventsFile = path.join(out_dir, 'events.json');
  fs.writeFileSync(eventsFile, JSON.stringify({
    viewport: spec.viewport,
    scale: dpr,
    clips: eventsClips,
  }, null, 2));
}

await browser.close();

process.stdout.write(JSON.stringify({
  out_dir,
  boxes_file: boxesPath,
  events_file: eventsFile,
  shots,
  clips,
  box_count: Object.keys(boxes).length,
  blocked_writes: blockedWrites,
  missing_selectors: missingSelectors,
  elapsed_ms: 0,
}));
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_typos_and_missing_click_targets_before_capture() {
        let spec = |step: serde_json::Value| {
            serde_json::from_value::<CaptureSpec>(serde_json::json!({
                "url":"app.html", "clips":[{"name":"demo", "steps":[step]}]
            }))
        };
        let typo = spec(serde_json::json!({"action":"click","selecter":"#go"}));
        assert!(typo.unwrap_err().to_string().contains("selecter"));
        let missing = spec(serde_json::json!({"action":"click"})).unwrap();
        assert!(
            validate_clips(&missing)
                .unwrap_err()
                .to_string()
                .contains("/clips/0/steps/0")
        );
        let valid = spec(serde_json::json!({"action":"click","pos":[0,0]})).unwrap();
        validate_clips(&valid).unwrap();
    }

    #[test]
    fn strips_windows_verbatim_prefixes() {
        assert_eq!(
            strip_verbatim_prefix(r"\\?\C:\Users\a b\demo").as_deref(),
            Some(r"C:\Users\a b\demo")
        );
        assert_eq!(
            strip_verbatim_prefix(r"\\?\UNC\server\share\x").as_deref(),
            Some(r"\\server\share\x")
        );
        assert_eq!(strip_verbatim_prefix("/home/a/demo"), None);
    }

    #[test]
    fn resolves_relative_local_html_and_preserves_remote_urls() {
        let base = Path::new("/tmp/kino-demo");
        assert_eq!(
            resolve_capture_url("https://example.com/app", base),
            "https://example.com/app"
        );
        assert_eq!(
            resolve_capture_url("http://localhost:3000/?a=1", base),
            "http://localhost:3000/?a=1"
        );
        assert_eq!(
            resolve_capture_url("file:///tmp/app.html", base),
            "file:///tmp/app.html"
        );
        let local = resolve_capture_url("my app.html?step=2#top", base);
        assert!(local.starts_with("file:///"), "got {local}");
        assert!(local.ends_with("/my%20app.html?step=2#top"), "got {local}");
    }
}
