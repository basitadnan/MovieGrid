#![windows_subsystem = "windows"]

mod config;
mod player;
mod scan;
mod store;
mod subs;
mod tmdb;

use config::Config;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::Duration;
use tauri::Manager;

struct AppState {
    config: Mutex<Config>,
}

#[tauri::command]
fn scan_movies(folder: String) -> scan::Library {
    let library = scan::scan(&folder);
    // A disconnected drive scans as empty; keep the first-seen ledger intact
    // instead of pruning every path we have on record.
    if std::path::Path::new(&folder).is_dir() {
        store::stamp_first_seen(&library);
    }
    library
}

#[tauri::command]
async fn fetch_metadata(library: scan::Library, api_key: String) -> scan::Library {
    tmdb::enrich(library, &api_key).await
}

#[tauri::command]
async fn fetch_season(tmdb_id: u32, season: u32, api_key: String) -> Vec<tmdb::EpisodeInfo> {
    tmdb::season(tmdb_id, season, &api_key).await
}

#[tauri::command]
fn play_movie(path: String, start: Option<f64>, mpv: Option<String>) -> Result<(), String> {
    player::play(&path, start, mpv.as_deref())
}

#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(state: tauri::State<'_, AppState>, config: Config) {
    config.save();
    *state.config.lock().unwrap() = config;
}

#[tauri::command]
fn load_subtitle(path: String) -> Option<String> {
    subs::load(&path)
}

#[tauri::command]
fn load_user() -> store::User {
    store::load_user()
}

#[tauri::command]
fn save_user(user: store::User) {
    user.save();
}

#[tauri::command]
fn load_library_meta() -> store::LibraryMeta {
    store::load_meta()
}
