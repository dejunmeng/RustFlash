//! Clean-room, std-only CPU model of the `flash.media` classes
//! (`Sound`, `SoundChannel`, `SoundTransform`, `SoundMixer`,
//! `Camera`, `Microphone`, `Video`, `StageVideo`) for later
//! AVM2 integration.
//!
//! Integration hooks for `src/avm2.rs`:
//! * Register these types in the AVM2 class table and bind the
//!   native getters/setters to the fields below (all public).
//! * `Sound::play` / `Sound::load` return `Result<_, MediaError>`
//!   with Flash error numbers (#2037 incorrect sequence,
//!   #2146 networking disabled, #2007 null parameter, #2008
//!   invalid value) so the VM can surface them as
//!   `ArgumentError`/`SecurityError`.
//! * Hosts supply audio bytes through [`MediaBackend`]; the
//!   model is synchronous (no audio thread), so playback
//!   position is advanced explicitly via
//!   `SoundChannel::advance` / `SoundMixer::tick`.
//! * `SoundMixer::compute_spectrum` produces deterministic
//!   pseudo-spectrum data from the currently playing channels
//!   (no FFT in the CPU model).
//!
//! Defaults follow Ruffle/Flash: `SoundTransform` volume 1 /
//! pan 0, `SoundMixer.bufferTime` 500 ms, `Video` 320x240,
//! `Sound.play` loops at least once, position is in
//! milliseconds at 44.1 kHz.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_media.rs`.

use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaError {
    /// Error #2004: invalid parameter.
    InvalidParameter(String),
    /// Error #2005: wrong parameter type.
    WrongType {
        parameter: String,
        expected: String,
    },
    /// Error #2007: parameter must be non-null.
    NullParameter(String),
    /// Error #2008: parameter must be one of the accepted values.
    InvalidValue(String),
    /// Error #2037: functions called in incorrect sequence.
    IncorrectSequence,
    /// Error #2146: networking is disabled.
    NetworkingDisabled(String),
    /// Error #2014: feature is not available at this time.
    NotAvailable,
    /// Error #2030: end of file was encountered.
    EndOfFile,
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaError::InvalidParameter(detail) => {
                write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
            }
            MediaError::WrongType { parameter, expected } => {
                write!(
                    f,
                    "Error #2005: Parameter {parameter} is of the incorrect type. Should be type {expected}."
                )
            }
            MediaError::NullParameter(parameter) => {
                write!(f, "Error #2007: Parameter {parameter} must be non-null.")
            }
            MediaError::InvalidValue(parameter) => {
                write!(f, "Error #2008: Parameter {parameter} must be one of the accepted values.")
            }
            MediaError::IncorrectSequence => {
                write!(f, "Error #2037: Functions called in incorrect sequence, or earlier call was unsuccessful.")
            }
            MediaError::NetworkingDisabled(method) => {
                write!(
                    f,
                    "Error #2146: Security sandbox violation: {method} cannot be used because networking is disabled."
                )
            }
            MediaError::NotAvailable => write!(f, "Error #2014: Feature is not available at this time."),
            MediaError::EndOfFile => write!(f, "Error #2030: End of file was encountered."),
        }
    }
}

impl std::error::Error for MediaError {}

fn invalid(detail: impl Into<String>) -> MediaError {
    MediaError::InvalidParameter(detail.into())
}

pub fn clamp_volume(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

pub fn clamp_pan(value: f64) -> f64 {
    value.clamp(-1.0, 1.0)
}

pub fn clamp_gain(value: f64) -> f64 {
    value.clamp(0.0, 10.0)
}

// ---------------------------------------------------------------------------
// SoundTransform
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct SoundTransform {
    pub volume: f64,
    pub pan: f64,
    pub left_to_right: f64,
    pub right_to_left: f64,
}

impl Default for SoundTransform {
    fn default() -> SoundTransform {
        SoundTransform {
            volume: 1.0,
            pan: 0.0,
            left_to_right: 0.0,
            right_to_left: 0.0,
        }
    }
}

impl SoundTransform {
    pub fn new(volume: f64, pan: f64) -> SoundTransform {
        SoundTransform {
            volume: clamp_volume(volume),
            pan: clamp_pan(pan),
            left_to_right: 0.0,
            right_to_left: 0.0,
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.volume = clamp_volume(volume);
    }

    pub fn set_pan(&mut self, pan: f64) {
        self.pan = clamp_pan(pan);
    }

    pub fn set_left_to_right(&mut self, value: f64) {
        self.left_to_right = clamp_volume(value);
    }

    pub fn set_right_to_left(&mut self, value: f64) {
        self.right_to_left = clamp_volume(value);
    }
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct AudioFetchRequest {
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioFetchResponse {
    pub status: i32,
    pub data: Vec<u8>,
    pub sample_rate: u32,
    pub channels: u32,
    /// ID3 tags parsed by the host, if any.
    pub id3: Option<ID3Info>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaFetchErrorKind {
    NotFound,
    Security,
    Io,
    InvalidUrl,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaFetchError {
    pub kind: MediaFetchErrorKind,
    pub message: String,
    pub status: Option<i32>,
}

impl MediaFetchError {
    pub fn new(kind: MediaFetchErrorKind, message: impl Into<String>) -> MediaFetchError {
        MediaFetchError {
            kind,
            message: message.into(),
            status: None,
        }
    }
}

/// Host-supplied audio backend. Implementations return decoded
/// audio bytes (sample data is modelled as a duration, not
/// decoded PCM) or simulate failures.
pub trait MediaBackend {
    fn fetch_audio(&self, request: &AudioFetchRequest) -> Result<AudioFetchResponse, MediaFetchError>;
}

// ---------------------------------------------------------------------------
// ID3Info
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ID3Info {
    pub album: Option<String>,
    pub track: Option<String>,
    pub artist: Option<String>,
    pub song_name: Option<String>,
    pub comments: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
}

impl ID3Info {
    pub fn new() -> ID3Info {
        ID3Info::default()
    }
}

// ---------------------------------------------------------------------------
// Sound / SoundChannel
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundLoadingState {
    New,
    Loading,
    Loaded,
    Closed,
}

#[derive(Clone, Debug)]
pub struct SoundChannel {
    pub sound: Option<String>,
    pub position: f64,
    pub sound_transform: SoundTransform,
    pub start_position: f64,
    pub num_loops: u32,
    pub loops_played: u32,
    pub sample_rate: u32,
    pub total_samples: u32,
    pub stopped: bool,
}

impl SoundChannel {
    pub fn new(sound_name: &str, start_position: f64, num_loops: u32) -> SoundChannel {
        SoundChannel {
            sound: Some(sound_name.to_string()),
            position: start_position,
            sound_transform: SoundTransform::default(),
            start_position,
            num_loops: num_loops.max(1),
            loops_played: 0,
            sample_rate: 44100,
            total_samples: 0,
            stopped: false,
        }
    }

    pub fn set_sound_transform(&mut self, transform: SoundTransform) {
        self.sound_transform = transform;
    }

    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// Advance playback by `milliseconds`. Returns `true` while
    /// still playing; `false` once the final loop completes
    /// (or when already stopped).
    pub fn advance(&mut self, milliseconds: f64) -> bool {
        if self.stopped || self.total_samples == 0 {
            return false;
        }
        let duration_ms = self.total_samples as f64 * 1000.0 / self.sample_rate as f64;
        self.position += milliseconds;
        while self.position >= self.start_position + duration_ms && self.num_loops > 0 {
            self.loops_played += 1;
            if self.loops_played >= self.num_loops {
                self.stopped = true;
                return false;
            }
            self.position = self.start_position;
        }
        true
    }

    pub fn is_playing(&self) -> bool {
        !self.stopped
    }
}

pub struct Sound {
    pub url: Option<String>,
    pub loading_state: SoundLoadingState,
    pub bytes_loaded: u32,
    pub bytes_total: u32,
    pub is_buffering: bool,
    pub length: f64,
    pub id3: Option<ID3Info>,
    pub sample_rate: u32,
    pub total_samples: u32,
    pub networking_disabled: bool,
    backend: Option<Rc<dyn MediaBackend>>,
}

impl Default for Sound {
    fn default() -> Sound {
        Sound {
            url: None,
            loading_state: SoundLoadingState::New,
            bytes_loaded: 0,
            bytes_total: 0,
            is_buffering: false,
            length: 0.0,
            id3: None,
            sample_rate: 44100,
            total_samples: 0,
            networking_disabled: false,
            backend: None,
        }
    }
}

impl Sound {
    pub fn new() -> Sound {
        Sound::default()
    }

    pub fn with_backend(backend: Rc<dyn MediaBackend>) -> Sound {
        Sound {
            backend: Some(backend),
            ..Default::default()
        }
    }

    pub fn from_url(url: &str) -> Sound {
        Sound {
            url: Some(url.to_string()),
            ..Default::default()
        }
    }

    pub fn is_url_inaccessible(&self) -> bool {
        self.loading_state == SoundLoadingState::Closed
    }

    /// Load from a URL through the backend. Only valid from the
    /// `New` state (else #2037); `load(None)` is ignored.
    pub fn load(&mut self, url: Option<&str>) -> Result<(), MediaError> {
        if self.loading_state != SoundLoadingState::New {
            return Err(MediaError::IncorrectSequence);
        }
        let Some(url) = url else {
            return Ok(());
        };
        if self.networking_disabled {
            return Err(MediaError::NetworkingDisabled("Sound.load".to_string()));
        }
        self.url = Some(url.to_string());
        self.loading_state = SoundLoadingState::Loading;
        self.is_buffering = true;
        let Some(backend) = self.backend.clone() else {
            self.is_buffering = false;
            return Ok(());
        };
        match backend.fetch_audio(&AudioFetchRequest {
            url: url.to_string(),
        }) {
            Ok(response) => {
                self.bytes_total = response.data.len() as u32;
                self.bytes_loaded = self.bytes_total;
                self.sample_rate = if response.sample_rate > 0 {
                    response.sample_rate
                } else {
                    44100
                };
                self.channels(response.channels);
                self.total_samples = if self.sample_rate > 0 {
                    (self.length_ms_estimate() as f64 * self.sample_rate as f64 / 1000.0) as u32
                } else {
                    0
                };
                self.length = if self.sample_rate > 0 {
                    self.total_samples as f64 * 1000.0 / self.sample_rate as f64
                } else {
                    0.0
                };
                self.id3 = response.id3;
                self.loading_state = SoundLoadingState::Loaded;
                self.is_buffering = false;
                Ok(())
            }
            Err(_) => {
                self.is_buffering = false;
                self.loading_state = SoundLoadingState::New;
                Err(MediaError::NotAvailable)
            }
        }
    }

    fn channels(&mut self, _channels: u32) {}

    fn length_ms_estimate(&self) -> f64 {
        // No PCM decoding in the CPU model: approximate the
        // duration from the byte count (16-bit mono estimate).
        self.bytes_total as f64 * 1000.0 / 176.4
    }

    /// Play from `position` milliseconds, looping `num_loops`
    /// times (at least once). Returns `None` when the sound is
    /// not loaded or the position is out of range, matching
    /// Flash's null return.
    pub fn play(&mut self, position: f64, num_loops: i32, transform: Option<SoundTransform>) -> Option<SoundChannel> {
        if self.loading_state != SoundLoadingState::Loaded {
            return None;
        }
        if position < 0.0 || position > self.length {
            return None;
        }
        let mut channel = SoundChannel::new(
            self.url.as_deref().unwrap_or(""),
            position,
            num_loops.max(1) as u32,
        );
        channel.sample_rate = self.sample_rate;
        channel.total_samples = self.total_samples;
        if let Some(transform) = transform {
            channel.sound_transform = transform;
        }
        Some(channel)
    }

    /// Load PCM data directly from bytes (no backend needed).
    pub fn load_pcm_from_byte_array(&mut self, data: &[u8], sample_rate: u32) -> Result<(), MediaError> {
        if self.loading_state != SoundLoadingState::New {
            return Err(MediaError::IncorrectSequence);
        }
        self.bytes_total = data.len() as u32;
        self.bytes_loaded = self.bytes_total;
        self.sample_rate = if sample_rate > 0 { sample_rate } else { 44100 };
        self.total_samples = (data.len() / 2) as u32;
        self.length = if self.sample_rate > 0 {
            self.total_samples as f64 * 1000.0 / self.sample_rate as f64
        } else {
            0.0
        };
        self.loading_state = SoundLoadingState::Loaded;
        Ok(())
    }

    pub fn close(&mut self) {
        self.loading_state = SoundLoadingState::Closed;
        self.is_buffering = false;
        self.bytes_loaded = 0;
        self.bytes_total = 0;
    }

    pub fn extract(&self, length: f64) -> Result<Vec<u8>, MediaError> {
        if self.loading_state != SoundLoadingState::Loaded {
            return Err(MediaError::IncorrectSequence);
        }
        if length < 0.0 {
            return Err(invalid("length must be >= 0"));
        }
        // CPU model: return a zero-filled buffer of the
        // requested length (samples are not decoded).
        Ok(vec![0u8; length.ceil() as usize])
    }
}

// ---------------------------------------------------------------------------
// SoundMixer
// ---------------------------------------------------------------------------

pub struct SoundMixer {
    pub buffer_time: u32,
    pub sound_transform: SoundTransform,
    pub channels: Vec<SoundChannel>,
    pub fft_data: Vec<f32>,
}

impl Default for SoundMixer {
    fn default() -> SoundMixer {
        SoundMixer {
            buffer_time: 500,
            sound_transform: SoundTransform::default(),
            channels: Vec::new(),
            fft_data: Vec::new(),
        }
    }
}

impl SoundMixer {
    pub fn new() -> SoundMixer {
        SoundMixer::default()
    }

    pub fn set_buffer_time(&mut self, buffer_time: u32) -> Result<(), MediaError> {
        if buffer_time < 10 || buffer_time > 60000 {
            return Err(MediaError::InvalidValue("bufferTime".to_string()));
        }
        self.buffer_time = buffer_time;
        Ok(())
    }

    pub fn attach_channel(&mut self, channel: SoundChannel) {
        self.channels.push(channel);
    }

    pub fn stop_all(&mut self) {
        for channel in &mut self.channels {
            channel.stop();
        }
        self.channels.retain(|channel| channel.is_playing());
    }

    /// Advance all attached channels by `milliseconds`,
    /// dropping finished ones.
    pub fn tick(&mut self, milliseconds: f64) {
        for channel in &mut self.channels {
            channel.advance(milliseconds);
        }
        self.channels.retain(|channel| channel.is_playing());
    }

    /// Deterministic pseudo-spectrum: `fft_data_size` bins of
    /// decaying values scaled by the number of active
    /// channels. (No FFT in the CPU model.)
    pub fn compute_spectrum(&mut self, fft_data_size: u32, forward: bool) -> Result<(), MediaError> {
        if fft_data_size != 256 && fft_data_size != 512 && fft_data_size != 1024 {
            return Err(MediaError::InvalidValue("fftDataSize".to_string()));
        }
        let bins = (fft_data_size / 2) as usize;
        let active = self.channels.iter().filter(|channel| channel.is_playing()).count() as f32;
        self.fft_data = (0..bins)
            .map(|bin| {
                let decay = if forward {
                    (1.0 - bin as f32 / bins as f32) * 0.9
                } else {
                    (bin as f32 / bins as f32) * 0.9
                };
                decay * (0.2 + 0.1 * active)
            })
            .collect();
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub name: String,
    pub index: i32,
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub bandwidth: i32,
    pub quality: i32,
    pub key_frame_interval: i32,
    pub activity_level: f64,
    pub current_fps: f64,
    pub motion_level: i32,
    pub motion_timeout: i32,
    pub muted: bool,
    pub loopback: bool,
    pub favor_area: bool,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera {
            name: String::new(),
            index: 0,
            width: 320,
            height: 240,
            fps: 30.0,
            bandwidth: 0,
            quality: 0,
            key_frame_interval: 0,
            activity_level: 0.0,
            current_fps: 0.0,
            motion_level: 0,
            motion_timeout: 2000,
            muted: false,
            loopback: false,
            favor_area: true,
        }
    }
}

impl Camera {
    pub fn new(name: &str, index: i32) -> Camera {
        Camera {
            name: name.to_string(),
            index,
            ..Default::default()
        }
    }

    pub fn set_mode(&mut self, width: i32, height: i32, fps: f64, favor_area: bool) -> Result<(), MediaError> {
        if width <= 0 || height <= 0 || fps <= 0.0 {
            return Err(invalid("camera mode dimensions and fps must be > 0"));
        }
        self.width = width;
        self.height = height;
        self.fps = fps;
        self.favor_area = favor_area;
        Ok(())
    }

    pub fn set_motion_level(&mut self, motion_level: i32, timeout: i32) -> Result<(), MediaError> {
        if motion_level < 0 || motion_level > 4 {
            return Err(MediaError::InvalidValue("motionLevel".to_string()));
        }
        self.motion_level = motion_level;
        self.motion_timeout = timeout;
        Ok(())
    }

    pub fn set_quality(&mut self, bandwidth: i32, quality: i32) -> Result<(), MediaError> {
        if bandwidth < 0 || quality < 0 || quality > 100 {
            return Err(MediaError::InvalidValue("quality".to_string()));
        }
        self.bandwidth = bandwidth;
        self.quality = quality;
        Ok(())
    }

    pub fn set_key_frame_interval(&mut self, interval: i32) {
        self.key_frame_interval = interval;
    }

    pub fn set_loopback(&mut self, compress: bool) {
        self.loopback = compress;
    }
}

// ---------------------------------------------------------------------------
// Microphone
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Microphone {
    pub name: String,
    pub index: i32,
    pub activity_level: f64,
    pub codec: String,
    pub enable_vad: bool,
    pub encode_quality: i32,
    pub frames_per_packet: i32,
    pub gain: f64,
    pub muted: bool,
    pub noise_suppression_level: i32,
    pub rate: i32,
    pub silence_level: f64,
    pub silence_timeout: i32,
    pub sound_transform: SoundTransform,
    pub use_echo_suppression: bool,
    pub use_noise_gate: bool,
    pub loopback: bool,
}

impl Default for Microphone {
    fn default() -> Microphone {
        Microphone {
            name: String::new(),
            index: 0,
            activity_level: 0.0,
            codec: "Speex".to_string(),
            enable_vad: false,
            encode_quality: 6,
            frames_per_packet: 1,
            gain: 50.0,
            muted: false,
            noise_suppression_level: 0,
            rate: 44,
            silence_level: 0.0,
            silence_timeout: -1,
            sound_transform: SoundTransform::default(),
            use_echo_suppression: false,
            use_noise_gate: false,
            loopback: false,
        }
    }
}

impl Microphone {
    pub fn new(name: &str, index: i32) -> Microphone {
        Microphone {
            name: name.to_string(),
            index,
            ..Default::default()
        }
    }

    pub fn set_silence_level(&mut self, silence_level: f64, timeout: i32) {
        self.silence_level = silence_level.clamp(0.0, 1.0);
        self.silence_timeout = timeout;
    }

    pub fn set_loop_back(&mut self, looped: bool) {
        self.loopback = looped;
    }

    pub fn set_gain(&mut self, gain: f64) {
        self.gain = clamp_gain(gain);
    }

    pub fn set_rate(&mut self, rate: i32) -> Result<(), MediaError> {
        if !matches!(rate, 5 | 8 | 11 | 16 | 22 | 44) {
            return Err(MediaError::InvalidValue("rate".to_string()));
        }
        self.rate = rate;
        Ok(())
    }

    pub fn set_encode_quality(&mut self, quality: i32) -> Result<(), MediaError> {
        if quality < 0 || quality > 10 {
            return Err(MediaError::InvalidValue("encodeQuality".to_string()));
        }
        self.encode_quality = quality;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Video
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub width: i32,
    pub height: i32,
    pub deblocking: i32,
    pub smoothing: bool,
    pub video_width: i32,
    pub video_height: i32,
}

impl Default for Video {
    fn default() -> Video {
        Video {
            width: 320,
            height: 240,
            deblocking: 0,
            smoothing: false,
            video_width: 0,
            video_height: 0,
        }
    }
}

impl Video {
    pub fn new(width: i32, height: i32) -> Result<Video, MediaError> {
        if width < 0 || height < 0 {
            return Err(invalid("video dimensions must be >= 0"));
        }
        Ok(Video {
            width,
            height,
            ..Default::default()
        })
    }

    pub fn set_size(&mut self, width: i32, height: i32) -> Result<(), MediaError> {
        if width < 0 || height < 0 {
            return Err(invalid("video dimensions must be >= 0"));
        }
        self.width = width;
        self.height = height;
        Ok(())
    }

    pub fn set_deblocking(&mut self, value: i32) -> Result<(), MediaError> {
        if !(0..=2).contains(&value) {
            return Err(MediaError::InvalidValue("deblocking".to_string()));
        }
        self.deblocking = value;
        Ok(())
    }

    pub fn attach_source(&mut self, width: i32, height: i32) {
        self.video_width = width;
        self.video_height = height;
    }

    pub fn clear(&mut self) {
        self.video_width = 0;
        self.video_height = 0;
    }
}

// ---------------------------------------------------------------------------
// StageVideo (stub)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageVideoAvailability {
    Available,
    NotAvailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StageVideo {
    pub width: i32,
    pub height: i32,
    pub video_width: i32,
    pub video_height: i32,
    pub view_port: (i32, i32, i32, i32),
    pub availability: StageVideoAvailability,
}

impl StageVideo {
    pub fn new() -> StageVideo {
        StageVideo {
            width: 0,
            height: 0,
            video_width: 0,
            video_height: 0,
            view_port: (0, 0, 0, 0),
            availability: StageVideoAvailability::NotAvailable,
        }
    }

    pub fn set_view_port(&mut self, x: i32, y: i32, width: i32, height: i32) -> Result<(), MediaError> {
        if width < 0 || height < 0 {
            return Err(invalid("view port size must be >= 0"));
        }
        self.view_port = (x, y, width, height);
        self.width = width;
        self.height = height;
        Ok(())
    }

    pub fn attach_source(&mut self, width: i32, height: i32) {
        self.video_width = width;
        self.video_height = height;
    }
}

impl Default for StageVideo {
    fn default() -> StageVideo {
        StageVideo::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct TestBackend {
        response: Option<AudioFetchResponse>,
        last_url: RefCell<Option<String>>,
    }

    impl TestBackend {
        fn ok(data_len: usize) -> Rc<TestBackend> {
            Rc::new(TestBackend {
                response: Some(AudioFetchResponse {
                    status: 200,
                    data: vec![0u8; data_len],
                    sample_rate: 44100,
                    channels: 2,
                    id3: Some(ID3Info {
                        album: Some("Album".to_string()),
                        track: Some("1".to_string()),
                        ..Default::default()
                    }),
                }),
                last_url: RefCell::new(None),
            })
        }

        fn failing() -> Rc<TestBackend> {
            Rc::new(TestBackend {
                response: None,
                last_url: RefCell::new(None),
            })
        }
    }

    impl MediaBackend for TestBackend {
        fn fetch_audio(&self, request: &AudioFetchRequest) -> Result<AudioFetchResponse, MediaFetchError> {
            *self.last_url.borrow_mut() = Some(request.url.clone());
            self.response.clone().ok_or_else(|| {
                MediaFetchError::new(MediaFetchErrorKind::NotFound, "not found")
            })
        }
    }

    #[test]
    fn sound_transform_clamps() {
        let mut transform = SoundTransform::new(2.0, -2.0);
        assert_eq!(transform.volume, 1.0);
        assert_eq!(transform.pan, -1.0);
        transform.set_volume(-0.5);
        assert_eq!(transform.volume, 0.0);
        transform.set_left_to_right(5.0);
        assert_eq!(transform.left_to_right, 1.0);
        assert_eq!(SoundTransform::default().volume, 1.0);
    }

    #[test]
    fn sound_load_success_and_id3() {
        let backend = TestBackend::ok(17640);
        let mut sound = Sound::with_backend(backend.clone());
        sound.load(Some("http://example.com/song.mp3")).unwrap();
        assert_eq!(sound.loading_state, SoundLoadingState::Loaded);
        assert_eq!(sound.bytes_loaded, 17640);
        assert_eq!(sound.bytes_total, 17640);
        assert!(!sound.is_buffering);
        assert_eq!(sound.url.as_deref(), Some("http://example.com/song.mp3"));
        assert_eq!(sound.id3.as_ref().unwrap().album.as_deref(), Some("Album"));
        assert_eq!(backend.last_url.borrow().as_deref(), Some("http://example.com/song.mp3"));
    }

    #[test]
    fn sound_load_sequence_and_null() {
        let backend = TestBackend::ok(100);
        let mut sound = Sound::with_backend(backend);
        assert!(sound.load(None).is_ok());
        assert_eq!(sound.loading_state, SoundLoadingState::New);
        sound.load(Some("http://example.com/a.mp3")).unwrap();
        assert!(matches!(sound.load(Some("http://example.com/b.mp3")), Err(MediaError::IncorrectSequence)));
    }

    #[test]
    fn sound_load_networking_disabled() {
        let backend = TestBackend::ok(100);
        let mut sound = Sound::with_backend(backend);
        sound.networking_disabled = true;
        assert!(matches!(
            sound.load(Some("http://example.com/a.mp3")),
            Err(MediaError::NetworkingDisabled(_))
        ));
    }

    #[test]
    fn sound_load_backend_failure() {
        let backend = TestBackend::failing();
        let mut sound = Sound::with_backend(backend);
        assert!(sound.load(Some("http://example.com/missing.mp3")).is_err());
        assert_eq!(sound.loading_state, SoundLoadingState::New);
        assert!(!sound.is_buffering);
    }

    #[test]
    fn sound_play_requires_loaded_and_valid_position() {
        let mut sound = Sound::new();
        assert!(sound.play(0.0, 1, None).is_none());
        sound.load_pcm_from_byte_array(&vec![0u8; 88200], 44100).unwrap();
        assert!(sound.play(0.0, 1, None).is_some());
        assert!(sound.play(-1.0, 1, None).is_none());
        assert!(sound.play(sound.length + 1.0, 1, None).is_none());
    }

    #[test]
    fn sound_channel_loops_and_position() {
        let mut sound = Sound::new();
        sound.load_pcm_from_byte_array(&vec![0u8; 88200], 44100).unwrap();
        let mut channel = sound.play(0.0, 2, None).unwrap();
        assert_eq!(channel.num_loops, 2);
        assert!(channel.advance(1000.0));
        assert!(channel.is_playing());
        assert!(!channel.advance(1000.0));
        assert!(!channel.is_playing());
    }

    #[test]
    fn sound_channel_min_one_loop_and_transform() {
        let mut sound = Sound::new();
        sound.load_pcm_from_byte_array(&vec![0u8; 88200], 44100).unwrap();
        let mut channel = sound.play(0.0, 0, Some(SoundTransform::new(0.5, 0.25))).unwrap();
        assert_eq!(channel.num_loops, 1);
        assert_eq!(channel.sound_transform.volume, 0.5);
        assert_eq!(channel.sound_transform.pan, 0.25);
        channel.stop();
        assert!(!channel.is_playing());
    }

    #[test]
    fn sound_close_and_extract() {
        let mut sound = Sound::new();
        sound.load_pcm_from_byte_array(&vec![0u8; 44100], 44100).unwrap();
        assert_eq!(sound.extract(10.0).unwrap().len(), 10);
        assert!(sound.extract(-1.0).is_err());
        sound.close();
        assert_eq!(sound.loading_state, SoundLoadingState::Closed);
        assert!(sound.is_url_inaccessible());
        assert!(sound.extract(1.0).is_err());
    }

    #[test]
    fn sound_mixer_buffer_time_and_stop_all() {
        let mut mixer = SoundMixer::new();
        assert_eq!(mixer.buffer_time, 500);
        assert!(mixer.set_buffer_time(1000).is_ok());
        assert!(matches!(mixer.set_buffer_time(5), Err(MediaError::InvalidValue(_))));
        let mut sound = Sound::new();
        sound.load_pcm_from_byte_array(&vec![0u8; 88200], 44100).unwrap();
        mixer.attach_channel(sound.play(0.0, 1, None).unwrap());
        assert_eq!(mixer.channels.len(), 1);
        mixer.stop_all();
        assert!(mixer.channels.is_empty());
    }

    #[test]
    fn sound_mixer_compute_spectrum() {
        let mut mixer = SoundMixer::new();
        assert!(mixer.compute_spectrum(256, true).is_ok());
        assert_eq!(mixer.fft_data.len(), 128);
        assert!(mixer.fft_data[0] > mixer.fft_data[100]);
        assert!(mixer.compute_spectrum(512, false).is_ok());
        assert!(mixer.fft_data[100] > mixer.fft_data[0]);
        assert!(matches!(mixer.compute_spectrum(128, true), Err(MediaError::InvalidValue(_))));
    }

    #[test]
    fn sound_mixer_tick_advances_channels() {
        let mut mixer = SoundMixer::new();
        let mut sound = Sound::new();
        sound.load_pcm_from_byte_array(&vec![0u8; 88200], 44100).unwrap();
        mixer.attach_channel(sound.play(0.0, 1, None).unwrap());
        mixer.tick(500.0);
        assert_eq!(mixer.channels.len(), 1);
        mixer.tick(600.0);
        assert!(mixer.channels.is_empty());
    }

    #[test]
    fn camera_defaults_and_mode() {
        let mut camera = Camera::new("cam0", 0);
        assert_eq!(camera.width, 320);
        assert_eq!(camera.height, 240);
        assert_eq!(camera.fps, 30.0);
        assert_eq!(camera.motion_timeout, 2000);
        camera.set_mode(640, 480, 30.0, true).unwrap();
        assert_eq!((camera.width, camera.height), (640, 480));
        assert!(camera.set_mode(0, 480, 30.0, true).is_err());
        assert!(camera.set_motion_level(5, 2000).is_err());
        camera.set_motion_level(2, 1000).unwrap();
        assert_eq!(camera.motion_level, 2);
        assert!(camera.set_quality(0, 101).is_err());
    }

    #[test]
    fn microphone_defaults_and_validation() {
        let mut mic = Microphone::new("mic0", 0);
        assert_eq!(mic.codec, "Speex");
        assert_eq!(mic.encode_quality, 6);
        assert_eq!(mic.rate, 44);
        assert_eq!(mic.gain, 50.0);
        mic.set_gain(20.0);
        assert_eq!(mic.gain, 10.0); // clamped to 0..=10
        mic.set_gain(5.0);
        assert_eq!(mic.gain, 5.0);
        mic.set_rate(22).unwrap();
        assert!(mic.set_rate(12).is_err());
        assert!(mic.set_encode_quality(11).is_err());
        mic.set_silence_level(0.5, 1000);
        assert_eq!(mic.silence_level, 0.5);
        mic.set_loop_back(true);
        assert!(mic.loopback);
    }

    #[test]
    fn video_defaults_and_validation() {
        let mut video = Video::new(320, 240).unwrap();
        assert_eq!(video.deblocking, 0);
        assert!(!video.smoothing);
        assert_eq!(video.video_width, 0);
        video.attach_source(640, 480);
        assert_eq!((video.video_width, video.video_height), (640, 480));
        video.clear();
        assert_eq!(video.video_width, 0);
        assert!(video.set_deblocking(3).is_err());
        video.set_deblocking(1).unwrap();
        assert!(Video::new(-1, 240).is_err());
    }

    #[test]
    fn stage_video_stub() {
        let mut video = StageVideo::new();
        assert_eq!(video.availability, StageVideoAvailability::NotAvailable);
        video.set_view_port(0, 0, 640, 480).unwrap();
        assert_eq!(video.view_port, (0, 0, 640, 480));
        assert_eq!(video.width, 640);
        assert!(video.set_view_port(0, 0, -1, 10).is_err());
        video.attach_source(1280, 720);
        assert_eq!(video.video_width, 1280);
    }

    #[test]
    fn media_error_messages() {
        assert!(MediaError::IncorrectSequence.to_string().contains("#2037"));
        assert!(MediaError::NetworkingDisabled("Sound.load".to_string()).to_string().contains("#2146"));
        assert!(MediaError::NotAvailable.to_string().contains("#2014"));
        assert!(MediaError::EndOfFile.to_string().contains("#2030"));
    }
}
