use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RepeatMode::Off => "🔁 Repeat: Off",
            RepeatMode::All => "🔁 Repeat: All",
            RepeatMode::One => "🔂 Repeat: One",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualizerMode {
    #[default]
    Spectrum,
    Oscilloscope,
    Off,
}

impl VisualizerMode {
    pub fn next(self) -> Self {
        match self {
            VisualizerMode::Spectrum => VisualizerMode::Oscilloscope,
            VisualizerMode::Oscilloscope => VisualizerMode::Off,
            VisualizerMode::Off => VisualizerMode::Spectrum,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorTheme {
    #[default]
    Classic,
    Metallic,
    DarkBlue,
}

impl ColorTheme {
    pub fn next(self) -> Self {
        match self {
            ColorTheme::Classic => ColorTheme::Metallic,
            ColorTheme::Metallic => ColorTheme::DarkBlue,
            ColorTheme::DarkBlue => ColorTheme::Classic,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default)]
pub struct AppConfig {
    pub last_folder: Option<PathBuf>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub visualizer_mode: VisualizerMode,
    pub color_theme: ColorTheme,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            last_folder: None,
            volume: 0.8,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            visualizer_mode: VisualizerMode::Spectrum,
            color_theme: ColorTheme::Classic,
        }
    }
}

impl AppConfig {
    fn config_path() -> PathBuf {
        if let Ok(home) = std::env::var("HOME") {
            let dir = PathBuf::from(home).join(".config").join("shaxamp");
            let _ = fs::create_dir_all(&dir);
            dir.join("settings.json")
        } else {
            PathBuf::from("shaxamp_settings.json")
        }
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&content) {
                cfg.volume = cfg.volume.clamp(0.0, 1.0);
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
