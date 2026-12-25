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

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn user_path() -> PathBuf {
    crate::config::dir().join("user.json")
}

fn meta_path() -> PathBuf {
    crate::config::dir().join("library.json")
}

fn backup_dir() -> PathBuf {
    crate::config::dir().join("backups")
}

/// Write through a temp file and rename over the target, so a crash mid-write
/// leaves the previous file intact instead of a truncated one.
pub fn write_atomic(path: &Path, data: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

fn backup(path: &Path, tag: &str) {
    let dir = backup_dir();
    let _ = std::fs::create_dir_all(&dir);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("data");
    let _ = std::fs::copy(path, dir.join(format!("{stem}-{tag}-{}.json", now())));
}

/// Copy the current user file aside before an import or migration touches it.
pub fn backup_user(tag: &str) {
    let path = user_path();
    if path.exists() {
        backup(&path, tag);
    }
}

impl User {
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = write_atomic(&user_path(), &s);
        }
    }
}

impl LibraryMeta {
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = write_atomic(&meta_path(), &s);
        }
    }
}

pub fn load_user() -> User {
    let path = user_path();
    let Ok(s) = std::fs::read_to_string(&path) else {
        let mut fresh = User::default();
        fresh.version = USER_VERSION;
        return fresh;
    };
    let mut user = match serde_json::from_str::<User>(&s) {
        Ok(u) => u,
        Err(_) => {
            // keep the unreadable file instead of silently discarding it
            backup(&path, "corrupt");
            let mut fresh = User::default();
            fresh.version = USER_VERSION;
            return fresh;
        }
    };
    if user.version < USER_VERSION {
        backup(&path, &format!("v{}", user.version));
        user.version = USER_VERSION;
        user.save();
    }
    user
}

/// Keep the first-seen time already on record, seed new files from their
/// modified time, and drop paths that are gone from the library.
fn merge_first_seen(
    prev: &BTreeMap<String, i64>,
    paths: &[String],
    fallback: impl Fn(&str) -> i64,
) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    for p in paths {
        let ts = prev
            .get(p)
            .copied()
            .filter(|t| *t > 0)
            .unwrap_or_else(|| fallback(p));
        out.insert(p.clone(), ts);
    }
    out
}

fn file_time(path: &str) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Record when each local file first appeared, so "Recently Added" survives
/// restarts and rescans.
pub fn stamp_first_seen(library: &crate::scan::Library) {
    let mut meta = load_meta();
    let mut paths: Vec<String> = library.movies.iter().map(|m| m.path.clone()).collect();
    for s in &library.series {
        paths.extend(s.episodes.iter().map(|e| e.path.clone()));
    }
    meta.first_seen = merge_first_seen(&meta.first_seen, &paths, file_time);
    meta.last_scan = now();
    meta.save();
}

pub fn load_meta() -> LibraryMeta {
    let path = meta_path();
    let Ok(s) = std::fs::read_to_string(&path) else {
        let mut fresh = LibraryMeta::default();
        fresh.version = META_VERSION;
        return fresh;
    };
    let mut meta = match serde_json::from_str::<LibraryMeta>(&s) {
        Ok(m) => m,
        Err(_) => {
            backup(&path, "corrupt");
            let mut fresh = LibraryMeta::default();
            fresh.version = META_VERSION;
            return fresh;
        }
    };
    if meta.version < META_VERSION {
        backup(&path, &format!("v{}", meta.version));
        meta.version = META_VERSION;
        meta.save();
    }
    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("mg-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("user.json");

        write_atomic(&path, "one").unwrap();
        write_atomic(&path, "two").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert!(!dir.join("user.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_seen_keeps_known_paths_and_prunes_missing() {
        let mut prev = BTreeMap::new();
        prev.insert("a.mp4".to_string(), 111);
        prev.insert("gone.mp4".to_string(), 5);

        let paths = vec!["a.mp4".to_string(), "b.mp4".to_string()];
        let out = merge_first_seen(&prev, &paths, |_| 999);

        assert_eq!(out.len(), 2);
        assert_eq!(out["a.mp4"], 111);
        assert_eq!(out["b.mp4"], 999);
        assert!(!out.contains_key("gone.mp4"));
    }

    #[test]
    fn reads_a_partial_user_file_with_defaults() {
        let json = r#"{"version":1,"watchlist":["a"],"progress":{"p":{"pos":12.5,"dur":100,"updated":1}}}"#;
        let user: User = serde_json::from_str(json).unwrap();
        assert_eq!(user.watchlist, vec!["a"]);
        assert_eq!(user.progress["p"].pos, 12.5);
        assert!(user.collections.is_empty());
        assert!(user.prefs.sort.is_empty());
    }
}
