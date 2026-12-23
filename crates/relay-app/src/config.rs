use std::fs;
use std::path::PathBuf;

use directories::{BaseDirs, UserDirs};
use rqs_lib::Visibility;
use serde::{Deserialize, Serialize};

fn default_language() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelayConfig {
    pub device_name: String,
    pub download_dir: PathBuf,
    pub visibility: u8,
    pub use_static_port: bool,
    pub static_port: u32,
    pub prefer_direct_wifi: bool,
    pub keep_running_in_background: bool,
    #[serde(default = "default_language")]
    pub language: String,
}

impl Default for RelayConfig {
    fn default() -> Self {
        let host = fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Relay Linux".to_string());

        let download_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(PathBuf::from))
            .unwrap_or_else(|| {
                BaseDirs::new()
                    .map(|b| b.home_dir().join("Downloads"))
                    .unwrap_or_else(|| PathBuf::from("/tmp"))
            });

        Self {
            device_name: host,
            download_dir,
            visibility: 0, // Visible
            use_static_port: true,
            static_port: 9301,
            prefer_direct_wifi: true,
            keep_running_in_background: false,
            language: default_language(),
        }
    }
}

impl RelayConfig {
    pub fn config_path() -> PathBuf {
        BaseDirs::new()
            .map(|b| b.config_dir().join("relay").join("config.json"))
            .unwrap_or_else(|| PathBuf::from("/tmp/relay-config.json"))
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<RelayConfig>(&raw) {
                return cfg;
            }
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        fs::write(path, json)
    }

    pub fn visibility_enum(&self) -> Visibility {
        match self.visibility {
            1 => Visibility::Invisible,
            2 => Visibility::Temporarily,
            _ => Visibility::Visible,
        }
    }

    pub fn visibility_to_u8(v: &Visibility) -> u8 {
        match v {
            Visibility::Visible => 0,
            Visibility::Invisible => 1,
            Visibility::Temporarily => 2,
        }
    }
}
