//! Find Bambu Studio and hand it a model to slice.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn find() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        candidates.push("/Applications/BambuStudio.app".into());
        candidates.push("/Applications/Bambu Studio.app".into());
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(Path::new(&home).join("Applications/BambuStudio.app"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                candidates.push(Path::new(&base).join("Bambu Studio/bambu-studio.exe"));
                candidates.push(Path::new(&base).join("Programs/Bambu Studio/bambu-studio.exe"));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                candidates.push(dir.join("bambu-studio"));
            }
        }
        candidates.push("/var/lib/flatpak/exports/bin/com.bambulab.BambuStudio".into());
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(Path::new(&home).join(".local/share/flatpak/exports/bin/com.bambulab.BambuStudio"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Open `file` in Bambu Studio, or say why that did not work.
pub fn open(studio: &Path, file: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg("-a").arg(studio).arg(file).spawn();
    #[cfg(not(target_os = "macos"))]
    let result = Command::new(studio).arg(file).spawn();
    result.map(|_| ()).map_err(|e| format!("Could not start Bambu Studio: {e}"))
}

/// Show a file in Finder, Explorer or the Linux file manager.
pub fn reveal(file: &Path) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("-R").arg(file).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(format!("/select,{}", file.display())).spawn();
    #[cfg(target_os = "linux")]
    if let Some(dir) = file.parent() {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

pub const DOWNLOAD_URL: &str = "https://bambulab.com/en/download/studio";
