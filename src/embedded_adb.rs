//! Embedded Windows runtime (`adb.exe`, `AdbWinApi.dll`, `AdbWinUsbApi.dll`, `mirror-server`)
//! compiled directly inside `phone-mirror.exe`.
//! Zero external mirror binary, zero SDL3.dll, zero FFmpeg DLLs!

use std::fs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
const RUNTIME_FILES: &[(&str, &[u8])] = &[
    ("adb.exe", include_bytes!("../assets/runtime/adb.exe")),
    ("AdbWinApi.dll", include_bytes!("../assets/runtime/AdbWinApi.dll")),
    ("AdbWinUsbApi.dll", include_bytes!("../assets/runtime/AdbWinUsbApi.dll")),
    ("mirror-server", include_bytes!("../assets/runtime/mirror-server")),
];

/// Returns the total byte size of all embedded runtime payloads on this platform.
pub fn embedded_size_bytes() -> usize {
    #[cfg(windows)]
    {
        RUNTIME_FILES.iter().map(|(_, bytes)| bytes.len()).sum()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn write_if_missing_or_different(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() == data.len() as u64 {
            return Ok(());
        }
    }
    fs::write(path, data)
}

/// Extract the embedded runtime into `target_dir` and return `target_dir`.
#[cfg(windows)]
pub fn extract_runtime_to(target_dir: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(target_dir)?;
    for (name, bytes) in RUNTIME_FILES {
        write_if_missing_or_different(&target_dir.join(name), bytes)?;
    }
    Ok(target_dir.to_path_buf())
}

#[cfg(not(windows))]
pub fn extract_runtime_to(_target_dir: &Path) -> std::io::Result<PathBuf> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Embedded runtime is only bundled on Windows",
    ))
}

fn default_runtime_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("phone-mirror").join("runtime")
}

/// Ensure embedded runtime files exist under `%LOCALAPPDATA%\phone-mirror\runtime\`.
pub fn ensure_runtime_extracted() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        extract_runtime_to(&default_runtime_dir()).ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Return the extracted embedded `adb.exe` path.
pub fn ensure_extracted() -> Option<PathBuf> {
    let dir = ensure_runtime_extracted()?;
    let adb = dir.join("adb.exe");
    if adb.exists() {
        Some(adb)
    } else {
        None
    }
}

/// Return the extracted embedded `mirror-server` path.
pub fn ensure_server_extracted() -> Option<PathBuf> {
    let dir = ensure_runtime_extracted()?;
    let srv = dir.join("mirror-server");
    if srv.exists() {
        Some(srv)
    } else {
        None
    }
}
