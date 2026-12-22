//! Zero-dependency CLI argument parser matching Phone Mirror flags.
//! Ported from `app/src/cli.c`.

use std::path::PathBuf;

use crate::error::{Result, MirrorError};
use crate::options::{LogLevel, Options};

#[derive(Debug, PartialEq, Eq)]
pub enum CliAction {
    Run,
    Menu,
    Help,
    Version,
}

/// Parse a bit-rate string such as `8M`, `800K`, or `8000000`.
pub fn parse_bit_rate(s: &str) -> Result<u32> {
    let s = s.trim();
    if s.is_empty() {
        return Err(MirrorError::InvalidOption("Empty bit rate".to_string()));
    }
    let (num_str, mult) = match s.chars().last() {
        Some('K') | Some('k') => (&s[..s.len() - 1], 1_000u32),
        Some('M') | Some('m') => (&s[..s.len() - 1], 1_000_000u32),
        _ => (s, 1u32),
    };
    let value: u32 = num_str
        .parse()
        .map_err(|_| MirrorError::InvalidOption(format!("Invalid bit rate: '{s}'")))?;
    value
        .checked_mul(mult)
        .ok_or_else(|| MirrorError::InvalidOption(format!("Bit rate overflow: '{s}'")))
}

/// Parse a port or port range (`27183` or `27183:27199`).
pub fn parse_port_range(s: &str) -> Result<(u16, u16)> {
    if let Some((a, b)) = s.split_once(':') {
        let first: u16 = a
            .parse()
            .map_err(|_| MirrorError::InvalidOption(format!("Invalid port: '{a}'")))?;
        let last: u16 = b
            .parse()
            .map_err(|_| MirrorError::InvalidOption(format!("Invalid port: '{b}'")))?;
        if first > last {
            return Err(MirrorError::InvalidOption(format!(
                "Invalid port range: {first}:{last}"
            )));
        }
        Ok((first, last))
    } else {
        let p: u16 = s
            .parse()
            .map_err(|_| MirrorError::InvalidOption(format!("Invalid port: '{s}'")))?;
        Ok((p, p))
    }
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<(CliAction, Options)> {
    let mut opts = Options::default();
    let mut iter = args.into_iter().peekable();

    while let Some(arg) = iter.next() {
        // Support --key=value syntax
        let (flag, inline_val) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())),
            _ => (arg, None),
        };

        let next_val = |flag: &str,
                        inline: Option<String>,
                        it: &mut std::iter::Peekable<I::IntoIter>|
         -> Result<String> {
            match inline {
                Some(v) => Ok(v),
                None => it
                    .next()
                    .ok_or_else(|| MirrorError::InvalidOption(format!("Missing value for {flag}"))),
            }
        };

        match flag.as_str() {
            "-h" | "--help" => return Ok((CliAction::Help, opts)),
            "-v" | "--version" => return Ok((CliAction::Version, opts)),
            "--menu" => return Ok((CliAction::Menu, opts)),
            "-s" | "--serial" => {
                opts.serial = Some(next_val(&flag, inline_val, &mut iter)?);
            }
            "--server-jar" => {
                opts.server_jar = Some(PathBuf::from(next_val(&flag, inline_val, &mut iter)?));
            }
            "-r" | "--record" => {
                opts.record_path = Some(PathBuf::from(next_val(&flag, inline_val, &mut iter)?));
            }
            "-m" | "--max-size" => {
                let v = next_val(&flag, inline_val, &mut iter)?;
                let parsed: u16 = v
                    .parse()
                    .map_err(|_| MirrorError::InvalidOption(format!("Invalid max-size: '{v}'")))?;
                opts.max_size = Some(parsed);
            }
            "-b" | "--video-bit-rate" => {
                let v = next_val(&flag, inline_val, &mut iter)?;
                opts.video_bit_rate = Some(parse_bit_rate(&v)?);
            }
            "--max-fps" => {
                let v = next_val(&flag, inline_val, &mut iter)?;
                let parsed: u32 = v
                    .parse()
                    .map_err(|_| MirrorError::InvalidOption(format!("Invalid max-fps: '{v}'")))?;
                opts.max_fps = Some(parsed);
            }
            "--video-codec" => {
                opts.video_codec = next_val(&flag, inline_val, &mut iter)?;
            }
            "--audio-codec" => {
                opts.audio_codec = next_val(&flag, inline_val, &mut iter)?;
            }
            "-p" | "--port" => {
                let v = next_val(&flag, inline_val, &mut iter)?;
                opts.port_range = parse_port_range(&v)?;
            }
            "--log-level" => {
                let v = next_val(&flag, inline_val, &mut iter)?;
                opts.log_level = LogLevel::parse(&v)
                    .ok_or_else(|| MirrorError::InvalidOption(format!("Invalid log-level: '{v}'")))?;
            }
            "--no-video" => opts.video = false,
            "--no-audio" => opts.audio = false,
            "--no-control" => opts.control = false,
            "-w" | "--stay-awake" => opts.stay_awake = true,
            "-S" | "--turn-screen-off" => opts.turn_screen_off = true,
            "--tunnel-forward" => opts.tunnel_forward = true,
            "--print-fps" => opts.print_fps = true,
            "--list-devices" => opts.list_devices = true,
            other => {
                return Err(MirrorError::InvalidOption(format!(
                    "Unknown argument: '{other}'"
                )));
            }
        }
    }

    Ok((CliAction::Run, opts))
}

pub fn help_text() -> &'static str {
    "\
phone-mirror 5.2.0 - Pure Rust Phone Mirror client core

USAGE:
    phone-mirror [OPTIONS]

OPTIONS:
    -s, --serial <SERIAL>          Select Android device serial
        --menu                     Run auto-mirror with live terminal menu
        --server-jar <PATH>        Path to mirror-server.jar
    -r, --record <FILE>            Record raw video stream to file
    -m, --max-size <PIXELS>        Limit video width and height
    -b, --video-bit-rate <RATE>    Video bit rate (e.g. 8M, 800K)
        --max-fps <FPS>            Limit capture frame rate
        --video-codec <CODEC>      Video codec (h264, h265, av1) [default: h264]
        --audio-codec <CODEC>      Audio codec (opus, aac, flac, raw) [default: opus]
    -p, --port <PORT[:PORT]>       Local TCP port range [default: 27183:27199]
        --log-level <LEVEL>        verbose, debug, info, warn, error [default: info]
        --no-video                 Disable video stream
        --no-audio                 Disable audio stream
        --no-control               Disable device control channel
    -w, --stay-awake               Keep device awake while plugged in
    -S, --turn-screen-off          Turn device screen off on close
        --tunnel-forward           Use adb forward instead of reverse
        --print-fps                Print FPS stats every second
        --list-devices             List attached ADB devices and exit
    -v, --version                  Show version
    -h, --help                     Show this help message
"
}
