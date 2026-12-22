//! ADB wrapper, device list parser, and tunnel management.
//! Ported from `app/src/adb/{adb.c, adb_device.c, adb_parser.c, adb_tunnel.c}`.

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::error::{Result, MirrorError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
}

const KNOWN_STATES: &[&str] = &[
    "device",
    "unauthorized",
    "offline",
    "bootloader",
    "host",
    "recovery",
    "rescue",
    "sideload",
    "authorizing",
    "connecting",
    "detached",
];

fn parse_device_line(line: &str) -> Option<AdbDevice> {
    let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
    if trimmed.is_empty() || trimmed.starts_with('*') || trimmed.starts_with("adb server") {
        return None;
    }

    // Parse backwards so serials containing spaces are preserved (mirrors sc_adb_parse_device).
    let mut end = trimmed.trim_end_matches(&[' ', '\t'][..]).len();
    let mut model: Option<String> = None;
    let state: String;
    let state_start: usize;

    loop {
        let slice = trimmed[..end].trim_end_matches(&[' ', '\t'][..]);
        if slice.is_empty() {
            return None;
        }
        let tok_end = slice.len();
        let tok_start = slice
            .rfind(|c| c == ' ' || c == '\t')
            .map(|i| i + 1)
            .unwrap_or(0);
        let token = &slice[tok_start..tok_end];

        if let Some(m) = token.strip_prefix("model:") {
            model = Some(m.to_string());
        } else if KNOWN_STATES.contains(&token) {
            state = token.to_string();
            state_start = tok_start;
            break;
        } else if token == "permissions" || token == "permissions;" {
            let before = slice[..tok_start].trim_end_matches(&[' ', '\t'][..]);
            if before.ends_with("no") {
                state = "no permissions".to_string();
                state_start = before.len() - 2;
                break;
            }
        }

        end = tok_start;
    }

    let serial = trimmed[..state_start]
        .trim_matches(&[' ', '\t'][..])
        .to_string();
    if serial.is_empty() {
        return None;
    }

    Some(AdbDevice {
        serial,
        state,
        model,
    })
}

/// Parse the output of `adb devices -l`.
pub fn parse_devices(output: &str) -> Vec<AdbDevice> {
    let mut lines = output.lines();
    // Skip header line ("List of devices attached") if present.
    if let Some(first) = lines.next() {
        if !first.starts_with("List of devices") {
            let mut devices = Vec::new();
            if let Some(dev) = parse_device_line(first) {
                devices.push(dev);
            }
            devices.extend(lines.filter_map(parse_device_line));
            return devices;
        }
    }
    lines.filter_map(parse_device_line).collect()
}

/// Locate `adb`: checks `$ADB`, then bundled **embedded ADB** inside `phone-mirror.exe`,
/// then `PATH`, then standard Android SDK / Phone Mirror directories.
pub fn find_adb() -> PathBuf {
    if let Ok(adb_env) = env::var("ADB") {
        let p = PathBuf::from(adb_env);
        if p.exists() {
            return p;
        }
    }

    // Prefer our self-contained embedded adb.exe so phone-mirror.exe works on any PC.
    if let Some(embedded) = crate::embedded_adb::ensure_extracted() {
        return embedded;
    }

    if let Ok(path_var) = env::var("PATH") {
        let exe_name = if cfg!(windows) { "adb.exe" } else { "adb" };
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(exe_name);
            if candidate.exists() {
                return candidate;
            }
        }
    }

    if cfg!(windows) {
        if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
            let sdk_candidate = Path::new(&local_app_data)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join("adb.exe");
            if sdk_candidate.exists() {
                return sdk_candidate;
            }
            // Also search installed Phone Mirror folders under %LOCALAPPDATA%\phone-mirror\
            let mirror_dir = Path::new(&local_app_data).join("phone-mirror");
            if let Some(found) = find_file_in_subdirs(&mirror_dir, "adb.exe") {
                return found;
            }
        }
        if let Some(found) = find_file_in_subdirs(Path::new("C:\\Program Files"), "adb.exe") {
            return found;
        }
    }

    PathBuf::from(if cfg!(windows) { "adb.exe" } else { "adb" })
}

fn find_file_in_subdirs(parent: &Path, filename: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(parent).ok()?;
    let mut matches: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let candidate = path.join(filename);
            if candidate.exists() {
                matches.push(candidate);
            }
        }
    }
    // Sort descending so newest version (e.g. v5.0.1 over v3.3.1) wins.
    matches.sort_by(|a, b| b.cmp(a));
    matches.into_iter().next()
}

#[derive(Debug, Clone)]
pub struct AdbClient {
    adb_path: PathBuf,
    serial: Option<String>,
}

impl AdbClient {
    pub fn new(serial: Option<String>) -> Self {
        Self {
            adb_path: find_adb(),
            serial,
        }
    }

    pub fn with_path(adb_path: PathBuf, serial: Option<String>) -> Self {
        Self { adb_path, serial }
    }

    pub fn adb_path(&self) -> &Path {
        &self.adb_path
    }

    pub fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }

    fn base_cmd(&self) -> Command {
        let mut cmd = Command::new(&self.adb_path);
        if let Some(ref s) = self.serial {
            cmd.arg("-s").arg(s);
        }
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Result<Output> {
        let out = self.base_cmd().args(args).output().map_err(|e| {
            MirrorError::Adb(format!(
                "Failed to execute '{}': {e}",
                self.adb_path.display()
            ))
        })?;
        Ok(out)
    }

    pub fn list_devices(&self) -> Result<Vec<AdbDevice>> {
        let out = Command::new(&self.adb_path)
            .args(["devices", "-l"])
            .output()
            .map_err(|e| {
                MirrorError::Adb(format!(
                    "Failed to execute '{} devices -l': {e}",
                    self.adb_path.display()
                ))
            })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(MirrorError::Adb(format!("adb devices failed: {stderr}")));
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        Ok(parse_devices(&stdout))
    }

    pub fn push(&self, local: &Path, remote: &str) -> Result<()> {
        let local_str = local.to_string_lossy();
        let out = self.run(&["push", &local_str, remote])?;
        if !out.status.success() {
            return Err(MirrorError::Adb(format!(
                "adb push failed: {}",
                String::from_utf8_lossy(&out.stderr)
            )));
        }
        Ok(())
    }

    pub fn reverse(&self, remote: &str, local: &str) -> Result<()> {
        let out = self.run(&["reverse", remote, local])?;
        if !out.status.success() {
            return Err(MirrorError::Adb(format!(
                "adb reverse failed: {}",
                String::from_utf8_lossy(&out.stderr)
            )));
        }
        Ok(())
    }

    pub fn reverse_remove(&self, remote: &str) -> Result<()> {
        let _ = self.run(&["reverse", "--remove", remote])?;
        Ok(())
    }

    pub fn forward(&self, local: &str, remote: &str) -> Result<()> {
        let out = self.run(&["forward", local, remote])?;
        if !out.status.success() {
            return Err(MirrorError::Adb(format!(
                "adb forward failed: {}",
                String::from_utf8_lossy(&out.stderr)
            )));
        }
        Ok(())
    }

    pub fn forward_remove(&self, local: &str) -> Result<()> {
        let _ = self.run(&["forward", "--remove", local])?;
        Ok(())
    }

    /// Spawn the Phone Mirror Android server via `app_process`.
    pub fn spawn_server(&self, remote_jar: &str, server_args: &[String]) -> Result<std::process::Child> {
        let mut cmd = self.base_cmd();
        cmd.arg("shell")
            .arg(format!("CLASSPATH={remote_jar}"))
            .arg("app_process")
            .arg("/")
            .arg("com.phonemirror.Server");
        for arg in server_args {
            cmd.arg(arg);
        }
        cmd.spawn().map_err(|e| {
            MirrorError::Adb(format!("Failed to start mirror-server on device: {e}"))
        })
    }

    /// Enable ADB over TCP/IP on a USB-connected device (default port 5555).
    pub fn enable_tcpip(&self, port: u16) -> Result<String> {
        let port_str = port.to_string();
        let out = self.run(&["tcpip", &port_str])?;
        let text = combined_output(&out);
        if !out.status.success() {
            return Err(MirrorError::Adb(format!("adb tcpip failed: {text}")));
        }
        Ok(text)
    }

    /// Connect to a device over Wi-Fi (`ip` or `ip:port`).
    pub fn connect_wireless(&self, addr: &str) -> Result<String> {
        let target = normalize_adb_addr(addr, 5555)?;
        let out = Command::new(&self.adb_path)
            .args(["connect", &target])
            .output()
            .map_err(|e| MirrorError::Adb(format!("Failed to run adb connect: {e}")))?;
        let text = combined_output(&out);
        let lower = text.to_ascii_lowercase();
        let failed = !out.status.success()
            || lower.contains("failed")
            || lower.contains("cannot connect")
            || lower.contains("cannot resolve")
            || lower.contains("unable to connect")
            || lower.contains("no such host")
            || lower.contains("refused")
            || lower.contains("timed out")
            || lower.contains("no route")
            || lower.contains("error:");
        if failed {
            return Err(MirrorError::Adb(text));
        }
        Ok(text)
    }

    /// Disconnect a wireless device (or all wireless devices if `addr` is empty).
    pub fn disconnect_wireless(&self, addr: &str) -> Result<String> {
        let mut cmd = Command::new(&self.adb_path);
        cmd.arg("disconnect");
        if !addr.trim().is_empty() {
            cmd.arg(normalize_adb_addr(addr, 5555)?);
        }
        let out = cmd
            .output()
            .map_err(|e| MirrorError::Adb(format!("Failed to run adb disconnect: {e}")))?;
        let text = combined_output(&out);
        if !out.status.success() {
            return Err(MirrorError::Adb(text));
        }
        Ok(text)
    }

    /// Pair with an Android 11+ device using Wireless Debugging (`ip:port` + 6-digit code).
    pub fn pair_wireless(&self, addr: &str, code: &str) -> Result<String> {
        let addr = addr.trim();
        let code = code.trim();
        if addr.is_empty() || code.is_empty() {
            return Err(MirrorError::Adb(
                "Pairing address (ip:port) and 6-digit code are both required.".to_string(),
            ));
        }
        let out = Command::new(&self.adb_path)
            .args(["pair", addr, code])
            .output()
            .map_err(|e| MirrorError::Adb(format!("Failed to run adb pair: {e}")))?;
        let text = combined_output(&out);
        let lower = text.to_ascii_lowercase();
        let failed = !out.status.success()
            || lower.contains("failed")
            || lower.contains("unable to")
            || lower.contains("cannot resolve")
            || lower.contains("wrong")
            || lower.contains("error:");
        if failed {
            return Err(MirrorError::Adb(text));
        }
        Ok(text)
    }

    /// Detect the Wi-Fi IPv4 address of the connected Android device.
    pub fn get_device_ip(&self) -> Result<Option<String>> {
        let out = self.run(&["shell", "ip", "route"])?;
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(ip) = parse_device_ip(&stdout) {
                return Ok(Some(ip));
            }
        }
        let out2 = self.run(&["shell", "ip", "addr", "show", "wlan0"])?;
        if out2.status.success() {
            let stdout = String::from_utf8_lossy(&out2.stdout);
            return Ok(parse_device_ip(&stdout));
        }
        Ok(None)
    }
}

fn combined_output(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    match (stdout.is_empty(), stderr.is_empty()) {
        (false, true) => stdout,
        (true, false) => stderr,
        (false, false) => format!("{stdout} ({stderr})"),
        (true, true) => "OK".to_string(),
    }
}

/// Normalize an ADB TCP address: appends `:default_port` if no port is specified.
pub fn normalize_adb_addr(addr: &str, default_port: u16) -> Result<String> {
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return Err(MirrorError::Adb("Device IP address cannot be empty.".to_string()));
    }
    if trimmed.contains(':') {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{trimmed}:{default_port}"))
    }
}

/// Extract a device Wi-Fi IPv4 address from `ip route` or `ip addr show wlan0` output.
pub fn parse_device_ip(output: &str) -> Option<String> {
    // Format 1: `ip route` -> "... src 192.168.1.42 ..."
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for pair in tokens.windows(2) {
            if pair[0] == "src" && is_ipv4(pair[1]) {
                return Some(pair[1].to_string());
            }
        }
    }
    // Format 2: `ip addr show wlan0` -> "    inet 192.168.1.42/24 brd ..."
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for pair in tokens.windows(2) {
            if pair[0] == "inet" {
                let ip = pair[1].split('/').next().unwrap_or("");
                if is_ipv4(ip) && ip != "127.0.0.1" {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok())
}
