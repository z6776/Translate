use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_excluded_apps")]
    pub excluded_apps: Vec<String>,
    #[serde(default = "default_auto_close_ms")]
    pub auto_close_ms: u64,
    #[serde(default = "default_drag_threshold_px")]
    pub drag_threshold_px: f64,
}

fn default_excluded_apps() -> Vec<String> {
    vec![
        "windowsterminal.exe".into(),
        "cmd.exe".into(),
        "powershell.exe".into(),
        "pwsh.exe".into(),
        "conhost.exe".into(),
        "applicationframehost.exe".into(),
    ]
}

fn default_auto_close_ms() -> u64 {
    8000
}

fn default_drag_threshold_px() -> f64 {
    8.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            excluded_apps: default_excluded_apps(),
            auto_close_ms: default_auto_close_ms(),
            drag_threshold_px: default_drag_threshold_px(),
        }
    }
}

impl AppConfig {
    pub fn max_text_chars() -> usize {
        5000
    }

    fn config_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        let base = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        #[cfg(not(target_os = "windows"))]
        let base = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|_| PathBuf::from("."));
        base.join("quick-translate").join("config.json")
    }

    /// Load config, creating a default file when missing; fall back to
    /// defaults when the file is unreadable or malformed.
    pub fn load_or_create() -> Self {
        let path = Self::config_path();
        if let Ok(body) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&body) {
                return cfg;
            }
        }
        let cfg = AppConfig::default();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(&path, json);
        }
        cfg
    }

    /// Reload only when the file changed on disk, so edits apply on the
    /// next drag-select without a restart.
    pub fn reload_if_changed(&mut self, last_mtime: &mut Option<SystemTime>) -> bool {
        let path = Self::config_path();
        let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
        if mtime.is_some() && mtime != *last_mtime {
            *last_mtime = mtime;
            if let Ok(body) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&body) {
                    *self = cfg;
                    return true;
                }
            }
        }
        false
    }
}

/// Truncate to `max` chars on char boundaries.
pub fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn truncate_short_text_unchanged() {
        assert_eq!(truncate_chars("hello", 5000), "hello");
    }

    #[test]
    fn truncate_long_text_at_char_boundary() {
        let text = "a".repeat(5001);
        assert_eq!(truncate_chars(&text, 5000).chars().count(), 5000);
    }

    #[test]
    fn truncate_multibyte_text_is_safe() {
        let text = "译".repeat(5001);
        let out = truncate_chars(&text, 5000);
        assert_eq!(out.chars().count(), 5000);
        assert!(out.is_char_boundary(out.len()));
    }

    #[test]
    fn defaults_are_sane() {
        let cfg = AppConfig::default();
        assert!(cfg.excluded_apps.contains(&"cmd.exe".to_string()));
        assert_eq!(cfg.auto_close_ms, 8000);
        assert_eq!(cfg.drag_threshold_px, 8.0);
    }

    #[test]
    fn parse_malformed_config_falls_back() {
        let cfg: Result<AppConfig, _> = serde_json::from_str("{ not json");
        assert!(cfg.is_err());
    }

    #[test]
    fn parse_partial_config_uses_defaults() {
        let cfg: AppConfig = serde_json::from_str(r#"{"excluded_apps":["foo.exe"]}"#).unwrap();
        assert_eq!(cfg.excluded_apps, vec!["foo.exe".to_string()]);
        assert_eq!(cfg.auto_close_ms, 8000);
    }

    #[test]
    fn duration_conversion() {
        let ms: Duration = Duration::from_millis(default_auto_close_ms());
        assert_eq!(ms.as_secs(), 8);
    }
}
