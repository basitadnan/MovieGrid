use std::path::Path;

/// Text of the sidecar subtitle for `video`, converted to WebVTT when needed.
/// Looks for a file with the same name next to the video.
pub fn load(video: &str) -> Option<String> {
    let path = Path::new(video);
    for ext in ["vtt", "srt"] {
        let Ok(text) = std::fs::read_to_string(path.with_extension(ext)) else {
            continue;
        };
        return Some(if ext == "srt" { srt_to_vtt(&text) } else { text });
    }
    None
}

fn srt_to_vtt(srt: &str) -> String {
    let body: Vec<String> = srt
        .lines()
        .map(|l| {
            if l.contains("-->") {
                l.replace(',', ".")
            } else {
                l.to_string()
            }
        })
        .collect();
    format!("WEBVTT\n\n{}", body.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_srt_timestamps() {
        let vtt = srt_to_vtt("1\n00:00:01,500 --> 00:00:03,000\nHello\n");
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:01.500 --> 00:00:03.000"));
    }

    #[test]
    fn finds_vtt_next_to_video() {
        let dir = std::env::temp_dir().join(format!("mg-subs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("Show S01E01.mkv");
        std::fs::write(dir.join("Show S01E01.vtt"), "WEBVTT\n\n").unwrap();
        assert_eq!(load(video.to_str().unwrap()).as_deref(), Some("WEBVTT\n\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
