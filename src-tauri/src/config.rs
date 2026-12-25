use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub folder: String,
    pub tmdb_key: String,
    pub mpv_path: Option<String>,
}

pub fn dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("MovieGrid")
}

pub fn cache_dir() -> PathBuf {
    let d = dir().join("cache");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Config {
    pub fn load() -> Self {
        let p = dir().join("config.json");
        if let Ok(s) = std::fs::read_to_string(&p) {
            if let Ok(c) = serde_json::from_str::<Config>(&s) {
                return c;
            }
        }
        let c = Config::default();
        c.save();
        c
    }

    pub fn save(&self) {
        let d = dir();
        let _ = std::fs::create_dir_all(&d);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(d.join("config.json"), s);
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            folder: "Y:\\Movies".into(),
            tmdb_key: "820fd7f168249a6f45b5da06be692314".into(),
            mpv_path: None,
        }
    }
}
