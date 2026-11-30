//! Persist keyboard shortcut configuration in the platform settings directory.
use std::path::PathBuf;

fn shortcuts_path() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
    }?;
    Some(base.join("devkits/shortcuts.json"))
}

pub fn load_shortcuts() -> Option<String> {
    std::fs::read_to_string(shortcuts_path()?).ok()
}

pub fn save_shortcuts(data: &str) -> Result<(), String> {
    let path = shortcuts_path().ok_or("Cannot locate the settings folder")?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())
}
