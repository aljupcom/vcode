//! Persistent user settings for vcode.
//!
//! Settings are stored as human-readable JSON in `%APPDATA%\vcode\settings.json`
//! (or the platform equivalent reported by the `dirs` crate).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::ai::{self, AiPermissionMode, AiProfile};
use crate::vault::GuardConfig;

pub const MAX_RECENT: usize = 15;

/// Bumped when stored settings need a one-time fix-up.
pub const SETTINGS_VERSION: u32 = 1;

fn default_terminal_height() -> f32 {
    220.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default)]
    pub settings_version: u32,
    pub theme: String,
    pub font_size: f32,
    pub wrap: bool,
    pub show_explorer: bool,
    pub show_ai_panel: bool,
    #[serde(default)]
    pub show_terminal: bool,
    pub show_hidden: bool,
    pub tab_width: usize,
    pub auto_indent: bool,
    pub reopen_last_session: bool,
    pub explorer_width: f32,
    pub ai_panel_width: f32,
    pub ai_panel_locked: bool,
    #[serde(default = "default_terminal_height")]
    pub terminal_height: f32,
    pub ai_profiles: Vec<AiProfile>,
    pub active_ai_profile: usize,
    pub ai_permission: AiPermissionMode,
    pub ai_temperature: f32,
    pub ai_max_rounds: usize,
    pub ai_auto_verify_fix: bool,
    pub guard: GuardConfig,
    pub memory_enabled: bool,
    pub cache_enabled: bool,
    pub cache_max_files: usize,
    pub auto_save: bool,
    pub trim_trailing_whitespace: bool,
    pub highlight_current_line: bool,
    pub show_line_numbers: bool,
    pub rtl_auto_detect: bool,
    pub show_status_bar: bool,
    pub insert_spaces: bool,
    pub recent: Vec<String>,
    pub session_files: Vec<String>,
    pub session_active: usize,
    pub last_folder: Option<String>,
    pub window_size: Option<[f32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            settings_version: SETTINGS_VERSION,
            theme: "Quantum Obsidian".to_owned(),
            font_size: 14.0,
            wrap: false,
            show_explorer: true,
            show_ai_panel: false,
            show_terminal: false,
            show_hidden: false,
            tab_width: 4,
            auto_indent: true,
            reopen_last_session: true,
            explorer_width: 240.0,
            ai_panel_width: 360.0,
            ai_panel_locked: false,
            terminal_height: 220.0,
            ai_profiles: ai::default_profiles(),
            active_ai_profile: 0,
            ai_permission: AiPermissionMode::Ask,
            ai_temperature: 0.2,
            ai_max_rounds: 6,
            ai_auto_verify_fix: true,
            guard: GuardConfig::default(),
            memory_enabled: true,
            cache_enabled: true,
            cache_max_files: 200,
            auto_save: false,
            trim_trailing_whitespace: false,
            highlight_current_line: true,
            show_line_numbers: true,
            rtl_auto_detect: true,
            show_status_bar: true,
            insert_spaces: true,
            recent: Vec::new(),
            session_files: Vec::new(),
            session_active: 0,
            last_folder: None,
            window_size: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let Some(path) = settings_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<Self>(&raw) {
                Ok(mut settings) => {
                    settings.sanitize();
                    if settings.migrate() {
                        settings.save();
                    }
                    settings
                }
                Err(_) => Self::default(),
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(path) = settings_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn sanitize(&mut self) {
        self.font_size = self.font_size.clamp(8.0, 48.0);
        self.tab_width = self.tab_width.clamp(1, 16);
        self.explorer_width = self.explorer_width.clamp(160.0, 420.0);
        self.ai_panel_width = self.ai_panel_width.clamp(280.0, 560.0);
        self.terminal_height = self.terminal_height.clamp(130.0, 480.0);
        self.ai_temperature = self.ai_temperature.clamp(0.0, 1.5);
        self.ai_max_rounds = self.ai_max_rounds.clamp(2, 12);
        self.cache_max_files = self.cache_max_files.clamp(20, 1000);
        self.guard.sanitize();
        if self.ai_profiles.is_empty() {
            self.ai_profiles = ai::default_profiles();
        }
        if self.active_ai_profile >= self.ai_profiles.len() {
            self.active_ai_profile = 0;
        }
        if self.theme.is_empty() {
            self.theme = "Dark Modern".to_owned();
        }
        self.recent.truncate(MAX_RECENT);
    }

    /// Apply one-time fixes to settings written by older versions.
    /// Returns `true` when something changed and should be saved.
    pub fn migrate(&mut self) -> bool {
        if self.settings_version >= SETTINGS_VERSION {
            return false;
        }
        // Older builds defaulted to a 1120x680 window, which felt too large.
        // Drop the stored size so the new, smaller default applies once.
        self.window_size = None;
        self.settings_version = SETTINGS_VERSION;
        true
    }

    /// Add a path to the top of the recent-files list.
    pub fn push_recent(&mut self, path: &Path) {
        let text = path.to_string_lossy().to_string();
        self.recent.retain(|p| p != &text);
        self.recent.insert(0, text);
        self.recent.truncate(MAX_RECENT);
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
    }
}

pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("vcode"))
}

pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_files_are_deduplicated() {
        let mut settings = Settings::default();
        settings.push_recent(Path::new("C:\\a.txt"));
        settings.push_recent(Path::new("C:\\b.txt"));
        settings.push_recent(Path::new("C:\\a.txt"));
        assert_eq!(settings.recent.len(), 2);
        assert_eq!(settings.recent[0], "C:\\a.txt");
    }

    #[test]
    fn values_are_clamped() {
        let mut settings = Settings {
            font_size: 1000.0,
            tab_width: 0,
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.font_size, 48.0);
        assert_eq!(settings.tab_width, 1);
    }

    #[test]
    fn old_settings_reset_the_large_window_once() {
        let raw = r#"{
            "theme": "vcode Dark",
            "window_size": [1120.0, 680.0]
        }"#;
        let mut settings: Settings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.settings_version, 0);
        assert!(settings.migrate());
        assert_eq!(settings.window_size, None);
        assert_eq!(settings.settings_version, SETTINGS_VERSION);
        assert!(!settings.migrate());
    }
}
