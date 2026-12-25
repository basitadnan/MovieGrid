use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Movie {
    pub path: String,
    pub title: String,
    pub year: Option<u16>,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub backdrop: Option<String>,
    #[serde(default)]
    pub plot: Option<String>,
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default)]
    pub cast: Vec<crate::tmdb::Person>,
    #[serde(default)]
    pub director: Option<String>,
    #[serde(default)]
    pub collection_id: Option<u32>,
    #[serde(default)]
    pub collection_name: Option<String>,
    #[serde(default)]
    pub studios: Vec<String>,
    /// metadata schema version; 0 means the cache predates cast/runtime
    #[serde(default)]
    pub v: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Episode {
    pub path: String,
    pub season: u32,
    pub episode: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Series {
    pub title: String,
    pub year: Option<u16>,
    pub path: String,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub backdrop: Option<String>,
    #[serde(default)]
    pub plot: Option<String>,
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub episodes: Vec<Episode>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Library {
    #[serde(default)]
    pub movies: Vec<Movie>,
    #[serde(default)]
    pub series: Vec<Series>,
}

const VIDEO_EXTS: [&str; 6] = ["mp4", "mkv", "avi", "mov", "m4v", "webm"];
