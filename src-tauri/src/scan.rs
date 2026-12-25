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
fn parse_episode(s: &str) -> Option<(u32, u32)> {
    let b = s.as_bytes();
    for i in 0..b.len() {
        if !(b[i] == b'S' || b[i] == b's') {
            continue;
        }
        let mut j = i + 1;
        let mut season = 0u32;
        let mut digits = 0;
        while j < b.len() && b[j].is_ascii_digit() && digits < 2 {
            season = season * 10 + (b[j] - b'0') as u32;
            j += 1;
            digits += 1;
        }
        if digits == 0 || j >= b.len() || !(b[j] == b'E' || b[j] == b'e') {
            continue;
        }
        let mut k = j + 1;
        let mut ep = 0u32;
        let mut ep_digits = 0;
        while k < b.len() && b[k].is_ascii_digit() && ep_digits < 3 {
            ep = ep * 10 + (b[k] - b'0') as u32;
            k += 1;
            ep_digits += 1;
        }
        if ep_digits > 0 {
            return Some((season, ep));
        }
    }
    None
}

/// "Season 2", "Season.02", "S02", "Show S2 1080p" -> Some(2). None when the folder
/// doesn't name a season.
fn season_from_folder(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    if let Some(i) = lower.find("season") {
        let digits: String = lower[i + 6..]
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = digits.parse() {
            return Some(n);
        }
    }
    let b = lower.as_bytes();
    for i in 0..b.len() {
        if b[i] != b's' {
            continue;
        }
        let mut j = i + 1;
        let mut n = 0u32;
        let mut digits = 0;
        while j < b.len() && b[j].is_ascii_digit() && digits < 2 {
            n = n * 10 + (b[j] - b'0') as u32;
            j += 1;
            digits += 1;
        }
        if digits == 0 {
            continue;
        }
        let before_ok = i == 0 || !b[i - 1].is_ascii_alphabetic();
        let after_ok = j >= b.len() || !b[j].is_ascii_alphabetic();
        if before_ok && after_ok {
            return Some(n);
        }
    }
    None
}

fn parse_name(raw: &str) -> Option<(String, Option<u16>)> {
    let mut s = String::new();
    let mut depth = 0u32;
    for c in raw.chars() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => s.push(c),
            _ => {}
        }
    }
    let year = find_year(&s);
    let title_part = match year {
        Some((start, _)) => &s[..start],
        None => s.as_str(),
    };
    let title = clean(title_part);
    if title.is_empty() {
        return None;
    }
    Some((title, year.map(|(_, y)| y)))
}

fn find_year(s: &str) -> Option<(usize, u16)> {
    let b = s.as_bytes();
    for i in 0..b.len().saturating_sub(3) {
        if b[i..i + 4].iter().all(|c| c.is_ascii_digit()) {
            if let Ok(y) = s[i..i + 4].parse::<u16>() {
                if (1900..=2099).contains(&y) {
                    return Some((i, y));
                }
            }
        }
    }
    None
}

fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(if matches!(c, '.' | '_') { ' ' } else { c });
    }
    out.trim()
        .trim_matches(|c: char| matches!(c, '-' | '(' | ')'))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_names() {
        assert_eq!(
            parse_name("Abominable (2019) [WEBRip] [1080p] [YTS.LT]"),
            Some(("Abominable".into(), Some(2019)))
        );
        assert_eq!(
            parse_name("Uncharted.2022.1080p.WEBRip.1400MB.DD5.1.x264-GalaxyRG[TGx]"),
            Some(("Uncharted".into(), Some(2022)))
        );
        assert_eq!(
            parse_name("Your Name. (2016)"),
            Some(("Your Name".into(), Some(2016)))
        );
    }

    #[test]
    fn parses_episodes() {
        assert_eq!(parse_episode("Breaking.Bad.S01E05.1080p"), Some((1, 5)));
        assert_eq!(parse_episode("show.s2e10"), Some((2, 10)));
        assert_eq!(parse_episode("The.Matrix.1999"), None);
        assert_eq!(parse_episode("Se7en"), None);
    }

    #[test]
    fn groups_two_season_folders_into_one_show() {
        let dir = std::env::temp_dir().join("moviegrid_test_two_folders");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Solo Leveling").join("Solo Leveling S01")).unwrap();
        std::fs::create_dir_all(dir.join("Solo Leveling").join("Solo Leveling S02")).unwrap();
        std::fs::write(
            dir.join("Solo Leveling/Solo Leveling S01/Solo Leveling S1E1.mkv"),
            b"",
        )
        .unwrap();
        std::fs::write(
            dir.join("Solo Leveling/Solo Leveling S02/Solo Leveling S1E13.mkv"),
            b"",
        )
        .unwrap();

        let lib = scan(dir.to_str().unwrap());
        assert!(lib.movies.is_empty());
        assert_eq!(lib.series.len(), 1);
        assert_eq!(lib.series[0].title, "Solo Leveling");
        assert_eq!(lib.series[0].episodes.len(), 2);
        // the subfolder names the season, the filename supplies the episode number
        assert_eq!((lib.series[0].episodes[0].season, lib.series[0].episodes[0].episode), (1, 1));
        assert_eq!((lib.series[0].episodes[1].season, lib.series[0].episodes[1].episode), (2, 13));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_season_from_folder_name() {
        assert_eq!(season_from_folder("Season 2"), Some(2));
        assert_eq!(season_from_folder("Season.02"), Some(2));
        assert_eq!(season_from_folder("Solo Leveling S02"), Some(2));
        assert_eq!(season_from_folder("Show S2 1080p"), Some(2));
        assert_eq!(season_from_folder("Solo Leveling"), None);
        assert_eq!(season_from_folder("Specials"), None);
        assert_eq!(season_from_folder("Season 1"), Some(1));
    }

    #[test]
    fn skips_mkv_when_mp4_exists() {
        let dir = std::env::temp_dir().join("moviegrid_test_dedupe");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Show")).unwrap();
        std::fs::write(dir.join("Show/Show S01E01.mkv"), b"").unwrap();
        std::fs::write(dir.join("Show/Show S01E01.mp4"), b"").unwrap();
        std::fs::write(dir.join("Show/Show S01E02.mkv"), b"").unwrap();

        let lib = scan(dir.to_str().unwrap());
        assert_eq!(lib.series.len(), 1);
        let paths: Vec<&str> = lib.series[0].episodes.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().any(|p| p.ends_with("S01E01.mp4")));
        assert!(paths.iter().any(|p| p.ends_with("S01E02.mkv")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn groups_series_and_keeps_movies_apart() {
        let dir = std::env::temp_dir().join("moviegrid_test_series");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Breaking Bad").join("Season 1")).unwrap();
        std::fs::create_dir_all(dir.join("Cars (2006)")).unwrap();
        std::fs::write(dir.join("Breaking Bad/Season 1/Breaking.Bad.S01E01.mkv"), b"").unwrap();
        std::fs::write(dir.join("Breaking Bad/Season 1/Breaking.Bad.S01E02.mkv"), b"").unwrap();
        std::fs::write(dir.join("Cars (2006)/Cars (2006).mp4"), b"").unwrap();

        let lib = scan(dir.to_str().unwrap());
        assert_eq!(lib.movies.len(), 1);
        assert_eq!(lib.movies[0].title, "Cars");
        assert_eq!(lib.series.len(), 1);
        assert_eq!(lib.series[0].title, "Breaking Bad");
        assert_eq!(lib.series[0].episodes.len(), 2);
        assert_eq!((lib.series[0].episodes[0].season, lib.series[0].episodes[0].episode), (1, 1));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
