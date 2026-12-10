use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Deserialize, Serialize)]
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
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CaptureDrag {
    pub from: [f64; 2],
    pub to: [f64; 2],
    #[serde(default = "default_drag_steps")]
    pub steps: u32,
    #[serde(default)]
    pub frames_dir: Option<String>,
}

fn default_drag_steps() -> u32 {
    30
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CaptureShot {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub wait_until: Option<String>,
    #[serde(default)]
    pub click: Option<String>,
    #[serde(default)]
    pub hover: Option<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureReport {
    pub out_dir: String,
    pub boxes_file: String,
    pub shots: Vec<String>,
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

pub fn run_capture(spec_path: &Path, out_override: Option<&Path>) -> Result<CaptureReport> {
    let started = Instant::now();
    let raw = std::fs::read_to_string(spec_path)
        .with_context(|| format!("failed to read capture spec {}", spec_path.display()))?;
    let spec: CaptureSpec = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse capture spec {}", spec_path.display()))?;

    let base_dir = spec_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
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
        "base_dir": base_dir.canonicalize().unwrap_or_else(|_| base_dir.to_path_buf()),
        "out_dir": out_dir.canonicalize().unwrap_or_else(|_| out_dir.clone()),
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
    let mut cur = base_dir
        .canonicalize()
        .unwrap_or_else(|_| base_dir.to_path_buf());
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
            for entry in entries.flatten() {
                let nm = entry.path().join("node_modules");
                if nm.join("playwright").is_dir() || nm.join("playwright-core").is_dir() {
                    node_paths.push(nm.display().to_string());
                }
            }
        }
    }

    let mut cmd = Command::new("node");
    cmd.arg(&script_path).arg(&config_path);
    if !node_paths.is_empty() {
        cmd.env("NODE_PATH", node_paths.join(":"));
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
import path from 'node:path';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
let playwright;
try {
  playwright = require('playwright');
} catch {
  try {
    playwright = require('playwright-core');
  } catch (err) {
    console.error('Playwright not found. Install playwright or set NODE_PATH / KINO_PLAYWRIGHT_PATH.');
    process.exit(1);
  }
}

const cfg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const { spec, base_dir, out_dir } = cfg;

const launchOpts = { headless: true };
if (process.env.KINO_CHROMIUM_BIN) {
  launchOpts.executablePath = process.env.KINO_CHROMIUM_BIN;
}

const browser = await playwright.chromium.launch(launchOpts);
const ctxOpts = {
  viewport: { width: spec.viewport[0], height: spec.viewport[1] },
  deviceScaleFactor: spec.scale || 2,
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
if (spec.block_writes !== false) {
  await page.route('**/*', (route) => {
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
}

if (spec.clock && page.clock) {
  await page.clock.install({ time: new Date(spec.clock) });
}

const applyHide = async (sels, scoped) => {
  if (!sels || sels.length === 0) return;
  const css = sels.map((s) => `${s} { display: none !important; visibility: hidden !important; }`).join('\n');
  if (scoped) {
    await page.evaluate((text) => {
      const style = document.createElement('style');
      style.setAttribute('data-kino-shot-hide', '1');
      style.textContent = text;
      document.head.appendChild(style);
    }, css);
  } else {
    await page.addStyleTag({ content: css });
  }
};

const clearShotHide = async () => {
  await page.evaluate(() => {
    document.querySelectorAll('style[data-kino-shot-hide]').forEach((el) => el.remove());
  });
};

const navigate = async (targetUrl, waitUntilOpt) => {
  const mode = waitUntilOpt || spec.wait_until || 'networkidle';
  if (waitUntilOpt || spec.wait_until) {
    await page.goto(targetUrl, { waitUntil: mode });
  } else {
    try {
      await page.goto(targetUrl, { waitUntil: 'networkidle', timeout: 12000 });
    } catch {
      await page.waitForLoadState('load', { timeout: 15000 }).catch(() => {});
    }
  }
};

await navigate(spec.url, spec.wait_until);
await applyHide(spec.hide, false);

const boxes = {};
const shots = [];
const missingSelectors = [];
const shotList = spec.shots && spec.shots.length > 0 ? spec.shots : [{ name: 'capture', selectors: {} }];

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
  if (shot.drag) {
    const { from, to, steps = 30, frames_dir } = shot.drag;
    const fdir = frames_dir ? path.join(out_dir, frames_dir) : null;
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
  if (shot.wait_ms && shot.wait_ms > 0) {
    await page.waitForTimeout(shot.wait_ms);
  }
  if (shot.selectors) {
    for (const [key, sel] of Object.entries(shot.selectors)) {
      const el = await page.$(sel);
      if (el) {
        const b = await el.boundingBox();
        if (b) {
          const rect = [
            Math.round(b.x * 100) / 100,
            Math.round(b.y * 100) / 100,
            Math.round(b.width * 100) / 100,
            Math.round(b.height * 100) / 100,
          ];
          boxes[key] = rect;
          boxes[`${shot.name}.${key}`] = rect;
        } else {
          missingSelectors.push(`${shot.name}.${key} (${sel}): zero bounding box`);
        }
      } else {
        missingSelectors.push(`${shot.name}.${key} (${sel})`);
      }
    }
  }
  const pngPath = path.join(out_dir, `${shot.name}.png`);
  await page.screenshot({ path: pngPath });
  shots.push(pngPath);
}

const boxesPath = path.join(out_dir, 'boxes.json');
fs.writeFileSync(boxesPath, JSON.stringify({ viewport: spec.viewport, scale: spec.scale || 2, boxes }, null, 2));
await browser.close();

process.stdout.write(JSON.stringify({
  out_dir,
  boxes_file: boxesPath,
  shots,
  box_count: Object.keys(boxes).length,
  blocked_writes: blockedWrites,
  missing_selectors: missingSelectors,
  elapsed_ms: 0,
}));
"#;
