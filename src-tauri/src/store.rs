use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const USER_VERSION: u32 = 1;
pub const META_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Progress {
    #[serde(default)]
    pub pos: f64,
    #[serde(default)]
    pub dur: f64,
    #[serde(default)]
    pub updated: i64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Collection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub items: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Override {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub backdrop: Option<String>,
    #[serde(default)]
    pub hidden: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Prefs {
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub watched: String,
}

/// Everything the user creates. Lives next to config.json so it survives
/// WebView data clearing and travels with an export.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct User {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub watchlist: Vec<String>,
    #[serde(default)]
    pub watched: Vec<String>,
    #[serde(default)]
    pub progress: BTreeMap<String, Progress>,
    #[serde(default)]
    pub collections: Vec<Collection>,
    #[serde(default)]
    pub overrides: BTreeMap<String, Override>,
    #[serde(default)]
    pub prefs: Prefs,
}

/// Facts about the local files that must outlive a scan: when each one first
/// appeared, so "Recently Added" isn't reset by every restart.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct LibraryMeta {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub first_seen: BTreeMap<String, i64>,
    #[serde(default)]
    pub last_scan: i64,
}
