//! Application settings, stored as JSON in
//! ~/Library/Application Support/TerrapinGit/settings.json on macOS.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub git_path: String,
    pub external_diff: String,
    pub log_limit: usize,
    pub font_size: f32,
    pub show_unversioned: bool,
    pub auto_close_progress: bool,
    pub commit_message_width: usize,
    pub recent_urls: Vec<String>,
    pub recent_messages: Vec<String>,
    pub check_newer: bool,
    pub ui_font: String,
    pub recent_repos: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            git_path: String::new(),
            external_diff: String::new(),
            log_limit: 100,
            font_size: 13.0,
            show_unversioned: true,
            auto_close_progress: false,
            commit_message_width: 72,
            recent_urls: vec![],
            recent_messages: vec![],
            check_newer: false,
            ui_font: String::new(),
            recent_repos: vec![],
        }
    }
}

impl Settings {
    pub fn file() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("TerrapinGit")
            .join("settings.json")
    }

    pub fn load() -> Settings {
        std::fs::read_to_string(Self::file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let f = Self::file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(f, s);
        }
    }

    pub fn push_recent_url(&mut self, url: &str) {
        if url.trim().is_empty() {
            return;
        }
        self.recent_urls.retain(|u| u != url);
        self.recent_urls.insert(0, url.to_string());
        self.recent_urls.truncate(25);
    }

    pub fn push_recent_repo(&mut self, p: &str) {
        self.recent_repos.retain(|u| u != p);
        self.recent_repos.insert(0, p.to_string());
        self.recent_repos.truncate(15);
    }

    pub fn push_recent_message(&mut self, msg: &str) {
        if msg.trim().is_empty() {
            return;
        }
        self.recent_messages.retain(|u| u != msg);
        self.recent_messages.insert(0, msg.to_string());
        self.recent_messages.truncate(25);
    }
}
