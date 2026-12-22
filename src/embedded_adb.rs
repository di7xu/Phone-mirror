//! Embedded GPU-accelerated (D3D11VA) Windows runtime compiled directly inside `phone-mirror.exe`.
//! Extracts once to `%LOCALAPPDATA%\phone-mirror\gpu\` so end-users need zero external installs.

use std::fs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
const RUNTIME_FILES: &[(&str, &[u8])] = &[
    ("adb.exe", include_bytes!("../assets/gpu/adb.exe")),
    ("AdbWinApi.dll", include_bytes!("../assets/gpu/AdbWinApi.dll")),
    ("AdbWinUsbApi.dll", include_bytes!("../assets/gpu/AdbWinUsbApi.dll")),
    ("avcodec-63.dll", include_bytes!("../assets/gpu/avcodec-63.dll")),
    ("avformat-63.dll", include_bytes!("../assets/gpu/avformat-63.dll")),
    ("avutil-61.dll", include_bytes!("../assets/gpu/avutil-61.dll")),
    ("disconnected.png", include_bytes!("../assets/gpu/disconnected.png")),
    ("libusb-1.0.dll", include_bytes!("../assets/gpu/libusb-1.0.dll")),
    ("scrcpy-server", include_bytes!("../assets/gpu/scrcpy-server")),
    ("scrcpy.exe", include_bytes!("../assets/gpu/scrcpy.exe")),
    ("scrcpy.png", include_bytes!("../assets/gpu/scrcpy.png")),
    ("SDL3.dll", include_bytes!("../assets/gpu/SDL3.dll")),
    ("swresample-7.dll", include_bytes!("../assets/gpu/swresample-7.dll")),
];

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
    base.join("phone-mirror").join("gpu")
}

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

pub fn ensure_extracted() -> Option<PathBuf> {
    let dir = ensure_runtime_extracted()?;
    let adb = dir.join("adb.exe");
    if adb.exists() {
        Some(adb)
    } else {
        None
    }
}

pub fn ensure_gpu_engine_extracted() -> Option<PathBuf> {
    let dir = ensure_runtime_extracted()?;
    let exe = dir.join("scrcpy.exe");
    if exe.exists() {
        Some(exe)
    } else {
        None
    }
}

pub fn ensure_server_extracted() -> Option<PathBuf> {
    let dir = ensure_runtime_extracted()?;
    let srv = dir.join("scrcpy-server");
    if srv.exists() {
        Some(srv)
    } else {
        None
    }
}
