![ShaxAmp Media Player](shaxamp%20designs.png)

# ShaxAmp

**ShaxAmp** is a lightweight, retro-inspired desktop MP3 and Web Radio player written in **Rust** using **egui / eframe** and **rodio**.

## Features

- **MP3 Playback & Playlists**
  - Recursive folder scanning with ID3 tag extraction (`Title`, `Artist`, `Album`)
  - Accurate duration estimation and smooth seeking
  - Load and save `.m3u` / `.m3u8` playlists
  - Shuffle and Repeat modes (`Off`, `All`, `One`)
- **Built-in Web Radio Streaming**
  - Preloaded with 20 curated stations (Ambient, Electronic, Lounge, Classic Pop, Soul & R&B) via `radio_stations.pls`
  - Live ICY metadata parsing (`Now Playing` stream titles on the LCD)
  - Support for loading custom `.pls` and `.m3u` radio lists
- **Real-Time Audio Visualizer**
  - Clickable LCD visualizer switching between **24-band FFT Spectrum Analyzer** (with peak hold), **Oscilloscope**, and **Off**
- **Switchable UI Themes**
  - Click the **`SHAXAMP`** title label to cycle through **Classic**, **Metallic** (brushed steel look with rainbow visualizer), and **DarkBlue**
  - Persistent settings stored in `~/.config/shaxamp/settings.json`

## Requirements

- **Rust** (Edition 2024 / `rustc` 1.85 or newer)
- On **Linux**, standard audio and windowing development libraries are required (e.g., `libasound2-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libxkbcommon-dev`, `libgtk-3-dev`).

## Build & Run

```bash
git clone https://github.com/dfkconsult/shaxamp.git
cd shaxamp
cargo run --release
```

## License

This project is licensed under the **MIT License** – see the [LICENSE](LICENSE) file for details.
