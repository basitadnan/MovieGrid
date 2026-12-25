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

async fn enrich_movie(client: &reqwest::Client, key: &str, m: &mut Movie) {
    let cache_key = format!("movie:{}|{:?}", m.title.to_lowercase(), m.year);
    let cached = load_cache::<Movie>(&cache_key);

    if let Some(c) = &cached {
        if c.v >= SCHEMA {
            let path = m.path.clone();
            *m = c.clone();
            m.path = path;
            return;
        }
    }

    // Upgrade from an older cache: keep its artwork and TMDb id, fetch only the
    // fields that schema didn't have.
    let mut base = cached.unwrap_or_else(|| m.clone());
    let mut hit_poster = None;
    let mut hit_backdrop = None;

    if base.tmdb_id.is_none() {
        if let Some(hit) = search(client, key, "movie", &m.title, m.year).await {
            base.tmdb_id = Some(hit.id);
            base.plot = hit.overview.clone().filter(|s| !s.is_empty());
            base.rating = hit.vote_average;
            if base.year.is_none() {
                base.year = hit_year(&hit);
            }
            base.genres = genres(&hit);
            hit_poster = hit.poster_path.clone();
            hit_backdrop = hit.backdrop_path.clone();
        }
    }

    let mut detail_poster = None;
    let mut detail_backdrop = None;
    if let Some(id) = base.tmdb_id {
        if let Some(d) = fetch_details(client, id, key).await {
            detail_poster = d.poster_path.clone();
            detail_backdrop = d.backdrop_path.clone();
            base.runtime = d.runtime;
            base.studios = d
                .production_companies
                .unwrap_or_default()
                .into_iter()
                .map(|c| c.name)
                .collect();
            if let Some(c) = d.belongs_to_collection {
                base.collection_id = Some(c.id);
                base.collection_name = Some(c.name);
            }
            if let Some(credits) = d.credits {
                base.director = credits
                    .crew
                    .unwrap_or_default()
                    .into_iter()
                    .find(|c| c.job.as_deref() == Some("Director"))
                    .map(|c| c.name);
                let mut people = Vec::new();
                for c in credits.cast.unwrap_or_default().into_iter().take(8) {
                    let photo = match c.profile_path.as_deref() {
                        Some(p) => {
                            download(client, &format!("https://image.tmdb.org/t/p/w185{p}")).await
                        }
                        None => None,
                    };
                    people.push(Person {
                        name: c.name,
                        role: c.character.filter(|s| !s.is_empty()),
                        photo,
                    });
                }
                base.cast = people;
            }
        }
    }

    let (poster, poster_ok) = keep_or_download(
        client,
        base.poster.take(),
        detail_poster.or(hit_poster).as_deref(),
        "w500",
    )
    .await;
    let (backdrop, backdrop_ok) = keep_or_download(
        client,
        base.backdrop.take(),
        detail_backdrop.or(hit_backdrop).as_deref(),
        "w1280",
    )
    .await;
    base.poster = poster;
    base.backdrop = backdrop;

    base.v = SCHEMA;
    base.path = m.path.clone();
    // a failed artwork download is not cached, so it retries next launch
    if base.tmdb_id.is_some() && poster_ok && backdrop_ok {
        save_cache(&cache_key, &base);
    }
    *m = base;
}

async fn enrich_series(client: &reqwest::Client, key: &str, s: &mut Series) {
    let cache_key = format!("tv:{}|{:?}", s.title.to_lowercase(), s.year);
    if let Some(cached) = load_cache::<Series>(&cache_key) {
        let path = s.path.clone();
        let episodes = s.episodes.clone();
        *s = cached;
        s.path = path;
        s.episodes = episodes;
        return;
    }
    if let Some(hit) = search(client, key, "tv", &s.title, s.year).await {
        s.tmdb_id = Some(hit.id);
        s.plot = hit.overview.clone().filter(|x| !x.is_empty());
        s.rating = hit.vote_average;
        if s.year.is_none() {
            s.year = hit_year(&hit);
        }
        s.genres = genres(&hit);
        let wants_poster = hit.poster_path.is_some();
        if let Some(p) = hit.poster_path.as_deref() {
            s.poster = download(client, &format!("https://image.tmdb.org/t/p/w500{p}")).await;
        }
        if let Some(p) = hit.backdrop_path.as_deref() {
            s.backdrop = download(client, &format!("https://image.tmdb.org/t/p/w1280{p}")).await;
        }
        // a failed poster download is not cached, so it retries next launch
        if !wants_poster || s.poster.is_some() {
            save_cache(&cache_key, s);
        }
    }
}

async fn search(
    client: &reqwest::Client,
    key: &str,
    kind: &str,
    title: &str,
    year: Option<u16>,
) -> Option<Hit> {
    let url = format!("https://api.themoviedb.org/3/search/{kind}");
    let mut req = client.get(url).query(&[
        ("api_key", key),
        ("query", title),
        ("include_adult", "false"),
    ]);
    if let Some(y) = year {
        req = req.query(&[("year", y.to_string())]);
    }
    let resp = req.send().await.ok()?.error_for_status().ok()?;
    let data: SearchResponse = resp.json().await.ok()?;
    data.results.into_iter().next()
}

async fn fetch_details(client: &reqwest::Client, id: u32, key: &str) -> Option<MovieDetails> {
    let url = format!("https://api.themoviedb.org/3/movie/{id}");
    let resp = client
        .get(url)
        .query(&[("api_key", key), ("append_to_response", "credits")])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    resp.json::<MovieDetails>().await.ok()
}

/// Reuse an image already cached as a data URL; only download when it's absent
/// or invalid. Returns (image, downloaded_or_nothing_expected).
async fn keep_or_download(
    client: &reqwest::Client,
    existing: Option<String>,
    path: Option<&str>,
    size: &str,
) -> (Option<String>, bool) {
    if let Some(e) = existing {
        if e.starts_with("data:image/") && e.len() > 1024 {
            return (Some(e), true);
        }
    }
    match path {
        Some(p) => match download(client, &format!("https://image.tmdb.org/t/p/{size}{p}")).await {
            Some(img) => (Some(img), true),
            None => (None, false),
        },
        None => (None, true),
    }
}

fn hit_year(h: &Hit) -> Option<u16> {
    h.release_date
        .as_deref()
        .or(h.first_air_date.as_deref())
        .filter(|d| d.len() >= 4)
        .and_then(|d| d[..4].parse().ok())
}

fn genres(h: &Hit) -> Vec<String> {
    h.genre_ids
        .as_ref()
        .map(|ids| {
            ids.iter()
                .filter_map(|id| genre(*id))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

async fn download(client: &reqwest::Client, url: &str) -> Option<String> {
    let bytes = client
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .await
        .ok()?;
    Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(&bytes)))
}

fn cache_path(key: &str) -> std::path::PathBuf {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    crate::config::cache_dir().join(format!("{:x}.json", h.finish()))
}

fn load_cache<T: DeserializeOwned>(key: &str) -> Option<T> {
    let s = std::fs::read_to_string(cache_path(key)).ok()?;
    serde_json::from_str(&s).ok()
}

fn save_cache<T: Serialize>(key: &str, value: &T) {
    if let Ok(s) = serde_json::to_string(value) {
        let _ = std::fs::write(cache_path(key), s);
    }
}

fn genre(id: u32) -> Option<&'static str> {
    Some(match id {
        28 => "Action",
        12 => "Adventure",
        16 => "Animation",
        35 => "Comedy",
        80 => "Crime",
        99 => "Documentary",
        18 => "Drama",
        10751 => "Family",
        14 => "Fantasy",
        36 => "History",
        27 => "Horror",
        10402 => "Music",
        9648 => "Mystery",
        10749 => "Romance",
        878 => "Sci-Fi",
        10770 => "TV Movie",
        53 => "Thriller",
        10752 => "War",
        37 => "Western",
        10759 => "Action & Adventure",
        10762 => "Kids",
        10763 => "News",
        10764 => "Reality",
        10765 => "Sci-Fi & Fantasy",
        10766 => "Soap",
        10767 => "Talk",
        10768 => "War & Politics",
        _ => return None,
    })
}
