use rodio::{Decoder, OutputStream, Sink, Source};
use rustfft::{FftPlanner, num_complex::Complex};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const NUM_BANDS: usize = 24;
pub const WAVEFORM_POINTS: usize = 96;
const FFT_SIZE: usize = 1024;

#[derive(Clone, Debug)]
pub struct VisualizerData {
    pub spectrum: [f32; NUM_BANDS],
    pub waveform: [f32; WAVEFORM_POINTS],
}

impl Default for VisualizerData {
    fn default() -> Self {
        Self {
            spectrum: [0.0; NUM_BANDS],
            waveform: [0.0; WAVEFORM_POINTS],
        }
    }
}

struct SampleBuffer {
    ring: VecDeque<f32>,
    sample_rate: u32,
}

impl SampleBuffer {
    fn new() -> Self {
        Self {
            ring: VecDeque::with_capacity(FFT_SIZE * 2),
            sample_rate: 44100,
        }
    }

    fn push(&mut self, sample: f32, sample_rate: u32) {
        self.sample_rate = sample_rate;
        if self.ring.len() >= FFT_SIZE {
            self.ring.pop_front();
        }
        self.ring.push_back(sample);
    }
}

struct VisualizerTap<I> {
    input: I,
    buffer: Arc<Mutex<SampleBuffer>>,
    channels: u16,
    sample_rate: u32,
    channel_idx: u16,
    mono_accum: f32,
}

impl<I> VisualizerTap<I>
where
    I: Source<Item = f32>,
{
    fn new(input: I, buffer: Arc<Mutex<SampleBuffer>>) -> Self {
        let channels = input.channels().max(1);
        let sample_rate = input.sample_rate().max(8000);
        Self {
            input,
            buffer,
            channels,
            sample_rate,
            channel_idx: 0,
            mono_accum: 0.0,
        }
    }
}

impl<I> Iterator for VisualizerTap<I>
where
    I: Source<Item = f32>,
{
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.input.next()?;
        self.mono_accum += sample;
        self.channel_idx += 1;

        if self.channel_idx >= self.channels {
            let mono = self.mono_accum / (self.channels as f32);
            self.mono_accum = 0.0;
            self.channel_idx = 0;

            if let Ok(mut buf) = self.buffer.try_lock() {
                buf.push(mono, self.sample_rate);
            }
        }
        Some(sample)
    }
}

impl<I> Source for VisualizerTap<I>
where
    I: Source<Item = f32>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.input.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.input.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.input.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }
}

struct IcyStreamReader {
    inner: Box<dyn Read + Send + Sync>,
    metaint: Option<usize>,
    bytes_until_meta: usize,
    event_tx: Sender<AudioEvent>,
    track_gen: u64,
    // Small initial buffer to satisfy rodio/minimp3 header probing seeks
    probe_buf: Vec<u8>,
    probe_pos: usize,
    probing_done: bool,
}

impl IcyStreamReader {
    fn new(
        inner: Box<dyn Read + Send + Sync>,
        metaint: Option<usize>,
        event_tx: Sender<AudioEvent>,
        track_gen: u64,
    ) -> Self {
        Self {
            inner,
            metaint,
            bytes_until_meta: metaint.unwrap_or(0),
            event_tx,
            track_gen,
            probe_buf: Vec::with_capacity(32 * 1024),
            probe_pos: 0,
            probing_done: false,
        }
    }

    fn read_icy_metadata(&mut self) -> io::Result<()> {
        let mut len_byte = [0u8; 1];
        self.inner.read_exact(&mut len_byte)?;
        let meta_len = (len_byte[0] as usize) * 16;
        if meta_len > 0 {
            let mut meta_buf = vec![0u8; meta_len];
            self.inner.read_exact(&mut meta_buf)?;
            let raw = String::from_utf8_lossy(&meta_buf);
            if let Some(start) = raw.find("StreamTitle='") {
                let rest = &raw[start + 13..];
                if let Some(end) = rest.find("';") {
                    let title = rest[..end].trim().to_string();
                    if !title.is_empty() {
                        let _ = self
                            .event_tx
                            .send(AudioEvent::StreamTitle(self.track_gen, title));
                    }
                }
            }
        }
        Ok(())
    }

    fn read_raw_audio(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(interval) = self.metaint else {
            return self.inner.read(buf);
        };
        if interval == 0 {
            return self.inner.read(buf);
        }
        if self.bytes_until_meta == 0 {
            self.read_icy_metadata()?;
            self.bytes_until_meta = interval;
        }
        let max_read = buf.len().min(self.bytes_until_meta);
        let n = self.inner.read(&mut buf[..max_read])?;
        self.bytes_until_meta = self.bytes_until_meta.saturating_sub(n);
        Ok(n)
    }
}

impl Read for IcyStreamReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.probing_done && self.probe_pos < self.probe_buf.len() {
            let avail = &self.probe_buf[self.probe_pos..];
            let n = buf.len().min(avail.len());
            buf[..n].copy_from_slice(&avail[..n]);
            self.probe_pos += n;
            return Ok(n);
        }

        let n = self.read_raw_audio(buf)?;
        if !self.probing_done {
            if self.probe_buf.len() + n <= 64 * 1024 {
                self.probe_buf.extend_from_slice(&buf[..n]);
                self.probe_pos += n;
            } else {
                self.probing_done = true;
                self.probe_buf.clear();
                self.probe_buf.shrink_to_fit();
            }
        }
        Ok(n)
    }
}

impl Seek for IcyStreamReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if !self.probing_done {
            let new_pos = match pos {
                SeekFrom::Start(offset) => offset as usize,
                SeekFrom::Current(delta) => (self.probe_pos as i64 + delta).max(0) as usize,
                SeekFrom::End(_) => {
                    return Err(io::Error::new(io::ErrorKind::Unsupported, "Live stream"));
                }
            };
            if new_pos <= self.probe_buf.len() {
                self.probe_pos = new_pos;
                return Ok(new_pos as u64);
            }
        }
        match pos {
            SeekFrom::Current(0) => Ok(self.probe_pos as u64),
            _ => Err(io::Error::new(io::ErrorKind::Unsupported, "Live stream")),
        }
    }
}

#[derive(Debug)]
pub enum AudioCommand {
    PlayFile(PathBuf, u64),
    PlayStream(String, u64),
    Seek(Duration),
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackStatus {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug)]
pub enum AudioEvent {
    StatusChanged(PlaybackStatus),
    Elapsed(Duration),
    TotalDuration(u64, Option<Duration>),
    StreamTitle(u64, String),
    TrackFinished,
    Error(String),
}

pub struct AudioEngine {
    pub cmd_tx: Sender<AudioCommand>,
    pub event_rx: Receiver<AudioEvent>,
    pub vis_data: Arc<Mutex<VisualizerData>>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        let (event_tx, event_rx) = mpsc::channel::<AudioEvent>();
        let sample_buf = Arc::new(Mutex::new(SampleBuffer::new()));
        let vis_data = Arc::new(Mutex::new(VisualizerData::default()));

        let analysis_buf = Arc::clone(&sample_buf);
        let analysis_vis = Arc::clone(&vis_data);
        thread::spawn(move || {
            let mut planner = FftPlanner::<f32>::new();
            let fft = planner.plan_fft_forward(FFT_SIZE);
            let hann: Vec<f32> = (0..FFT_SIZE)
                .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE as f32 - 1.0)).cos()))
                .collect();

            let mut fft_input = vec![Complex::new(0.0, 0.0); FFT_SIZE];
            let mut raw_samples = vec![0.0_f32; FFT_SIZE];

            loop {
                thread::sleep(Duration::from_millis(16));

                let (has_enough, sample_rate) = {
                    if let Ok(buf) = analysis_buf.lock() {
                        if buf.ring.len() >= FFT_SIZE {
                            for (dst, &src) in raw_samples.iter_mut().zip(buf.ring.iter()) {
                                *dst = src;
                            }
                            (true, buf.sample_rate)
                        } else {
                            (false, buf.sample_rate)
                        }
                    } else {
                        (false, 44100)
                    }
                };

                if !has_enough {
                    continue;
                }

                let mut waveform = [0.0_f32; WAVEFORM_POINTS];
                let step = FFT_SIZE / WAVEFORM_POINTS;
                for (i, w) in waveform.iter_mut().enumerate() {
                    let idx = (i * step).min(FFT_SIZE - 1);
                    *w = raw_samples[idx].clamp(-1.0, 1.0);
                }

                for i in 0..FFT_SIZE {
                    fft_input[i] = Complex::new(raw_samples[i] * hann[i], 0.0);
                }
                fft.process(&mut fft_input);

                let nyquist = (sample_rate as f32) * 0.5;
                let min_freq = 55.0_f32;
                let max_freq = 16_000.0_f32.min(nyquist);
                let mut spectrum = [0.0_f32; NUM_BANDS];

                for (b, band_val) in spectrum.iter_mut().enumerate() {
                    let t0 = b as f32 / NUM_BANDS as f32;
                    let t1 = (b + 1) as f32 / NUM_BANDS as f32;
                    let f_start = min_freq * (max_freq / min_freq).powf(t0);
                    let f_end = min_freq * (max_freq / min_freq).powf(t1);

                    let bin_start = ((f_start / nyquist) * (FFT_SIZE as f32 * 0.5))
                        .floor()
                        .max(1.0) as usize;
                    let bin_end = ((f_end / nyquist) * (FFT_SIZE as f32 * 0.5))
                        .ceil()
                        .max((bin_start + 1) as f32)
                        .min((FFT_SIZE / 2) as f32) as usize;

                    let mut sum_sq = 0.0_f32;
                    let mut count = 0usize;
                    for bin in bin_start..bin_end {
                        let mag = fft_input[bin].norm() / (FFT_SIZE as f32 * 0.25);
                        sum_sq += mag * mag;
                        count += 1;
                    }

                    let rms = if count > 0 {
                        (sum_sq / count as f32).sqrt()
                    } else {
                        0.0
                    };

                    let tilt = 1.0 + (b as f32 / NUM_BANDS as f32) * 1.4;
                    let db = 20.0 * (rms * tilt + 1e-6).log10();
                    *band_val = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
                }

                if let Ok(mut out) = analysis_vis.lock() {
                    out.spectrum = spectrum;
                    out.waveform = waveform;
                }
            }
        });
        let audio_buf = Arc::clone(&sample_buf);
        let audio_vis = Arc::clone(&vis_data);

        thread::spawn(move || {
            let (_stream, stream_handle) = match OutputStream::try_default() {
                Ok(out) => out,
                Err(e) => {
                    let _ = event_tx.send(AudioEvent::Error(format!("Audio device error: {e}")));
                    return;
                }
            };

            let mut sink: Option<Sink> = None;
            let mut current_path: Option<PathBuf> = None;
            let mut is_stream = false;
            let mut status = PlaybackStatus::Stopped;
            let mut elapsed = Duration::ZERO;
            let mut last_tick = Instant::now();
            let mut volume: f32 = 0.8;

            loop {
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        AudioCommand::PlayFile(path, track_gen) => {
                            if let Some(old_sink) = sink.take() {
                                old_sink.stop();
                            }
                            is_stream = false;

                            match start_playback(
                                &stream_handle,
                                &path,
                                Duration::ZERO,
                                volume,
                                Arc::clone(&audio_buf),
                            ) {
                                Ok(new_sink) => {
                                    sink = Some(new_sink);
                                    current_path = Some(path.clone());
                                    status = PlaybackStatus::Playing;
                                    elapsed = Duration::ZERO;
                                    last_tick = Instant::now();

                                    let dur_tx = event_tx.clone();
                                    thread::spawn(move || {
                                        let dur = estimate_mp3_duration(&path);
                                        let _ =
                                            dur_tx.send(AudioEvent::TotalDuration(track_gen, dur));
                                    });

                                    let _ =
                                        event_tx.send(AudioEvent::StatusChanged(status.clone()));
                                    let _ = event_tx.send(AudioEvent::Elapsed(elapsed));
                                }
                                Err(err) => {
                                    let _ = event_tx.send(AudioEvent::Error(err));
                                }
                            }
                        }
                        AudioCommand::PlayStream(url, track_gen) => {
                            if let Some(old_sink) = sink.take() {
                                old_sink.stop();
                            }
                            current_path = None;
                            is_stream = true;

                            match start_stream_playback(
                                &stream_handle,
                                &url,
                                volume,
                                Arc::clone(&audio_buf),
                                event_tx.clone(),
                                track_gen,
                            ) {
                                Ok(new_sink) => {
                                    sink = Some(new_sink);
                                    status = PlaybackStatus::Playing;
                                    elapsed = Duration::ZERO;
                                    last_tick = Instant::now();
                                    let _ =
                                        event_tx.send(AudioEvent::StatusChanged(status.clone()));
                                    let _ = event_tx.send(AudioEvent::Elapsed(elapsed));
                                }
                                Err(err) => {
                                    status = PlaybackStatus::Stopped;
                                    let _ =
                                        event_tx.send(AudioEvent::StatusChanged(status.clone()));
                                    let _ = event_tx.send(AudioEvent::Error(err));
                                }
                            }
                        }
                        AudioCommand::Seek(target_pos) => {
                            if is_stream {
                                continue;
                            }
                            if let Some(path) = &current_path {
                                let was_paused = status == PlaybackStatus::Paused;
                                if let Some(old_sink) = sink.take() {
                                    old_sink.stop();
                                }

                                match start_playback(
                                    &stream_handle,
                                    path,
                                    target_pos,
                                    volume,
                                    Arc::clone(&audio_buf),
                                ) {
                                    Ok(new_sink) => {
                                        if was_paused {
                                            new_sink.pause();
                                            status = PlaybackStatus::Paused;
                                        } else {
                                            status = PlaybackStatus::Playing;
                                        }
                                        sink = Some(new_sink);
                                        elapsed = target_pos;
                                        last_tick = Instant::now();
                                        let _ = event_tx.send(AudioEvent::Elapsed(elapsed));
                                        let _ = event_tx
                                            .send(AudioEvent::StatusChanged(status.clone()));
                                    }
                                    Err(err) => {
                                        let _ = event_tx.send(AudioEvent::Error(err));
                                    }
                                }
                            }
                        }
                        AudioCommand::Pause => {
                            if let Some(s) = &sink {
                                s.pause();
                                status = PlaybackStatus::Paused;
                                let _ = event_tx.send(AudioEvent::StatusChanged(status.clone()));
                            }
                        }
                        AudioCommand::Resume => {
                            if let Some(s) = &sink {
                                s.play();
                                status = PlaybackStatus::Playing;
                                last_tick = Instant::now();
                                let _ = event_tx.send(AudioEvent::StatusChanged(status.clone()));
                            }
                        }
                        AudioCommand::Stop => {
                            if let Some(old_sink) = sink.take() {
                                old_sink.stop();
                            }
                            is_stream = false;
                            status = PlaybackStatus::Stopped;
                            elapsed = Duration::ZERO;
                            if let Ok(mut buf) = audio_buf.lock() {
                                buf.ring.clear();
                            }
                            if let Ok(mut vis) = audio_vis.lock() {
                                *vis = VisualizerData::default();
                            }
                            let _ = event_tx.send(AudioEvent::StatusChanged(status.clone()));
                            let _ = event_tx.send(AudioEvent::Elapsed(elapsed));
                        }
                        AudioCommand::SetVolume(vol) => {
                            volume = vol.clamp(0.0, 1.0);
                            if let Some(s) = &sink {
                                s.set_volume(volume);
                            }
                        }
                    }
                }

                if status == PlaybackStatus::Playing {
                    let now = Instant::now();
                    elapsed += now.duration_since(last_tick);
                    last_tick = now;
                    let _ = event_tx.send(AudioEvent::Elapsed(elapsed));

                    if let Some(s) = &sink {
                        if s.empty() {
                            status = PlaybackStatus::Stopped;
                            sink = None;
                            let _ = event_tx.send(AudioEvent::StatusChanged(status.clone()));
                            if !is_stream {
                                let _ = event_tx.send(AudioEvent::TrackFinished);
                            }
                        }
                    }
                } else {
                    last_tick = Instant::now();
                }

                thread::sleep(Duration::from_millis(50));
            }
        });

        Self {
            cmd_tx,
            event_rx,
            vis_data,
        }
    }
}

fn start_stream_playback(
    stream_handle: &rodio::OutputStreamHandle,
    url: &str,
    volume: f32,
    sample_buf: Arc<Mutex<SampleBuffer>>,
    event_tx: Sender<AudioEvent>,
    track_gen: u64,
) -> Result<Sink, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .build();

    let resp = agent
        .get(url)
        .set("User-Agent", "ShaxAmp/0.1")
        .set("Icy-MetaData", "1")
        .call()
        .map_err(|e| format!("Stream connection failed: {e}"))?;

    let metaint = resp
        .header("icy-metaint")
        .and_then(|v| v.trim().parse::<usize>().ok());

    let icy_reader = IcyStreamReader::new(resp.into_reader(), metaint, event_tx, track_gen);
    let source = Decoder::new(BufReader::new(icy_reader))
        .map_err(|e| format!("Stream decode error: {e}"))?;

    let new_sink = Sink::try_new(stream_handle).map_err(|e| format!("Audio sink error: {e}"))?;
    new_sink.set_volume(volume);

    let tapped = VisualizerTap::new(source.convert_samples::<f32>(), sample_buf);
    new_sink.append(tapped);
    Ok(new_sink)
}

fn start_playback(
    stream_handle: &rodio::OutputStreamHandle,
    path: &Path,
    start_offset: Duration,
    volume: f32,
    sample_buf: Arc<Mutex<SampleBuffer>>,
) -> Result<Sink, String> {
    let file = File::open(path).map_err(|e| format!("File not found: {e}"))?;
    let source =
        Decoder::new(BufReader::new(file)).map_err(|e| format!("Unreadable MP3 format: {e}"))?;

    let new_sink = Sink::try_new(stream_handle).map_err(|e| format!("Audio sink error: {e}"))?;
    new_sink.set_volume(volume);

    let float_source = source.convert_samples::<f32>();
    if start_offset > Duration::ZERO {
        let tapped = VisualizerTap::new(float_source.skip_duration(start_offset), sample_buf);
        new_sink.append(tapped);
    } else {
        let tapped = VisualizerTap::new(float_source, sample_buf);
        new_sink.append(tapped);
    }

    Ok(new_sink)
}

fn estimate_mp3_duration(path: &Path) -> Option<Duration> {
    let file_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let min_plausible_secs = file_len / 40_000;

    if let Ok(duration) = mp3_duration::from_path(path) {
        if !duration.is_zero() && duration.as_secs() >= min_plausible_secs {
            return Some(duration);
        }
    }

    get_duration_via_minimp3(path).ok()
}

fn get_duration_via_minimp3(path: &Path) -> Result<Duration, Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let mut decoder = minimp3::Decoder::new(BufReader::new(file));
    let mut total_seconds = 0.0_f64;

    loop {
        match decoder.next_frame() {
            Ok(frame) => {
                let samples_per_channel = frame.data.len() / frame.channels;
                total_seconds += (samples_per_channel as f64) / (frame.sample_rate as f64);
            }
            Err(minimp3::Error::Eof) => break,
            Err(_) => break,
        }
    }

    if total_seconds > 0.0 {
        Ok(Duration::from_secs_f64(total_seconds))
    } else {
        Err("No valid MP3 frames found".into())
    }
}
