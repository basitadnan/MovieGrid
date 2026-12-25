use crate::scan::{Library, Movie, Series};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Person {
    pub name: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub photo: Option<String>,
}

#[derive(Deserialize)]
struct MovieDetails {
    runtime: Option<u32>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    belongs_to_collection: Option<CollectionRef>,
    production_companies: Option<Vec<Company>>,
    credits: Option<Credits>,
}

#[derive(Deserialize)]
struct CollectionRef {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
struct Company {
    name: String,
}

#[derive(Deserialize)]
struct Credits {
    cast: Option<Vec<CastMember>>,
    crew: Option<Vec<CrewMember>>,
}

#[derive(Deserialize)]
struct CastMember {
    name: String,
    character: Option<String>,
    profile_path: Option<String>,
}

#[derive(Deserialize)]
struct CrewMember {
    name: String,
    job: Option<String>,
}

/// Bumped when Movie gains fields that old cache entries can't supply.
const SCHEMA: u32 = 2;

#[derive(Deserialize)]
struct SearchResponse {
    results: Vec<Hit>,
}

#[derive(Deserialize, Clone)]
struct Hit {
    id: u32,
    overview: Option<String>,
    vote_average: Option<f64>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    genre_ids: Option<Vec<u32>>,
    release_date: Option<String>,
    first_air_date: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct EpisodeInfo {
    pub episode: u32,
    pub name: String,
    pub overview: Option<String>,
    pub still: Option<String>,
    pub air_date: Option<String>,
}

#[derive(Deserialize)]
struct SeasonResponse {
    episodes: Option<Vec<SeasonEpisode>>,
}

#[derive(Deserialize)]
struct SeasonEpisode {
    episode_number: u32,
    name: Option<String>,
    overview: Option<String>,
    still_path: Option<String>,
    air_date: Option<String>,
}

#[derive(Deserialize)]
struct ShowResponse {
    seasons: Option<Vec<ShowSeason>>,
}

#[derive(Deserialize)]
struct ShowSeason {
    season_number: u32,
}

async fn fetch_season(
    client: &reqwest::Client,
    tmdb_id: u32,
    season: u32,
    key: &str,
) -> Option<SeasonResponse> {
    let url = format!("https://api.themoviedb.org/3/tv/{tmdb_id}/season/{season}");
    let resp = client
        .get(url)
        .query(&[("api_key", key)])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    resp.json::<SeasonResponse>().await.ok()
}

/// TMDb merges some shows' cours into a single season. When the requested season
/// doesn't exist, return the show's only real season (if it has exactly one).
async fn only_season(client: &reqwest::Client, tmdb_id: u32, key: &str) -> Option<u32> {
    let url = format!("https://api.themoviedb.org/3/tv/{tmdb_id}");
    let resp = client
        .get(url)
        .query(&[("api_key", key)])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let show: ShowResponse = resp.json().await.ok()?;
    let mut nums: Vec<u32> = show
        .seasons
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.season_number)
        .filter(|n| *n > 0)
        .collect();
    nums.sort();
    nums.dedup();
    if nums.len() == 1 {
        Some(nums[0])
    } else {
        None
    }
}

pub async fn season(tmdb_id: u32, season: u32, api_key: &str) -> Vec<EpisodeInfo> {
    if api_key.trim().is_empty() {
        return Vec::new();
    }
    let cache_key = format!("season:{tmdb_id}:{season}");
    if let Some(cached) = load_cache::<Vec<EpisodeInfo>>(&cache_key) {
        return cached;
    }
    let Ok(client) = reqwest::Client::builder()
        .user_agent("MovieGrid/0.1")
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(15))
        .build()
    else {
        return Vec::new();
    };

    let data = match fetch_season(&client, tmdb_id, season, api_key).await {
        Some(data) => data,
        None => {
            let Some(alt) = only_season(&client, tmdb_id, api_key).await else {
                return Vec::new();
            };
            match fetch_season(&client, tmdb_id, alt, api_key).await {
                Some(data) => data,
                None => return Vec::new(),
            }
        }
    };

    let mut out = Vec::new();
    for e in data.episodes.unwrap_or_default() {
        let still = match e.still_path.as_deref() {
            Some(p) => download(&client, &format!("https://image.tmdb.org/t/p/w300{p}")).await,
            None => None,
        };
        out.push(EpisodeInfo {
            episode: e.episode_number,
            name: e.name.unwrap_or_else(|| format!("Episode {}", e.episode_number)),
            overview: e.overview.filter(|s| !s.is_empty()),
            still,
            air_date: e.air_date,
        });
    }
    save_cache(&cache_key, &out);
    out
}

pub async fn enrich(mut lib: Library, api_key: &str) -> Library {
    if api_key.trim().is_empty() {
        return lib;
    }
    let Ok(client) = reqwest::Client::builder()
        .user_agent("MovieGrid/0.1")
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(15))
        .build()
    else {
        return lib;
    };

    for m in lib.movies.iter_mut() {
        enrich_movie(&client, api_key, m).await;
    }
    for s in lib.series.iter_mut() {
        enrich_series(&client, api_key, s).await;
    }
    lib
}
