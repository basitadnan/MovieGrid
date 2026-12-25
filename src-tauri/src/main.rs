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

#[tauri::command]
fn export_user() -> Result<String, String> {
    let user = store::load_user();
    let json = serde_json::to_string_pretty(&user).map_err(|e| e.to_string())?;
    let dir = config::dir().join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("user-{}.json", store::now()));
    store::write_atomic(&path, &json).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn import_user(json: String) -> Result<store::User, String> {
    let mut user: store::User =
        serde_json::from_str(&json).map_err(|e| format!("Not a MovieGrid backup: {e}"))?;
    store::backup_user("before-import");
    user.version = store::USER_VERSION;
    user.save();
    Ok(user)
}

/// Single instance without extra crates: the first process holds a loopback
/// port, and the OS frees it the moment that process dies, so a crash can never
/// leave a stale lock behind. A second launch pings the port and exits.
const GUARD_ADDR: &str = "127.0.0.1:47319";
const GUARD_PING: &[u8] = b"moviegrid";

enum Guard {
    Primary(TcpListener),
    AlreadyRunning,
    // The port belongs to something unrelated; start anyway.
    Unrelated,
}

fn claim_instance() -> Guard {
    if let Ok(listener) = TcpListener::bind(GUARD_ADDR) {
        return Guard::Primary(listener);
    }
    let Ok(mut sock) = TcpStream::connect(GUARD_ADDR) else {
        return Guard::Unrelated;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = sock.write_all(GUARD_PING);
    let mut buf = [0u8; 16];
    match sock.read(&mut buf) {
        Ok(n) if &buf[..n] == GUARD_PING => Guard::AlreadyRunning,
        _ => Guard::Unrelated,
    }
}

fn main() {
    let guard = claim_instance();
    if let Guard::AlreadyRunning = &guard {
        return;
    }
    tauri::Builder::default()
        .manage(AppState {
            config: Mutex::new(Config::load()),
        })
        .setup(move |app| {
            if let Guard::Primary(listener) = guard {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    for mut sock in listener.incoming().flatten() {
                        let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 16];
                        let Ok(n) = sock.read(&mut buf) else { continue };
                        if &buf[..n] != GUARD_PING {
                            continue;
                        }
                        let _ = sock.write_all(GUARD_PING);
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_movies,
            fetch_metadata,
            fetch_season,
            play_movie,
            get_config,
            save_config,
            load_subtitle,
            load_user,
            save_user,
            load_library_meta,
            export_user,
            import_user
        ])
        .run(tauri::generate_context!())
        .expect("error while running MovieGrid");
}
