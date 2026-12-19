use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

pub const MIN_WINDOW_WIDTH: f32 = 260.0;
pub const MIN_WINDOW_HEIGHT: f32 = 56.0;
pub const DEFAULT_WINDOW_WIDTH: f32 = 860.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 92.0;

pub const MIN_FONT_SIZE: f32 = 14.0;
pub const MAX_FONT_SIZE: f32 = 42.0;
pub const DEFAULT_FONT_SIZE: f32 = 22.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub window_x: f32,
    pub window_y: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub volume: f32,
    pub use_capsule_bg: bool,
    pub bg_opacity: f32,
    pub font_size: f32,
    pub font_family: String,
    pub text_shadow: bool,
    pub subtitle_offset_ms: i64,
    pub loop_playback: bool,
    pub last_audio_path: Option<PathBuf>,
    pub last_subtitle_path: Option<PathBuf>,
    pub last_position_ms: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            window_x: 260.0,
            window_y: 680.0,
            window_width: DEFAULT_WINDOW_WIDTH,
            window_height: DEFAULT_WINDOW_HEIGHT,
            volume: 0.8,
            use_capsule_bg: true,
            bg_opacity: 0.8,
            font_size: DEFAULT_FONT_SIZE,
            font_family: String::new(),
            text_shadow: true,
            subtitle_offset_ms: 0,
            loop_playback: true,
            last_audio_path: None,
            last_subtitle_path: None,
            last_position_ms: 0,
        }
    }
}

pub fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("", "", "cuefloat").map(|dirs| dirs.config_dir().join("config.toml"))
}

pub fn load_config() -> AppConfig {
    let Some(path) = config_path() else {
        return AppConfig::default();
    };
    let Ok(content) = std::fs::read_to_string(&path) else {
        return AppConfig::default();
    };
    match toml::from_str::<AppConfig>(&content) {
        Ok(mut cfg) => {
            cfg.window_width = cfg.window_width.max(MIN_WINDOW_WIDTH);
            cfg.window_height = cfg.window_height.max(MIN_WINDOW_HEIGHT);
            cfg.volume = cfg.volume.clamp(0.0, 1.0);
            cfg.bg_opacity = cfg.bg_opacity.clamp(0.0, 1.0);
            cfg.font_size = cfg.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
            cfg
        }
        Err(err) => {
            eprintln!("Failed to parse {}: {err}; using defaults", path.display());
            AppConfig::default()
        }
    }
}

/// Atomically persist `AppConfig` to `%APPDATA%\cuefloat\config.toml`.
pub fn save_config(cfg: &AppConfig) -> Result<()> {
    let path = config_path().context("Unable to resolve OS config directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create config dir {}", parent.display()))?;
    }

    let serialized = toml::to_string_pretty(cfg).context("Failed to serialize AppConfig")?;
    let tmp_path = path.with_extension("toml.tmp");
    std::fs::write(&tmp_path, serialized)
        .with_context(|| format!("Failed to write temp config {}", tmp_path.display()))?;

    // On Windows, rename fails if destination exists on older filesystems; remove or rename cleanly
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::rename(&tmp_path, &path)
        .with_context(|| format!("Failed to commit config {}", path.display()))?;
    Ok(())
}
