use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RadioStation {
    pub name: String,
    pub url: String,
}

const DEFAULT_PLS: &str = include_str!("../radio_stations.pls");

pub fn default_radio_pls_path() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let dir = PathBuf::from(home).join(".config").join("shaxamp");
        let _ = fs::create_dir_all(&dir);
        dir.join("radio_stations.pls")
    } else {
        PathBuf::from("radio_stations.pls")
    }
}

pub fn load_default_stations() -> Vec<RadioStation> {
    let path = default_radio_pls_path();
    if !path.exists() {
        let _ = fs::write(&path, DEFAULT_PLS);
    }
    if let Ok(stations) = load_radio_playlist(&path) {
        if !stations.is_empty() {
            return stations;
        }
    }
    parse_pls_str(DEFAULT_PLS)
}

pub fn load_radio_playlist(path: &Path) -> Result<Vec<RadioStation>, String> {
    let content =
        fs::read_to_string(path).map_err(|e| format!("Could not read radio list: {e}"))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let stations = if ext == "m3u" || ext == "m3u8" {
        parse_m3u_str(&content)
    } else {
        parse_pls_str(&content)
    };

    if stations.is_empty() {
        Err("No valid stream URLs found in the selected file.".to_string())
    } else {
        Ok(stations)
    }
}

pub fn parse_pls_str(content: &str) -> Vec<RadioStation> {
    let mut files: HashMap<usize, String> = HashMap::new();
    let mut titles: HashMap<usize, String> = HashMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("File") {
            if let Some((idx_str, val)) = rest.split_once('=') {
                if let Ok(idx) = idx_str.trim().parse::<usize>() {
                    files.insert(idx, val.trim().to_string());
                }
            }
        } else if let Some(rest) = line.strip_prefix("Title") {
            if let Some((idx_str, val)) = rest.split_once('=') {
                if let Ok(idx) = idx_str.trim().parse::<usize>() {
                    titles.insert(idx, val.trim().to_string());
                }
            }
        }
    }

    let mut indices: Vec<usize> = files.keys().copied().collect();
    indices.sort_unstable();

    indices
        .into_iter()
        .filter_map(|idx| {
            let url = files.remove(&idx)?;
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return None;
            }
            let name = titles.remove(&idx).unwrap_or_else(|| url.clone());
            Some(RadioStation { name, url })
        })
        .collect()
}

fn parse_m3u_str(content: &str) -> Vec<RadioStation> {
    let mut stations = Vec::new();
    let mut pending_title: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            if let Some((_, title)) = info.split_once(',') {
                let t = title.trim();
                if !t.is_empty() {
                    pending_title = Some(t.to_string());
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with("http://") || line.starts_with("https://") {
            let name = pending_title.take().unwrap_or_else(|| line.to_string());
            stations.push(RadioStation {
                name,
                url: line.to_string(),
            });
        }
    }
    stations
}
