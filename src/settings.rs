//! Preferences saved between launches, as JSON in the user's config folder.

use crate::bambu::PrinterConfig;
use crate::ui::theme::Accent;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub onboarded: bool,
    pub accent: Accent,
    pub theme: ThemeMode,
    pub intents: Vec<String>,
    pub experience: Option<String>,
    pub has_bambu: Option<bool>,
    pub printer: PrinterConfig,
    pub last_project: Option<PathBuf>,
    /// Grid step for moving objects, in mm. 0 turns the grid off.
    pub snap_grid: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            onboarded: false,
            accent: Accent::Blue,
            theme: ThemeMode::System,
            intents: Vec::new(),
            experience: None,
            has_bambu: None,
            printer: PrinterConfig::default(),
            last_project: None,
            snap_grid: 1.0,
        }
    }
}

static READ_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stop writing settings to disk (used by snapshot runs).
pub fn set_read_only() {
    READ_ONLY.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("de", "LikeCapitalism", "PolarCAD")
}

pub fn config_path() -> Option<PathBuf> {
    dirs().map(|d| d.config_dir().join("settings.json"))
}

/// Where exported files go before they are handed to Bambu Studio.
pub fn export_dir() -> PathBuf {
    let dir = dirs()
        .map(|d| d.data_dir().join("Exports"))
        .unwrap_or_else(|| std::env::temp_dir().join("PolarCAD"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl Settings {
    pub fn load() -> Self {
        config_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if READ_ONLY.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let Some(path) = config_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
                #[cfg(unix)]
                {
                    // The file holds the printer's access code.
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
    }
}
