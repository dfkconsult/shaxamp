use id3::{Tag, TagLike, no_tag_ok, partial_tag_ok};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Debug)]
pub struct Track {
    pub path: PathBuf,
    pub display_name: String,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
}

impl Track {
    pub fn from_path(path: PathBuf) -> Self {
        let fallback_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unbekannter Titel")
            .to_string();

        let (artist, title, album) = Self::read_id3_metadata(&path);

        let display_name = match (&artist, &title) {
            (Some(a), Some(t)) => format!("{} - {}", a, t),
            (None, Some(t)) => t.clone(),
            _ => fallback_name,
        };

        Self {
            path,
            display_name,
            artist,
            title,
            album,
        }
    }

    fn read_id3_metadata(path: &Path) -> (Option<String>, Option<String>, Option<String>) {
        let tag_result = Tag::read_from_path(path);
        let Ok(Some(tag)) = no_tag_ok(partial_tag_ok(tag_result)) else {
            return (None, None, None);
        };

        let clean = |opt: Option<&str>| -> Option<String> {
            opt.map(|s| s.trim().trim_matches('\0').to_string())
                .filter(|s| !s.is_empty())
        };

        (clean(tag.artist()), clean(tag.title()), clean(tag.album()))
    }
}

pub fn scan_folder(folder: &Path) -> Vec<Track> {
    let mut tracks: Vec<Track> = WalkDir::new(folder)
        .follow_links(true)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("mp3"))
                .unwrap_or(false)
        })
        .map(|entry| Track::from_path(entry.into_path()))
        .collect();

    tracks.sort_by(|a, b| {
        a.display_name
            .to_lowercase()
            .cmp(&b.display_name.to_lowercase())
    });
    tracks
}
/// Lädt eine .m3u oder .m3u8 Datei und liest ID3-Tags der gefundenen MP3s ein.
pub fn load_m3u(m3u_path: &Path) -> Result<(Vec<Track>, usize, Option<String>), String> {
    let file = File::open(m3u_path).map_err(|e| format!("Liste nicht lesbar: {e}"))?;

    let mut reader = BufReader::new(file);
    let base_dir = m3u_path.parent().unwrap_or_else(|| Path::new("."));

    let mut tracks = Vec::new();
    let mut missing_count = 0;
    let mut first_missing: Option<String> = None;
    let mut pending_title: Option<String> = None;
    let mut buf = Vec::new();

    loop {
        buf.clear();
        let bytes_read = reader
            .read_until(b'\n', &mut buf)
            .map_err(|e| format!("Lesefehler in Liste: {e}"))?;

        if bytes_read == 0 {
            break;
        }

        let raw_line = String::from_utf8_lossy(&buf);
        let line = raw_line.trim().trim_start_matches('\u{feff}');

        if line.is_empty() {
            continue;
        }

        if let Some(info) = line.strip_prefix("#EXTINF:") {
            if let Some((_, title)) = info.split_once(',') {
                let clean_title = title.trim();
                if !clean_title.is_empty() {
                    pending_title = Some(clean_title.to_string());
                }
            }
            continue;
        }

        if line.starts_with('#') {
            continue;
        }

        let without_scheme = line.strip_prefix("file://").unwrap_or(line);
        let cleaned_path = percent_decode(without_scheme);

        let normalized = cleaned_path.replace('\\', "/");
        let raw_path = PathBuf::from(&normalized);

        let candidate = if raw_path.is_absolute() {
            raw_path.clone()
        } else {
            base_dir.join(&raw_path)
        };

        let resolved_path = if candidate.is_file() {
            Some(candidate)
        } else if let Some(file_name) = raw_path.file_name() {
            let fallback = base_dir.join(file_name);
            if fallback.is_file() {
                Some(fallback)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(valid_path) = resolved_path {
            let mut track = Track::from_path(valid_path);
            // Falls die MP3 keine ID3-Tags hat, greift der #EXTINF-Titel aus der Playlist
            if track.title.is_none() {
                if let Some(ext_title) = pending_title.take() {
                    track.display_name = ext_title;
                }
            } else {
                pending_title = None;
            }
            tracks.push(track);
        } else {
            pending_title = None;
            missing_count += 1;
            if first_missing.is_none() {
                first_missing = Some(normalized);
            }
        }
    }

    Ok((tracks, missing_count, first_missing))
}

fn percent_decode(input: &str) -> String {
    let mut bytes = Vec::with_capacity(input.len());
    let raw = input.as_bytes();
    let mut i = 0;

    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let (Some(h1), Some(h2)) = (hex_val(raw[i + 1]), hex_val(raw[i + 2])) {
                bytes.push((h1 << 4) | h2);
                i += 3;
                continue;
            }
        }
        bytes.push(raw[i]);
        i += 1;
    }

    String::from_utf8_lossy(&bytes).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn save_m3u(m3u_path: &Path, tracks: &[Track]) -> Result<(), String> {
    let mut file = fs::File::create(m3u_path)
        .map_err(|e| format!("Datei konnte nicht gespeichert werden: {e}"))?;

    writeln!(file, "#EXTM3U").map_err(|e| format!("Schreibfehler: {e}"))?;

    for track in tracks {
        writeln!(file, "#EXTINF:-1,{}", track.display_name)
            .map_err(|e| format!("Schreibfehler: {e}"))?;
        writeln!(file, "{}", track.path.to_string_lossy())
            .map_err(|e| format!("Schreibfehler: {e}"))?;
    }

    Ok(())
}
