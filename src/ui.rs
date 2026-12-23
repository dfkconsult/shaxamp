use crate::audio::{
    AudioCommand, AudioEngine, AudioEvent, NUM_BANDS, PlaybackStatus, VisualizerData,
    WAVEFORM_POINTS,
};
use crate::config::{AppConfig, ColorTheme, RepeatMode, VisualizerMode};
use crate::playlist::{Track, load_m3u, save_m3u, scan_folder};
use crate::radio::{RadioStation, load_default_stations, load_radio_playlist};
use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2};
use rand::Rng;
use std::time::{Duration, Instant};

struct SteelPalette;

impl SteelPalette {
    const SHADOW_DEEP: Color32 = Color32::from_rgb(24, 27, 32); // #181B20
    const STEEL_DARK: Color32 = Color32::from_rgb(44, 49, 58); // #2C313A
    const STEEL_MID: Color32 = Color32::from_rgb(74, 82, 96); // #4A5260
    const METALLIC_SHEEN: Color32 = Color32::from_rgb(126, 138, 156); // #7E8A9C
    const HIGHLIGHT: Color32 = Color32::from_rgb(208, 216, 228); // #D0D8E4
    const SPECULAR_GLINT: Color32 = Color32::from_rgb(242, 246, 252); // #F2F6FC
}

fn draw_bevel_border(
    painter: &egui::Painter,
    rect: egui::Rect,
    top_left: Color32,
    bottom_right: Color32,
) {
    let r = rect.shrink(0.5);
    painter.line_segment(
        [r.left_top(), r.right_top()],
        Stroke::new(1.0_f32, top_left),
    );
    painter.line_segment(
        [r.left_top(), r.left_bottom()],
        Stroke::new(1.0_f32, top_left),
    );
    painter.line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0_f32, bottom_right),
    );
    painter.line_segment(
        [r.right_top(), r.right_bottom()],
        Stroke::new(1.0_f32, bottom_right),
    );
}

fn paint_glossy_metal_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: CornerRadius,
    base_bg: Color32,
    glint_alpha: u8,
    pressed: bool,
) {
    painter.rect_filled(rect, radius, base_bg);

    // Sharp diagonal specular sheen via vertex mesh (tight glint band)
    let mut mesh = egui::Mesh::default();
    let glint = Color32::from_rgba_unmultiplied(242, 246, 252, glint_alpha);
    let sheen = Color32::from_rgba_unmultiplied(126, 138, 156, glint_alpha / 2);
    let shade = Color32::from_rgba_unmultiplied(24, 27, 32, glint_alpha);

    let mid_top = egui::pos2(rect.left() + rect.width() * 0.35, rect.top());
    let mid_bot = egui::pos2(rect.left() + rect.width() * 0.65, rect.bottom());

    mesh.colored_vertex(rect.left_top(), shade);
    mesh.colored_vertex(mid_top, glint);
    mesh.colored_vertex(rect.right_top(), sheen);
    mesh.colored_vertex(rect.left_bottom(), sheen);
    mesh.colored_vertex(mid_bot, glint);
    mesh.colored_vertex(rect.right_bottom(), shade);

    mesh.add_triangle(0, 1, 3);
    mesh.add_triangle(1, 4, 3);
    mesh.add_triangle(1, 2, 4);
    mesh.add_triangle(2, 5, 4);
    painter.add(egui::Shape::mesh(mesh));

    let (tl, br) = if pressed {
        (SteelPalette::SHADOW_DEEP, SteelPalette::HIGHLIGHT)
    } else {
        (SteelPalette::HIGHLIGHT, SteelPalette::SHADOW_DEEP)
    };
    draw_bevel_border(painter, rect, tl, br);
}

fn paint_glossy_metal_to_shapes(
    shapes: &mut Vec<egui::Shape>,
    rect: egui::Rect,
    radius: CornerRadius,
    base_bg: Color32,
    glint_alpha: u8,
) {
    shapes.push(egui::Shape::rect_filled(rect, radius, base_bg));

    let mut mesh = egui::Mesh::default();
    let glint = Color32::from_rgba_unmultiplied(242, 246, 252, glint_alpha);
    let sheen = Color32::from_rgba_unmultiplied(126, 138, 156, glint_alpha / 2);
    let shade = Color32::from_rgba_unmultiplied(24, 27, 32, glint_alpha);

    let mid_top = egui::pos2(rect.left() + rect.width() * 0.35, rect.top());
    let mid_bot = egui::pos2(rect.left() + rect.width() * 0.65, rect.bottom());

    mesh.colored_vertex(rect.left_top(), shade);
    mesh.colored_vertex(mid_top, glint);
    mesh.colored_vertex(rect.right_top(), sheen);
    mesh.colored_vertex(rect.left_bottom(), sheen);
    mesh.colored_vertex(mid_bot, glint);
    mesh.colored_vertex(rect.right_bottom(), shade);

    mesh.add_triangle(0, 1, 3);
    mesh.add_triangle(1, 4, 3);
    mesh.add_triangle(1, 2, 4);
    mesh.add_triangle(2, 5, 4);
    shapes.push(egui::Shape::mesh(mesh));

    let r = rect.shrink(0.5);
    let tl = Stroke::new(1.0_f32, SteelPalette::HIGHLIGHT);
    let br = Stroke::new(1.0_f32, SteelPalette::SHADOW_DEEP);
    shapes.push(egui::Shape::line_segment([r.left_top(), r.right_top()], tl));
    shapes.push(egui::Shape::line_segment(
        [r.left_top(), r.left_bottom()],
        tl,
    ));
    shapes.push(egui::Shape::line_segment(
        [r.left_bottom(), r.right_bottom()],
        br,
    ));
    shapes.push(egui::Shape::line_segment(
        [r.right_top(), r.right_bottom()],
        br,
    ));
}

#[derive(Clone, Copy)]
struct ThemePalette {
    is_metallic: bool,
    window_bg: Color32,
    deck_bg: Color32,
    playlist_bg: Color32,
    border: Color32,
    accent_title: Color32,
    lcd_bg: Color32,
    lcd_border: Color32,
    lcd_grid: Color32,
    lcd_time: Color32,
    lcd_title: Color32,
    lcd_sub: Color32,
    btn_bg: Color32,
    btn_hover: Color32,
    btn_pressed: Color32,
    btn_bevel_light: Color32,
    btn_bevel_dark: Color32,
    btn_text: Color32,
    icon_active: Color32,
    playlist_active: Color32,
    playlist_text: Color32,
    scope_line: Color32,
    scope_glow: Color32,
}

impl ThemePalette {
    fn from_theme(theme: ColorTheme) -> Self {
        match theme {
            ColorTheme::Classic => Self {
                is_metallic: false,
                window_bg: Color32::from_rgb(28, 30, 36),
                deck_bg: Color32::from_rgb(20, 22, 26),
                playlist_bg: Color32::from_rgb(16, 18, 22),
                border: Color32::from_rgb(70, 75, 88),
                accent_title: Color32::from_rgb(230, 180, 60),
                lcd_bg: Color32::from_rgb(10, 14, 12),
                lcd_border: Color32::from_rgb(45, 55, 50),
                lcd_grid: Color32::from_rgb(20, 32, 24),
                lcd_time: Color32::from_rgb(50, 235, 90),
                lcd_title: Color32::from_rgb(230, 255, 235),
                lcd_sub: Color32::from_rgb(150, 195, 160),
                btn_bg: Color32::from_rgb(48, 52, 62),
                btn_hover: Color32::from_rgb(66, 72, 86),
                btn_pressed: Color32::from_rgb(36, 40, 48),
                btn_bevel_light: Color32::from_rgb(92, 100, 118),
                btn_bevel_dark: Color32::from_rgb(20, 22, 28),
                btn_text: Color32::LIGHT_GRAY,
                icon_active: Color32::from_rgb(50, 235, 90),
                playlist_active: Color32::from_rgb(50, 235, 90),
                playlist_text: Color32::from_rgb(225, 225, 230),
                scope_line: Color32::from_rgb(55, 240, 95),
                scope_glow: Color32::from_rgba_unmultiplied(45, 235, 90, 45),
            },
            ColorTheme::Metallic => Self {
                is_metallic: true,
                window_bg: SteelPalette::SHADOW_DEEP,
                deck_bg: SteelPalette::STEEL_DARK,
                playlist_bg: Color32::from_rgb(34, 38, 46),
                border: SteelPalette::METALLIC_SHEEN,
                accent_title: SteelPalette::SPECULAR_GLINT,
                lcd_bg: Color32::from_rgb(18, 20, 25),
                lcd_border: SteelPalette::METALLIC_SHEEN,
                lcd_grid: Color32::from_rgb(34, 38, 46),
                lcd_time: SteelPalette::SPECULAR_GLINT,
                lcd_title: SteelPalette::HIGHLIGHT,
                lcd_sub: SteelPalette::METALLIC_SHEEN,
                btn_bg: SteelPalette::STEEL_MID,
                btn_hover: Color32::from_rgb(96, 106, 124),
                btn_pressed: SteelPalette::STEEL_DARK,
                btn_bevel_light: SteelPalette::HIGHLIGHT,
                btn_bevel_dark: SteelPalette::SHADOW_DEEP,
                btn_text: SteelPalette::HIGHLIGHT,
                // Dark blue when active (used on metallic buttons & active playlist track)
                icon_active: Color32::from_rgb(10, 52, 138),
                playlist_active: Color32::from_rgb(10, 52, 138),
                // Black text for playlist items & metallic icon buttons
                playlist_text: Color32::from_rgb(16, 18, 22),
                scope_line: SteelPalette::HIGHLIGHT,
                scope_glow: Color32::from_rgba_unmultiplied(208, 216, 228, 55),
            },
            ColorTheme::DarkBlue => Self {
                is_metallic: false,
                window_bg: Color32::from_rgb(14, 22, 38),
                deck_bg: Color32::from_rgb(10, 17, 30),
                playlist_bg: Color32::from_rgb(8, 13, 24),
                border: Color32::from_rgb(44, 76, 124),
                accent_title: Color32::from_rgb(90, 195, 255),
                lcd_bg: Color32::from_rgb(6, 11, 22),
                lcd_border: Color32::from_rgb(34, 62, 102),
                lcd_grid: Color32::from_rgb(14, 26, 48),
                lcd_time: Color32::from_rgb(60, 220, 255),
                lcd_title: Color32::from_rgb(220, 242, 255),
                lcd_sub: Color32::from_rgb(130, 175, 220),
                btn_bg: Color32::from_rgb(24, 38, 64),
                btn_hover: Color32::from_rgb(36, 56, 92),
                btn_pressed: Color32::from_rgb(16, 26, 46),
                btn_bevel_light: Color32::from_rgb(64, 102, 158),
                btn_bevel_dark: Color32::from_rgb(8, 14, 26),
                btn_text: Color32::from_rgb(215, 232, 250),
                icon_active: Color32::from_rgb(60, 220, 255),
                playlist_active: Color32::from_rgb(60, 220, 255),
                playlist_text: Color32::from_rgb(215, 230, 248),
                scope_line: Color32::from_rgb(60, 220, 255),
                scope_glow: Color32::from_rgba_unmultiplied(50, 190, 255, 50),
            },
        }
    }

    fn spectrum_color(
        theme: ColorTheme,
        band_idx: usize,
        total_bands: usize,
        height_ratio: f32,
    ) -> Color32 {
        match theme {
            ColorTheme::Classic => {
                if height_ratio < 0.62 {
                    Color32::from_rgb(45, 225, 85)
                } else if height_ratio < 0.85 {
                    Color32::from_rgb(235, 215, 45)
                } else {
                    Color32::from_rgb(235, 60, 55)
                }
            }
            ColorTheme::Metallic => {
                // Full HSV rainbow across frequency bands with vertical brightness lift
                let hue = (band_idx as f32 / total_bands.max(1) as f32) * 0.85;
                let val = 0.78 + height_ratio * 0.22;
                hsv_to_rgb(hue, 0.90, val)
            }
            ColorTheme::DarkBlue => {
                if height_ratio < 0.55 {
                    Color32::from_rgb(40, 155, 255)
                } else if height_ratio < 0.82 {
                    Color32::from_rgb(70, 235, 255)
                } else {
                    Color32::from_rgb(190, 245, 255)
                }
            }
        }
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h6 = (h.fract() * 6.0).abs();
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}
#[derive(Clone)]
enum StatusBanner {
    Info(String),
    Error(String),
}

pub struct ShaxAmpApp {
    audio: AudioEngine,
    config: AppConfig,
    playlist: Vec<Track>,
    current_index: Option<usize>,
    track_gen: u64,
    status: PlaybackStatus,
    elapsed: Duration,
    total_duration: Option<Duration>,
    is_seeking: bool,
    seek_preview_secs: f32,
    volume: f32,
    status_message: String,
    banner: Option<StatusBanner>,
    smoothed_bars: [f32; NUM_BANDS],
    peak_bars: [f32; NUM_BANDS],
    peak_hold_timers: [f32; NUM_BANDS],
    last_vis_frame: Instant,
    show_radio: bool,
    radio_stations: Vec<RadioStation>,
    current_station_index: Option<usize>,
    is_radio_mode: bool,
    stream_now_playing: Option<String>,
}

impl ShaxAmpApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        let palette = ThemePalette::from_theme(config.color_theme);
        Self::apply_egui_visuals(&cc.egui_ctx, &palette);

        let initial_volume = config.volume;
        let audio = AudioEngine::new();
        let _ = audio.cmd_tx.send(AudioCommand::SetVolume(initial_volume));

        Self {
            audio,
            config,
            playlist: Vec::new(),
            current_index: None,
            track_gen: 0,
            status: PlaybackStatus::Stopped,
            elapsed: Duration::ZERO,
            total_duration: None,
            is_seeking: false,
            seek_preview_secs: 0.0,
            volume: initial_volume,
            status_message: "Ready – Open a folder or playlist".to_string(),
            banner: None,
            smoothed_bars: [0.0; NUM_BANDS],
            peak_bars: [0.0; NUM_BANDS],
            peak_hold_timers: [0.0; NUM_BANDS],
            last_vis_frame: Instant::now(),
            show_radio: false,
            radio_stations: load_default_stations(),
            current_station_index: None,
            is_radio_mode: false,
            stream_now_playing: None,
        }
    }

    fn apply_egui_visuals(ctx: &egui::Context, palette: &ThemePalette) {
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = palette.window_bg;
        visuals.panel_fill = palette.window_bg;
        visuals.widgets.inactive.bg_fill = palette.btn_bg;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.btn_text);
        visuals.widgets.hovered.bg_fill = palette.btn_hover;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.btn_text);
        visuals.widgets.active.bg_fill = palette.btn_pressed;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.btn_text);
        ctx.set_visuals(visuals);
    }

    fn play_station(&mut self, index: usize) {
        if let Some(station) = self.radio_stations.get(index).cloned() {
            self.track_gen = self.track_gen.wrapping_add(1);
            self.is_radio_mode = true;
            self.current_station_index = Some(index);
            self.current_index = None;
            self.status_message = station.name;
            self.stream_now_playing = Some("Connecting to stream...".to_string());
            self.total_duration = None;
            self.elapsed = Duration::ZERO;
            self.is_seeking = false;
            self.banner = None;
            let _ = self
                .audio
                .cmd_tx
                .send(AudioCommand::PlayStream(station.url, self.track_gen));
        }
    }

    fn open_radio_list_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Load Radio Stations (.pls / .m3u)")
            .add_filter("Radio Playlist (PLS/M3U)", &["pls", "m3u", "m3u8"])
            .add_filter("All Files", &["*"]);

        if let Some(last_dir) = &self.config.last_folder {
            if last_dir.is_dir() {
                dialog = dialog.set_directory(last_dir);
            }
        }

        if let Some(file) = dialog.pick_file() {
            match load_radio_playlist(&file) {
                Ok(stations) => {
                    self.radio_stations = stations;
                    self.current_station_index = None;
                    self.banner = Some(StatusBanner::Info(format!(
                        "Loaded {} radio station(s).",
                        self.radio_stations.len()
                    )));
                }
                Err(err) => self.banner = Some(StatusBanner::Error(err)),
            }
        }
    }

    fn play_track(&mut self, index: usize) {
        if let Some(track) = self.playlist.get(index) {
            self.track_gen = self.track_gen.wrapping_add(1);
            self.is_radio_mode = false;
            self.current_station_index = None;
            self.stream_now_playing = None;
            self.current_index = Some(index);
            self.status_message = track.display_name.clone();
            self.total_duration = None;
            self.elapsed = Duration::ZERO;
            self.is_seeking = false;
            self.banner = None;
            let _ = self
                .audio
                .cmd_tx
                .send(AudioCommand::PlayFile(track.path.clone(), self.track_gen));
        }
    }

    fn pick_random_index(&self, exclude: Option<usize>) -> usize {
        let len = self.playlist.len();
        if len <= 1 {
            return 0;
        }
        let mut rng = rand::rng();
        loop {
            let candidate = rng.random_range(0..len);
            if Some(candidate) != exclude {
                return candidate;
            }
        }
    }

    fn on_track_finished(&mut self) {
        if self.playlist.is_empty() {
            return;
        }
        if self.config.repeat_mode == RepeatMode::One {
            if let Some(idx) = self.current_index {
                self.play_track(idx);
            }
            return;
        }
        if self.config.shuffle {
            let next_idx = self.pick_random_index(self.current_index);
            self.play_track(next_idx);
            return;
        }
        match self.current_index {
            Some(idx) if idx + 1 < self.playlist.len() => self.play_track(idx + 1),
            Some(_) if self.config.repeat_mode == RepeatMode::All => self.play_track(0),
            _ => {}
        }
    }

    fn play_next(&mut self) {
        if self.is_radio_mode {
            if self.radio_stations.is_empty() {
                return;
            }
            let next_station = match self.current_station_index {
                Some(idx) if idx + 1 < self.radio_stations.len() => idx + 1,
                _ => 0,
            };
            self.play_station(next_station);
            return;
        }

        if self.playlist.is_empty() {
            return;
        }
        if self.config.shuffle {
            let next_idx = self.pick_random_index(self.current_index);
            self.play_track(next_idx);
            return;
        }
        let next_idx = match self.current_index {
            Some(idx) if idx + 1 < self.playlist.len() => idx + 1,
            _ => 0,
        };
        self.play_track(next_idx);
    }

    fn play_prev(&mut self) {
        if self.is_radio_mode {
            if self.radio_stations.is_empty() {
                return;
            }
            let prev_station = match self.current_station_index {
                Some(idx) if idx > 0 => idx - 1,
                _ => self.radio_stations.len() - 1,
            };
            self.play_station(prev_station);
            return;
        }

        if self.playlist.is_empty() {
            return;
        }
        let prev_idx = match self.current_index {
            Some(idx) if idx > 0 => idx - 1,
            _ => self.playlist.len() - 1,
        };
        self.play_track(prev_idx);
    }

    fn open_folder_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title("Select Music Folder");
        if let Some(last_dir) = &self.config.last_folder {
            if last_dir.is_dir() {
                dialog = dialog.set_directory(last_dir);
            }
        }
        if let Some(folder) = dialog.pick_folder() {
            self.config.last_folder = Some(folder.clone());
            self.config.save();
            let tracks = scan_folder(&folder);
            if tracks.is_empty() {
                self.banner = Some(StatusBanner::Error(
                    "No MP3 files found in the selected folder.".to_string(),
                ));
            } else {
                self.playlist = tracks;
                self.play_track(0);
            }
        }
    }
    fn open_m3u_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open Playlist (.m3u / .m3u8)")
            .add_filter("Playlist (M3U)", &["m3u", "m3u8", "M3U", "M3U8"])
            .add_filter("All Files", &["*"]);

        if let Some(last_dir) = &self.config.last_folder {
            if last_dir.is_dir() {
                dialog = dialog.set_directory(last_dir);
            }
        }

        if let Some(file) = dialog.pick_file() {
            if let Some(parent) = file.parent() {
                self.config.last_folder = Some(parent.to_path_buf());
                self.config.save();
            }

            match load_m3u(&file) {
                Ok((tracks, missing, first_missing)) => {
                    if tracks.is_empty() {
                        let msg = if let Some(sample) = first_missing {
                            format!("Track not found (e.g. {})", sample)
                        } else {
                            "The selected playlist contains no entries.".to_string()
                        };
                        self.banner = Some(StatusBanner::Error(msg));
                    } else {
                        self.playlist = tracks;
                        self.play_track(0);
                        if missing > 0 {
                            self.banner = Some(StatusBanner::Error(format!(
                                "{} track(s) from the playlist could not be found.",
                                missing
                            )));
                        }
                    }
                }
                Err(err) => self.banner = Some(StatusBanner::Error(err)),
            }
        }
    }

    fn save_m3u_dialog(&mut self) {
        if self.playlist.is_empty() {
            self.banner = Some(StatusBanner::Error(
                "Playlist is empty – nothing to save.".to_string(),
            ));
            return;
        }

        let mut dialog = rfd::FileDialog::new()
            .set_title("Save Playlist")
            .add_filter("Playlist (M3U)", &["m3u"])
            .set_file_name("my_playlist.m3u");

        if let Some(last_dir) = &self.config.last_folder {
            if last_dir.is_dir() {
                dialog = dialog.set_directory(last_dir);
            }
        }

        if let Some(mut file) = dialog.save_file() {
            if file.extension().is_none() {
                file.set_extension("m3u");
            }
            match save_m3u(&file, &self.playlist) {
                Ok(()) => {
                    self.banner = Some(StatusBanner::Info(
                        "Playlist saved successfully.".to_string(),
                    ));
                }
                Err(err) => self.banner = Some(StatusBanner::Error(err)),
            }
        }
    }

    fn format_duration(d: Duration) -> String {
        let secs = d.as_secs();
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    fn shaxamp_icon_button(
        ui: &mut egui::Ui,
        palette: &ThemePalette,
        size: Vec2,
        symbol: &str,
        active: bool,
        tooltip: &str,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let response = response.on_hover_text(tooltip);

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let radius = CornerRadius::same(5);
            let is_pressed = response.is_pointer_button_down_on();

            if !is_pressed {
                painter.rect_filled(
                    rect.translate(Vec2::new(1.5, 1.5)),
                    radius,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                );
            }

            let face_rect = if is_pressed {
                rect.translate(Vec2::new(0.8, 0.8))
            } else {
                rect
            };

            let bg_color = if is_pressed {
                palette.btn_pressed
            } else if response.hovered() {
                palette.btn_hover
            } else {
                palette.btn_bg
            };

            if palette.is_metallic {
                paint_glossy_metal_rect(painter, face_rect, radius, bg_color, 55, is_pressed);
            } else {
                painter.rect_filled(face_rect, radius, bg_color);
                let (top_left_col, bottom_right_col) = if is_pressed {
                    (palette.btn_bevel_dark, palette.btn_bevel_light)
                } else {
                    (palette.btn_bevel_light, palette.btn_bevel_dark)
                };
                draw_bevel_border(
                    painter,
                    face_rect.shrink(1.0),
                    top_left_col,
                    bottom_right_col,
                );
                painter.rect_stroke(
                    face_rect,
                    radius,
                    Stroke::new(1.0_f32, palette.btn_bevel_dark),
                    egui::StrokeKind::Inside,
                );
            }

            let icon_color = if active {
                palette.icon_active
            } else if palette.is_metallic {
                Color32::from_rgb(16, 18, 22)
            } else {
                palette.btn_text
            };

            painter.text(
                face_rect.center(),
                egui::Align2::CENTER_CENTER,
                symbol,
                FontId::proportional(15.0),
                icon_color,
            );
        }

        response
    }

    fn draw_visualizer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, palette: &ThemePalette) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_vis_frame)
            .as_secs_f32()
            .min(0.1);
        self.last_vis_frame = now;

        let snapshot = if self.status == PlaybackStatus::Playing {
            self.audio
                .vis_data
                .lock()
                .map(|d| d.clone())
                .unwrap_or_default()
        } else {
            VisualizerData::default()
        };

        let mut any_bar_active = false;
        for i in 0..NUM_BANDS {
            let target = snapshot.spectrum[i];
            if target >= self.smoothed_bars[i] {
                self.smoothed_bars[i] = target;
            } else {
                self.smoothed_bars[i] = (self.smoothed_bars[i] - dt * 2.4).max(target).max(0.0);
            }

            if self.smoothed_bars[i] >= self.peak_bars[i] {
                self.peak_bars[i] = self.smoothed_bars[i];
                self.peak_hold_timers[i] = 0.45;
            } else if self.peak_hold_timers[i] > 0.0 {
                self.peak_hold_timers[i] -= dt;
            } else {
                self.peak_bars[i] = (self.peak_bars[i] - dt * 1.1).max(0.0);
            }

            if self.smoothed_bars[i] > 0.005 || self.peak_bars[i] > 0.005 {
                any_bar_active = true;
            }
        }

        if any_bar_active && self.status != PlaybackStatus::Playing {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let desired_size = Vec2::new(ui.available_width(), 54.0);
        let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
        let response =
            response.on_hover_text("Click to switch visualizer (Spectrum / Oscilloscope / Off)");

        if response.clicked() {
            self.config.visualizer_mode = self.config.visualizer_mode.next();
            self.config.save();
        }

        if !ui.is_rect_visible(rect) {
            return;
        }

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(4), palette.lcd_bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, palette.lcd_border),
            egui::StrokeKind::Inside,
        );

        let inner = rect.shrink2(Vec2::new(6.0, 5.0));

        for row in 1..=3 {
            let y = inner.min.y + inner.height() * (row as f32 / 4.0);
            painter.line_segment(
                [egui::pos2(inner.min.x, y), egui::pos2(inner.max.x, y)],
                Stroke::new(0.5_f32, palette.lcd_grid),
            );
        }

        let theme = self.config.color_theme;
        match self.config.visualizer_mode {
            VisualizerMode::Spectrum => {
                let gap = 2.5_f32;
                let total_gaps = gap * (NUM_BANDS as f32 - 1.0);
                let bar_w = ((inner.width() - total_gaps) / NUM_BANDS as f32).max(2.0);
                let segments = 14usize;
                let seg_gap = 1.2_f32;
                let seg_h = ((inner.height() - seg_gap * (segments as f32 - 1.0))
                    / segments as f32)
                    .max(1.5);

                for i in 0..NUM_BANDS {
                    let x0 = inner.min.x + i as f32 * (bar_w + gap);
                    let x1 = x0 + bar_w;
                    let level = self.smoothed_bars[i];
                    let active_segs = (level * segments as f32).round() as usize;

                    for s in 0..active_segs {
                        let y1 = inner.max.y - s as f32 * (seg_h + seg_gap);
                        let y0 = y1 - seg_h;
                        let ratio = s as f32 / segments as f32;
                        let col = ThemePalette::spectrum_color(theme, i, NUM_BANDS, ratio);

                        painter.rect_filled(
                            egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)),
                            CornerRadius::ZERO,
                            col,
                        );
                    }

                    let peak_val = self.peak_bars[i];
                    if peak_val > 0.03 {
                        let peak_y = inner.max.y - peak_val * (inner.height() - 2.0);
                        painter.line_segment(
                            [egui::pos2(x0, peak_y), egui::pos2(x1, peak_y)],
                            Stroke::new(1.5_f32, palette.lcd_title),
                        );
                    }
                }
            }
            VisualizerMode::Oscilloscope => {
                let mid_y = inner.center().y;
                let amp_scale = inner.height() * 0.45;
                let mut points = Vec::with_capacity(WAVEFORM_POINTS);

                for i in 0..WAVEFORM_POINTS {
                    let t = i as f32 / (WAVEFORM_POINTS as f32 - 1.0);
                    let x = inner.min.x + t * inner.width();
                    let sample = if self.status == PlaybackStatus::Playing {
                        snapshot.waveform[i]
                    } else {
                        0.0
                    };
                    let y = (mid_y - sample * amp_scale).clamp(inner.min.y, inner.max.y);
                    points.push(egui::pos2(x, y));
                }

                if theme == ColorTheme::Metallic {
                    for w in 0..(WAVEFORM_POINTS - 1) {
                        let hue = (w as f32 / WAVEFORM_POINTS as f32) * 0.85;
                        let seg_col = hsv_to_rgb(hue, 0.90, 1.0);
                        painter.line_segment(
                            [points[w], points[w + 1]],
                            Stroke::new(1.8_f32, seg_col),
                        );
                    }
                } else {
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(3.0_f32, palette.scope_glow),
                    ));
                    painter.add(egui::Shape::line(
                        points,
                        Stroke::new(1.6_f32, palette.scope_line),
                    ));
                }
            }
            VisualizerMode::Off => {
                painter.text(
                    inner.center(),
                    egui::Align2::CENTER_CENTER,
                    "VISUALIZER OFF (CLICK TO ENABLE)",
                    FontId::monospace(11.0),
                    palette.lcd_sub,
                );
            }
        }

        let mode_tag = match self.config.visualizer_mode {
            VisualizerMode::Spectrum => "SPEC",
            VisualizerMode::Oscilloscope => "SCOPE",
            VisualizerMode::Off => "",
        };
        if !mode_tag.is_empty() {
            painter.text(
                egui::pos2(inner.max.x - 2.0, inner.min.y),
                egui::Align2::RIGHT_TOP,
                mode_tag,
                FontId::monospace(9.5),
                palette.lcd_sub,
            );
        }
    }
}
impl eframe::App for ShaxAmpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.audio.event_rx.try_recv() {
            match event {
                AudioEvent::StatusChanged(new_status) => self.status = new_status,
                AudioEvent::Elapsed(d) => {
                    if !self.is_seeking {
                        self.elapsed = d;
                    }
                }
                AudioEvent::TotalDuration(track_gen, dur) => {
                    if track_gen == self.track_gen {
                        self.total_duration = dur;
                    }
                }
                AudioEvent::TrackFinished => self.on_track_finished(),
                AudioEvent::StreamTitle(track_gen, title) => {
                    if track_gen == self.track_gen {
                        self.stream_now_playing = Some(title);
                    }
                }
                AudioEvent::Error(err) => self.banner = Some(StatusBanner::Error(err)),
            }
        }

        if self.status == PlaybackStatus::Playing {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let palette = ThemePalette::from_theme(self.config.color_theme);
        Self::apply_egui_visuals(ctx, &palette);

        if let Some(banner_state) = self.banner.clone() {
            let (bg_color, border_color, text_color, display_text) = match banner_state {
                StatusBanner::Info(msg) => (
                    palette.lcd_bg,
                    palette.border,
                    palette.lcd_title,
                    format!("[i] {}", msg),
                ),
                StatusBanner::Error(msg) => (
                    Color32::from_rgb(75, 32, 32),
                    Color32::from_rgb(180, 75, 75),
                    Color32::from_rgb(255, 225, 225),
                    format!("[!] {}", msg),
                ),
            };

            egui::TopBottomPanel::bottom("status_banner")
                .frame(
                    egui::Frame::NONE
                        .fill(bg_color)
                        .stroke(Stroke::new(1.0_f32, border_color))
                        .inner_margin(8.0),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(display_text)
                                .font(FontId::proportional(14.0))
                                .color(text_color),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let close_btn = egui::Button::new(
                                RichText::new("X").font(FontId::proportional(14.0)).strong(),
                            )
                            .min_size(Vec2::new(28.0, 24.0));
                            if ui.add(close_btn).clicked() {
                                self.banner = None;
                            }
                        });
                    });
                });
        }

        let central_frame = egui::Frame::central_panel(&ctx.style())
            .fill(palette.window_bg)
            .inner_margin(egui::Margin::same(4));

        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| {
                // === 1. SHAXAMP MAIN DECK ===
                let deck_bg_idx = ui.painter().add(egui::Shape::Noop);
                let deck_res = egui::Frame::NONE
                    .fill(if palette.is_metallic {
                        Color32::TRANSPARENT
                    } else {
                        palette.deck_bg
                    })
                    .stroke(if palette.is_metallic {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.5_f32, palette.border)
                    })
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        // Stealth Theme Switcher on "SHAXAMP" Title Label
                        ui.horizontal(|ui| {
                            let title_resp = ui.add(
                                egui::Label::new(
                                    RichText::new("SHAXAMP")
                                        .font(FontId::proportional(14.0))
                                        .strong()
                                        .color(palette.accent_title),
                                )
                                .sense(egui::Sense::click()),
                            );
                            if title_resp.clicked() {
                                self.config.color_theme = self.config.color_theme.next();
                                self.config.save();
                            }
                        });

                        ui.add_space(6.0);

                        // LCD Display + Right-Side Shuffle/Repeat Stack
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let btn_size = 32.0_f32;
                            let btn_gap = 6.0_f32;
                            let col_gap = 8.0_f32;
                            let total_height = btn_size * 2.0 + btn_gap;
                            let display_width =
                                (ui.available_width() - btn_size - col_gap).max(180.0);

                            let pad = 8.0_f32;
                            egui::Frame::NONE
                                .fill(palette.lcd_bg)
                                .stroke(Stroke::new(1.0_f32, palette.lcd_border))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(pad)
                                .show(ui, |ui| {
                                    let inner_w = (display_width - pad * 2.0 - 2.0).max(150.0);
                                    let inner_h = total_height - pad * 2.0;
                                    ui.set_min_size(Vec2::new(inner_w, inner_h));
                                    ui.set_max_size(Vec2::new(inner_w, inner_h));

                                    ui.horizontal_centered(|ui| {
                                        ui.vertical(|ui| {
                                            let shown_elapsed = if self.is_seeking {
                                                Duration::from_secs_f32(self.seek_preview_secs)
                                            } else {
                                                self.elapsed
                                            };
                                            ui.label(
                                                RichText::new(Self::format_duration(shown_elapsed))
                                                    .font(FontId::monospace(25.0))
                                                    .strong()
                                                    .color(palette.lcd_time),
                                            );
                                            let total_str = match self.total_duration {
                                                Some(d) => {
                                                    format!("/ {}", Self::format_duration(d))
                                                }
                                                None => "/ --:--".to_string(),
                                            };
                                            ui.label(
                                                RichText::new(total_str)
                                                    .font(FontId::monospace(13.0))
                                                    .color(palette.lcd_sub),
                                            );
                                        });

                                        ui.add_space(12.0);

                                        ui.vertical(|ui| {
                                            let status_text = match self.status {
                                                PlaybackStatus::Playing => "▶ PLAYING",
                                                PlaybackStatus::Paused => "⏸ PAUSED",
                                                PlaybackStatus::Stopped => "⏹ STOPPED",
                                            };
                                            ui.label(
                                                RichText::new(status_text)
                                                    .font(FontId::proportional(11.0))
                                                    .color(palette.lcd_sub),
                                            );

                                            let active_track = self
                                                .current_index
                                                .and_then(|idx| self.playlist.get(idx));

                                            let main_title = active_track
                                                .and_then(|t| t.title.as_deref())
                                                .unwrap_or(&self.status_message);

                                            ui.label(
                                                RichText::new(main_title)
                                                    .font(FontId::proportional(15.0))
                                                    .strong()
                                                    .color(palette.lcd_title),
                                            );

                                            if self.is_radio_mode {
                                                if let Some(now_playing) = &self.stream_now_playing
                                                {
                                                    ui.label(
                                                        RichText::new(now_playing)
                                                            .font(FontId::proportional(12.5))
                                                            .color(palette.lcd_sub),
                                                    );
                                                }
                                            } else if let Some(track) = active_track {
                                                let sub_info = match (&track.artist, &track.album) {
                                                    (Some(a), Some(al)) => {
                                                        Some(format!("{} • {}", a, al))
                                                    }
                                                    (Some(a), None) => Some(a.clone()),
                                                    (None, Some(al)) => {
                                                        Some(format!("Album: {}", al))
                                                    }
                                                    (None, None) => None,
                                                };

                                                if let Some(info) = sub_info {
                                                    ui.label(
                                                        RichText::new(info)
                                                            .font(FontId::proportional(12.5))
                                                            .color(palette.lcd_sub),
                                                    );
                                                }
                                            }
                                        });
                                    });
                                });

                            ui.add_space(col_gap);

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = btn_gap;
                                let sq_size = Vec2::new(btn_size, btn_size);

                                let shuffle_tooltip = if self.config.shuffle {
                                    "Shuffle: ON"
                                } else {
                                    "Shuffle: Off"
                                };

                                if Self::shaxamp_icon_button(
                                    ui,
                                    &palette,
                                    sq_size,
                                    "🔀",
                                    self.config.shuffle,
                                    shuffle_tooltip,
                                )
                                .clicked()
                                {
                                    self.config.shuffle = !self.config.shuffle;
                                    self.config.save();
                                }

                                let repeat_active = self.config.repeat_mode != RepeatMode::Off;
                                let repeat_symbol = match self.config.repeat_mode {
                                    RepeatMode::One => "🔁1",
                                    _ => "🔁",
                                };

                                if Self::shaxamp_icon_button(
                                    ui,
                                    &palette,
                                    sq_size,
                                    repeat_symbol,
                                    repeat_active,
                                    self.config.repeat_mode.label(),
                                )
                                .clicked()
                                {
                                    self.config.repeat_mode = self.config.repeat_mode.next();
                                    self.config.save();
                                }
                            });
                        });

                        ui.add_space(8.0);
                        // Seekbar
                        let max_secs = self
                            .total_duration
                            .map(|d| d.as_secs_f32().max(1.0))
                            .unwrap_or(100.0);

                        if !self.is_seeking {
                            self.seek_preview_secs = if self.total_duration.is_some() {
                                self.elapsed.as_secs_f32().min(max_secs)
                            } else {
                                0.0
                            };
                        }

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Seek:")
                                    .font(FontId::proportional(14.0))
                                    .color(palette.btn_text),
                            );
                            ui.spacing_mut().slider_width = (ui.available_width() - 18.0).max(80.0);
                            let seek_slider =
                                egui::Slider::new(&mut self.seek_preview_secs, 0.0..=max_secs)
                                    .show_value(false);

                            let seek_res = ui.add_enabled(
                                self.current_index.is_some() && self.total_duration.is_some(),
                                seek_slider,
                            );

                            if seek_res.dragged() {
                                self.is_seeking = true;
                            }
                            if seek_res.drag_stopped()
                                || (seek_res.clicked() && !seek_res.dragged())
                            {
                                self.is_seeking = false;
                                let target = Duration::from_secs_f32(self.seek_preview_secs);
                                self.elapsed = target;
                                let _ = self.audio.cmd_tx.send(AudioCommand::Seek(target));
                            }
                        });

                        ui.add_space(6.0);

                        // Volume Slider
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("🔊 Volume:")
                                    .font(FontId::proportional(15.0))
                                    .color(palette.btn_text),
                            );
                            let slider = egui::Slider::new(&mut self.volume, 0.0..=1.0)
                                .show_value(false)
                                .min_decimals(0);
                            let vol_res = ui.add(slider);
                            if vol_res.changed() {
                                let _ =
                                    self.audio.cmd_tx.send(AudioCommand::SetVolume(self.volume));
                            }
                            if vol_res.drag_stopped() || (vol_res.clicked() && !vol_res.dragged()) {
                                self.config.volume = self.volume;
                                self.config.save();
                            }
                            ui.label(
                                RichText::new(format!("{:.0}%", self.volume * 100.0))
                                    .font(FontId::monospace(14.0))
                                    .color(palette.btn_text),
                            );
                        });

                        ui.add_space(8.0);

                        // Centered Action Buttons
                        let open_w = 72.0_f32;
                        let transport_w = 60.0_f32;
                        let btn_h = 34.0_f32;
                        let open_gap = 12.0_f32;
                        let transport_gap = 4.0_f32;
                        let total_row_w =
                            open_w + open_gap + (transport_w * 5.0) + (transport_gap * 4.0);
                        let left_pad = ((ui.available_width() - total_row_w) * 0.5).max(0.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(left_pad);

                            let font = FontId::proportional(13.5);

                            let open_btn = egui::Button::new(
                                RichText::new("📂 Open").font(font.clone()).strong(),
                            )
                            .min_size(Vec2::new(open_w, btn_h));
                            if ui
                                .add(open_btn)
                                .on_hover_text("Open Music Folder")
                                .clicked()
                            {
                                self.open_folder_dialog();
                            }

                            ui.add_space(open_gap);

                            let transport_size = Vec2::new(transport_w, btn_h);

                            let prev_btn =
                                egui::Button::new(RichText::new("⏮ Prev").font(font.clone()))
                                    .min_size(transport_size);
                            if ui.add(prev_btn).clicked() {
                                self.play_prev();
                            }

                            ui.add_space(transport_gap);

                            let play_btn =
                                egui::Button::new(RichText::new("▶ Play").font(font.clone()))
                                    .min_size(transport_size);
                            if ui.add(play_btn).clicked() {
                                if self.status == PlaybackStatus::Paused {
                                    let _ = self.audio.cmd_tx.send(AudioCommand::Resume);
                                } else if self.show_radio {
                                    let idx = self.current_station_index.unwrap_or(0);
                                    self.play_station(idx);
                                } else if let Some(idx) = self.current_index {
                                    self.play_track(idx);
                                } else if !self.playlist.is_empty() {
                                    self.play_track(0);
                                }
                            }

                            ui.add_space(transport_gap);

                            let pause_btn =
                                egui::Button::new(RichText::new("⏸ Pause").font(font.clone()))
                                    .min_size(transport_size);
                            if ui.add(pause_btn).clicked() {
                                if self.status == PlaybackStatus::Playing {
                                    let _ = self.audio.cmd_tx.send(AudioCommand::Pause);
                                } else if self.status == PlaybackStatus::Paused {
                                    let _ = self.audio.cmd_tx.send(AudioCommand::Resume);
                                }
                            }

                            ui.add_space(transport_gap);

                            let stop_btn =
                                egui::Button::new(RichText::new("⏹ Stop").font(font.clone()))
                                    .min_size(transport_size);
                            if ui.add(stop_btn).clicked() {
                                let _ = self.audio.cmd_tx.send(AudioCommand::Stop);
                            }

                            ui.add_space(transport_gap);

                            let next_btn = egui::Button::new(RichText::new("⏭ Next").font(font))
                                .min_size(transport_size);
                            if ui.add(next_btn).clicked() {
                                self.play_next();
                            }
                        });

                        ui.add_space(8.0);

                        // Full-Width Rectangular Audio Visualizer
                        self.draw_visualizer(ui, ctx, &palette);
                    });

                if palette.is_metallic {
                    let mut shapes = Vec::new();
                    paint_glossy_metal_to_shapes(
                        &mut shapes,
                        deck_res.response.rect,
                        CornerRadius::same(4),
                        palette.deck_bg,
                        48,
                    );
                    ui.painter().set(deck_bg_idx, egui::Shape::Vec(shapes));
                }

                ui.add_space(6.0);

                // === 2. DOCKED PLAYLIST ===
                let playlist_bg_idx = ui.painter().add(egui::Shape::Noop);
                let playlist_res = egui::Frame::NONE
                    .fill(if palette.is_metallic {
                        Color32::TRANSPARENT
                    } else {
                        palette.playlist_bg
                    })
                    .stroke(if palette.is_metallic {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.5_f32, palette.border)
                    })
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let title = if self.show_radio {
                                format!("WEB RADIO ({} stations)", self.radio_stations.len())
                            } else {
                                format!("PLAYLIST ({} tracks)", self.playlist.len())
                            };
                            ui.label(
                                RichText::new(title)
                                    .font(FontId::proportional(13.0))
                                    .strong()
                                    .color(palette.accent_title),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let small_btn = Vec2::new(88.0, 28.0);
                                    let small_font = FontId::proportional(13.0);

                                    let mode_label = if self.show_radio {
                                        "🎵 Playlist"
                                    } else {
                                        "📻 Radio"
                                    };
                                    let mode_btn = egui::Button::new(
                                        RichText::new(mode_label).font(small_font.clone()).strong(),
                                    )
                                    .min_size(small_btn);
                                    if ui.add(mode_btn).clicked() {
                                        self.show_radio = !self.show_radio;
                                    }

                                    ui.add_space(10.0);

                                    if self.show_radio {
                                        let load_rad = egui::Button::new(
                                            RichText::new("📂 Load PLS").font(small_font),
                                        )
                                        .min_size(small_btn);
                                        if ui.add(load_rad).clicked() {
                                            self.open_radio_list_dialog();
                                        }
                                    } else {
                                        let save_btn = egui::Button::new(
                                            RichText::new("💾 Save List").font(small_font.clone()),
                                        )
                                        .min_size(small_btn);
                                        if ui.add(save_btn).clicked() {
                                            self.save_m3u_dialog();
                                        }

                                        let load_btn = egui::Button::new(
                                            RichText::new("📂 Load List").font(small_font),
                                        )
                                        .min_size(small_btn);
                                        if ui.add(load_btn).clicked() {
                                            self.open_m3u_dialog();
                                        }
                                    }
                                },
                            );
                        });

                        ui.separator();

                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if self.show_radio {
                                    if self.radio_stations.is_empty() {
                                        ui.add_space(20.0);
                                        ui.centered_and_justified(|ui| {
                                            ui.label(
                                                RichText::new(
                                                    "No radio stations loaded.\nClick \"📂 Load PLS\" above.",
                                                )
                                                .font(FontId::proportional(15.0))
                                                .color(palette.playlist_text),
                                            );
                                        });
                                    } else {
                                        let mut clicked_station = None;
                                        for (idx, station) in self.radio_stations.iter().enumerate()
                                        {
                                            let is_selected = self.is_radio_mode
                                                && self.current_station_index == Some(idx);
                                            let text_color = if is_selected {
                                                palette.playlist_active
                                            } else {
                                                palette.playlist_text
                                            };
                                            let prefix = if is_selected { "▶ " } else { "" };
                                            let label_text =
                                                format!("{}{}. {}", prefix, idx + 1, station.name);
                                            let label = RichText::new(label_text)
                                                .font(FontId::proportional(15.0))
                                                .color(text_color);
                                            if ui
                                                .add(egui::SelectableLabel::new(is_selected, label))
                                                .clicked()
                                            {
                                                clicked_station = Some(idx);
                                            }
                                        }
                                        if let Some(idx) = clicked_station {
                                            self.play_station(idx);
                                        }
                                    }
                                } else if self.playlist.is_empty() {
                                    ui.add_space(20.0);
                                    ui.centered_and_justified(|ui| {
                                        let hint = "Click 📂 Open above\n or load an .m3u / .m3u8 playlist.";
                                        ui.label(
                                            RichText::new(hint)
                                                .font(FontId::proportional(15.0))
                                                .color(palette.playlist_text),
                                        );
                                    });
                                } else {
                                    let mut clicked_index = None;
                                    for (idx, track) in self.playlist.iter().enumerate() {
                                        let is_selected =
                                            !self.is_radio_mode && self.current_index == Some(idx);
                                        let text_color = if is_selected {
                                            palette.playlist_active
                                        } else {
                                            palette.playlist_text
                                        };
                                        let prefix = if is_selected { "▶ " } else { "" };
                                        let label_text = format!(
                                            "{}{}. {}",
                                            prefix,
                                            idx + 1,
                                            track.display_name
                                        );
                                        let label = RichText::new(label_text)
                                            .font(FontId::proportional(15.0))
                                            .color(text_color);
                                        if ui
                                            .add(egui::SelectableLabel::new(is_selected, label))
                                            .clicked()
                                        {
                                            clicked_index = Some(idx);
                                        }
                                    }
                                    if let Some(idx) = clicked_index {
                                        self.play_track(idx);
                                    }
                                }
                            });
                    });

                if palette.is_metallic {
                    let mut shapes = Vec::new();
                    paint_glossy_metal_to_shapes(
                        &mut shapes,
                        playlist_res.response.rect,
                        CornerRadius::same(4),
                        palette.playlist_bg,
                        36,
                    );
                    ui.painter().set(playlist_bg_idx, egui::Shape::Vec(shapes));
                }
            });
    }
}
