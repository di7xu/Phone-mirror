//! Runtime configuration options.
//! Ported from `app/src/options.h`.

use std::path::PathBuf;

pub const DEFAULT_LOCAL_PORT_RANGE_FIRST: u16 = 27183;
pub const DEFAULT_LOCAL_PORT_RANGE_LAST: u16 = 27199;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Verbose,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            LogLevel::Verbose => "verbose",
            LogLevel::Debug => "debug",
            LogLevel::Info => "info",
            LogLevel::Warn => "warn",
            LogLevel::Error => "error",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "verbose" => Some(LogLevel::Verbose),
            "debug" => Some(LogLevel::Debug),
            "info" => Some(LogLevel::Info),
            "warn" => Some(LogLevel::Warn),
            "error" => Some(LogLevel::Error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub serial: Option<String>,
    pub server_jar: Option<PathBuf>,
    pub record_path: Option<PathBuf>,
    pub video: bool,
    pub audio: bool,
    pub control: bool,
    pub max_size: Option<u16>,
    pub video_bit_rate: Option<u32>,
    pub max_fps: Option<u32>,
    pub video_codec: String,
    pub audio_codec: String,
    pub stay_awake: bool,
    pub turn_screen_off: bool,
    pub tunnel_forward: bool,
    pub print_fps: bool,
    pub list_devices: bool,
    pub port_range: (u16, u16),
    pub log_level: LogLevel,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            serial: None,
            server_jar: None,
            record_path: None,
            video: true,
            audio: true,
            control: true,
            max_size: None,
            video_bit_rate: None,
            max_fps: None,
            video_codec: "h264".to_string(),
            audio_codec: "opus".to_string(),
            stay_awake: false,
            turn_screen_off: false,
            tunnel_forward: false,
            print_fps: false,
            list_devices: false,
            port_range: (DEFAULT_LOCAL_PORT_RANGE_FIRST, DEFAULT_LOCAL_PORT_RANGE_LAST),
            log_level: LogLevel::Info,
        }
    }
}
