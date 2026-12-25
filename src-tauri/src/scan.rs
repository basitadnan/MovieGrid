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

pub fn scan(folder: &str) -> Library {
    let mut movies: Vec<Movie> = Vec::new();
    let mut shows: BTreeMap<String, Series> = BTreeMap::new();

    for entry in WalkDir::new(folder).into_iter().filter_map(|e| e.ok()) {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !VIDEO_EXTS.contains(&ext.as_str()) {
            continue;
        }
        // a converted MP4 next to the source MKV is the same episode
        if ext != "mp4" && p.with_extension("mp4").exists() {
            continue;
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let parent = p
            .parent()
            .and_then(|d| d.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("");

        if let Some((season, episode)) = parse_episode(stem) {
            if let Ok(rel) = p.strip_prefix(folder) {
                let mut comps = rel.components();
                if let Some(first) = comps.next() {
                    if comps.next().is_some() {
                        let raw = first.as_os_str().to_string_lossy().to_string();
                        // a "Season 2" / "S02" subfolder overrides the filename's season
                        let season = if parent != raw {
                            season_from_folder(parent).unwrap_or(season)
                        } else {
                            season
                        };
                        let (title, year) =
                            parse_name(&raw).unwrap_or_else(|| (clean(&raw), None));
                        let show = shows.entry(title.to_lowercase()).or_insert_with(|| Series {
                            title,
                            year,
                            path: Path::new(folder).join(&raw).to_string_lossy().to_string(),
                            tmdb_id: None,
                            poster: None,
                            backdrop: None,
                            plot: None,
                            rating: None,
                            genres: Vec::new(),
                            episodes: Vec::new(),
                        });
                        show.episodes.push(Episode {
                            path: p.to_string_lossy().to_string(),
                            season,
                            episode,
                        });
                        continue;
                    }
                }
            }
        }

        let (title, year) = parse_name(parent)
            .or_else(|| parse_name(stem))
            .unwrap_or_else(|| (clean(stem), None));
        movies.push(Movie {
            path: p.to_string_lossy().to_string(),
            title,
            year,
            tmdb_id: None,
            poster: None,
            backdrop: None,
            plot: None,
            rating: None,
            genres: Vec::new(),
            runtime: None,
            cast: Vec::new(),
            director: None,
            collection_id: None,
            collection_name: None,
            studios: Vec::new(),
            v: 0,
        });
    }

    let mut series: Vec<Series> = shows.into_values().collect();
    for s in series.iter_mut() {
        s.episodes.sort_by_key(|e| (e.season, e.episode));
    }
    series.sort_by_key(|s| s.title.to_lowercase());
    movies.sort_by_key(|m| m.title.to_lowercase());

    Library { movies, series }
}

/// "Show.Name.S02E05.1080p.mkv" -> (2, 5). Ignores 1x05 style names.