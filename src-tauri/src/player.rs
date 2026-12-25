use std::path::PathBuf;
use std::process::Command;

pub fn detect() -> Option<String> {
    let candidates = [
        r"C:\Program Files\MPV Player\mpv.exe",
        r"C:\Program Files\mpv\mpv.exe",
        r"C:\Program Files (x86)\mpv\mpv.exe",
    ];
    for c in candidates {
        if PathBuf::from(c).exists() {
            return Some(c.to_string());
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            let p = PathBuf::from(dir).join("mpv.exe");
            if p.exists() {
                return Some(p.to_string_lossy().to_string());
            }
        }
    }
    None
}

pub fn play(path: &str, start: Option<f64>, mpv: Option<&str>) -> Result<(), String> {
    let exe = mpv
        .filter(|p| !p.trim().is_empty())
        .map(str::to_string)
        .or_else(detect)
        .ok_or("mpv not found - set its path in Settings")?;

    let mut cmd = Command::new(exe);
    cmd.arg(path);
    if let Some(s) = start {
        cmd.arg(format!("--start={s}"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to start mpv: {e}"))
}
