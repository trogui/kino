use crate::scene::ResolvedScene;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    Auto,
    Ultrafast,
    Cpu,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendInfo {
    pub name: String,
    pub available: bool,
    pub gpu: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct FrameOptions {
    pub at: f64,
    pub size: Option<String>,
    pub alpha: bool,
    pub base_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct SheetOptions {
    pub count: usize,
    pub times: Option<Vec<f64>>,
    pub columns: Option<usize>,
    pub base_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub shot: Option<String>,
    pub quality: String,
    pub size: Option<String>,
    pub fps: Option<f64>,
    pub codec: Option<String>,
    pub crf: Option<u8>,
    pub bitrate: Option<String>,
    pub max_bitrate: Option<String>,
    pub workers: Option<String>,
    pub keep_parts: bool,
    pub alpha: bool,
    pub base_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderResult {
    pub output: String,
    pub backend: String,
    pub elapsed_ms: u64,
    pub detail: String,
}

pub trait Backend {
    fn info(&self) -> BackendInfo;

    fn render_frame(
        &self,
        scene: &ResolvedScene,
        out: &Path,
        opts: &FrameOptions,
    ) -> anyhow::Result<RenderResult>;

    fn render_sheet(
        &self,
        scene: &ResolvedScene,
        out: &Path,
        opts: &SheetOptions,
    ) -> anyhow::Result<RenderResult>;

    fn render_video(
        &self,
        scene: &ResolvedScene,
        out: &Path,
        opts: &RenderOptions,
    ) -> anyhow::Result<RenderResult>;

    fn extract_beats(&self, audio: &Path) -> anyhow::Result<Value>;
}
