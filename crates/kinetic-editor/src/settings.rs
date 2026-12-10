//! What the editor remembers between runs: where its window was, how its panels were sized,
//! whether the guides were on, and the scene it last opened.
//!
//! Kept as JSON in `editor.json` in the user's config folder (`%APPDATA%\kinetic` on
//! Windows, `~/Library/Application Support/kinetic` on macOS, `$XDG_CONFIG_HOME/kinetic` or
//! `~/.config/kinetic` elsewhere), or in `KINETIC_CONFIG_DIR` when set. A missing or
//! unreadable file means defaults; settings never stop the editor from starting.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The window's place on screen, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlace {
    /// The left edge.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The inner width.
    pub width: u32,
    /// The inner height.
    pub height: u32,
    /// Whether the window was maximized; the size above is where it restores to.
    pub maximized: bool,
}

/// Everything remembered. Fields missing from an older file take their defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    /// Where the window was; `None` lets the system place it.
    pub window: Option<WindowPlace>,
    /// The inspector panel's width, in points.
    pub inspector_width: Option<f32>,
    /// The timeline panel's height, in points.
    pub timeline_height: Option<f32>,
    /// Whether the title-safe and action-safe guides were drawn.
    pub guides: bool,
    /// Whether the scene's soundtrack was muted.
    pub muted: bool,
    /// The scene crate opened last, as an absolute path.
    pub last_scene: Option<PathBuf>,
}

const FILE: &str = "editor.json";

/// The folder settings live in, given a way to read environment variables.
fn config_dir(var: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(dir) = var("KINETIC_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let base = if cfg!(windows) {
        var("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| Path::new(&home).join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| var("HOME").map(|home| Path::new(&home).join(".config")))
    };
    base.map(|base| base.join("kinetic"))
}

/// Where the settings file is, if there is anywhere to keep it.
pub fn path() -> Option<PathBuf> {
    config_dir(|name| std::env::var(name).ok()).map(|dir| dir.join(FILE))
}

impl Settings {
    /// The settings in `file`, or defaults if it is missing or unreadable.
    pub fn load_from(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else { return Self::default() };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            eprintln!("kinetic: ignoring {} ({error}); using defaults", file.display());
            Self::default()
        })
    }

    /// Writes the settings to `file`, replacing it in one step so a crash mid-write never
    /// leaves half a file.
    pub fn save_to(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let partial = file.with_extension("json.partial");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, file)
    }

    /// The saved settings, or defaults.
    pub fn load() -> Self {
        path().map_or_else(Self::default, |file| Self::load_from(&file))
    }

    /// Saves the settings, reporting (not failing) if that is impossible.
    pub fn save(&self) {
        if let Some(file) = path() {
            if let Err(error) = self.save_to(&file) {
                eprintln!("kinetic: could not save {}: {error}", file.display());
            }
        }
    }
}

/// The scene crate opened last, if it still exists.
pub fn last_scene() -> Option<PathBuf> {
    Settings::load().last_scene.filter(|dir| dir.join("Cargo.toml").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kinetic-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join(FILE)
    }

    #[test]
    fn settings_survive_a_save_and_load() {
        let file = temp("roundtrip");
        let settings = Settings {
            window: Some(WindowPlace {
                x: -1200,
                y: 40,
                width: 1600,
                height: 900,
                maximized: false,
            }),
            inspector_width: Some(320.0),
            timeline_height: Some(260.0),
            guides: true,
            muted: true,
            last_scene: Some(PathBuf::from("/work/scenes/hello")),
        };
        settings.save_to(&file).expect("save");
        assert_eq!(Settings::load_from(&file), settings);
        assert!(!file.with_extension("json.partial").exists());
    }

    #[test]
    fn a_missing_or_broken_file_gives_defaults() {
        let file = temp("broken");
        assert_eq!(Settings::load_from(&file), Settings::default());
        std::fs::create_dir_all(file.parent().expect("dir")).expect("dir");
        std::fs::write(&file, "{ not json").expect("write");
        assert_eq!(Settings::load_from(&file), Settings::default());
    }

    #[test]
    fn older_files_with_fewer_fields_still_load() {
        let file = temp("older");
        std::fs::create_dir_all(file.parent().expect("dir")).expect("dir");
        std::fs::write(&file, r#"{ "guides": true }"#).expect("write");
        let settings = Settings::load_from(&file);
        assert!(settings.guides);
        assert_eq!(settings.window, None);
    }

    #[test]
    fn the_config_folder_follows_the_platform_and_the_override() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
        };
        assert_eq!(
            config_dir(env(&[("KINETIC_CONFIG_DIR", "/tmp/k"), ("APPDATA", "C:/a")])),
            Some(PathBuf::from("/tmp/k"))
        );
        let platform = config_dir(env(&[
            ("APPDATA", "C:/Users/a/AppData/Roaming"),
            ("HOME", "/home/a"),
            ("XDG_CONFIG_HOME", "/home/a/.cfg"),
        ]));
        let expected = if cfg!(windows) {
            "C:/Users/a/AppData/Roaming/kinetic"
        } else if cfg!(target_os = "macos") {
            "/home/a/Library/Application Support/kinetic"
        } else {
            "/home/a/.cfg/kinetic"
        };
        assert_eq!(platform, Some(PathBuf::from(expected)));
        assert_eq!(config_dir(env(&[])), None);
    }
}
