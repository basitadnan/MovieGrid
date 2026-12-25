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
