//! Phone Mirror server deployment, argument generation, and socket handshake.
//! Ported from `app/src/server.c`.

use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Child;

use crate::adb::AdbClient;
use crate::error::{Result, MirrorError};
use crate::options::Options;
use crate::util::generate_scid;

pub const DEFAULT_SERVER_REMOTE_PATH: &str = "/data/local/tmp/mirror-server.jar";
pub const APP_VERSION: &str = "5.0.1";
pub const DEVICE_NAME_FIELD_LENGTH: usize = 64;

pub struct ServerSession {
    pub scid: u32,
    pub device_name: String,
    pub video_socket: Option<TcpStream>,
    pub audio_socket: Option<TcpStream>,
    pub control_socket: Option<TcpStream>,
    pub server_process: Child,
    adb: AdbClient,
    tunnel_remote: String,
}

impl ServerSession {
    pub fn socket_name(scid: u32) -> String {
        format!("phonemirror_{scid:08x}")
    }

    /// Build the key=value arguments expected by the Android mirror server.
    pub fn build_server_args(scid: u32, version: &str, opts: &Options) -> Vec<String> {
        let mut args = vec![
            version.to_string(),
            format!("scid={scid:08x}"),
            format!("log_level={}", opts.log_level.as_str()),
            format!("video={}", opts.video),
            format!("audio={}", opts.audio),
            format!("control={}", opts.control),
        ];

        if let Some(max_size) = opts.max_size {
            args.push(format!("max_size={max_size}"));
        }
        if let Some(bit_rate) = opts.video_bit_rate {
            args.push(format!("video_bit_rate={bit_rate}"));
        }
        if let Some(max_fps) = opts.max_fps {
            args.push(format!("max_fps={max_fps}"));
        }
        if opts.video_codec != "h264" {
            args.push(format!("video_codec={}", opts.video_codec));
        }
        if opts.audio_codec != "opus" {
            args.push(format!("audio_codec={}", opts.audio_codec));
        }
        if opts.stay_awake {
            args.push("stay_awake=true".to_string());
        }
        if opts.turn_screen_off {
            args.push("power_off_on_close=true".to_string());
        }
        if opts.tunnel_forward {
            args.push("tunnel_forward=true".to_string());
        }
        args
    }

    /// Bind the first available local port in `[first, last]` for `adb reverse`.
    fn bind_local_port(first: u16, last: u16) -> Result<(TcpListener, u16)> {
        for port in first..=last {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
                return Ok((listener, port));
            }
        }
        Err(MirrorError::Adb(format!(
            "No free local TCP port in range {first}..={last}"
        )))
    }

    /// Read the 64-byte NUL-padded UTF-8 device name from the first connected stream.
    pub fn read_device_meta<R: Read>(reader: &mut R) -> Result<String> {
        let mut buf = [0u8; DEVICE_NAME_FIELD_LENGTH];
        reader.read_exact(&mut buf)?;
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Ok(String::from_utf8_lossy(&buf[..end]).to_string())
    }

    /// Push `mirror-server.jar`, set up `adb reverse`, launch the server, and accept streams.
    pub fn start(adb: AdbClient, server_jar: &Path, opts: &Options) -> Result<Self> {
        if !server_jar.exists() {
            return Err(MirrorError::NotFound(format!(
                "mirror-server JAR not found at '{}'. Pass --server-jar <path>.",
                server_jar.display()
            )));
        }

        let scid = generate_scid();
        let socket_name = Self::socket_name(scid);
        let tunnel_remote = format!("localabstract:{socket_name}");

        adb.push(server_jar, DEFAULT_SERVER_REMOTE_PATH)?;

        let (listener, port) = Self::bind_local_port(opts.port_range.0, opts.port_range.1)?;
        adb.reverse(&tunnel_remote, &format!("tcp:{port}"))?;

        let version = detect_server_version(server_jar).unwrap_or_else(|| APP_VERSION.to_string());
        let server_args = Self::build_server_args(scid, &version, opts);
        let server_process = adb.spawn_server(DEFAULT_SERVER_REMOTE_PATH, &server_args)?;

        let video_socket = if opts.video {
            let (stream, _) = listener.accept()?;
            let _ = stream.set_nodelay(true);
            Some(stream)
        } else {
            None
        };

        let audio_socket = if opts.audio {
            let (stream, _) = listener.accept()?;
            let _ = stream.set_nodelay(true);
            Some(stream)
        } else {
            None
        };

        let control_socket = if opts.control {
            let (stream, _) = listener.accept()?;
            let _ = stream.set_nodelay(true);
            Some(stream)
        } else {
            None
        };

        // Read device metadata from the first open socket (video -> audio -> control).
        let mut device_name = String::from("Android");
        if let Some(ref video) = video_socket {
            device_name = Self::read_device_meta(&mut video.try_clone()?)?;
        } else if let Some(ref audio) = audio_socket {
            device_name = Self::read_device_meta(&mut audio.try_clone()?)?;
        } else if let Some(ref ctrl) = control_socket {
            device_name = Self::read_device_meta(&mut ctrl.try_clone()?)?;
        }

        Ok(Self {
            scid,
            device_name,
            video_socket,
            audio_socket,
            control_socket,
            server_process,
            adb,
            tunnel_remote,
        })
    }
}

impl Drop for ServerSession {
    fn drop(&mut self) {
        let _ = self.adb.reverse_remove(&self.tunnel_remote);
        let _ = self.server_process.kill();
        let _ = self.server_process.wait();
    }
}

/// Infer mirror-server version from its parent folder name (e.g. `phone-mirror-v5.0.1` -> `5.0.1`).
fn detect_server_version(server_jar: &Path) -> Option<String> {
    let dir_name = server_jar.parent()?.file_name()?.to_str()?;
    let idx = dir_name.find("-v")?;
    let ver = dir_name[idx + 2..].trim();
    if !ver.is_empty() && ver.chars().next()?.is_ascii_digit() {
        Some(ver.to_string())
    } else {
        None
    }
}
