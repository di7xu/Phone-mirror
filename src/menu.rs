//! Clean terminal auto-mirror & live numbered menu for Phone Mirror.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use crate::adb::{AdbClient, AdbDevice};
use crate::control_msg::{ControlMsg, KeyEventAction};
use crate::embedded_adb::ensure_server_extracted;
use crate::error::Result;
#[cfg(windows)]
use crate::native_engine::{start_native_mirror, NativeMirror};
use crate::options::Options;

const GITHUB_URL: &str = "https://github.com/di7xu/Phone-mirror";
const PROFILE_URL: &str = "https://github.com/di7xu";

#[cfg(windows)]
fn set_console_title(title: &str) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleTitleW(lp_console_title: *const u16) -> i32;
    }
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SetConsoleTitleW(wide.as_ptr());
    }
    // Also set ANSI OSC title for Windows Terminal tabs.
    print!("\x1b]0;{title}\x07");
    let _ = io::stdout().flush();
}

#[cfg(not(windows))]
fn set_console_title(title: &str) {
    print!("\x1b]0;{title}\x07");
    let _ = io::stdout().flush();
}

fn clear_screen() {
    print!("\x1b[2J\x1b[H");
    let _ = io::stdout().flush();
}

fn print_banner() {
    clear_screen();
    println!("  +--------------------------------------------------+");
    println!("  |                 PHONE MIRROR                     |");
    println!("  |  {GITHUB_URL:<48}|");
    println!("  |  By di7xu  |  {PROFILE_URL:<35}|");
    println!("  +--------------------------------------------------+");
}

fn find_server_jar(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    ensure_server_extracted()
}

fn print_devices(devices: &[AdbDevice]) {
    if devices.is_empty() {
        println!("  Devices : None");
        return;
    }
    for (i, d) in devices.iter().enumerate() {
        let kind = if d.serial.contains(':') || d.serial.contains("._adb-tls-") {
            "Wi-Fi"
        } else {
            "USB"
        };
        let model = d.model.as_deref().unwrap_or("Android");
        println!("  Device {}: {} ({model}) [{kind}] - {}", i + 1, d.serial, d.state);
    }
}

fn print_waiting_menu(devices: &[AdbDevice], last_msg: &str) {
    print_banner();
    println!("  Status  : Waiting for Phone...");
    print_devices(devices);
    println!("  --------------------------------------------------");
    println!("  [1]  Check / Detect USB Phone");
    println!("  [2]  Connect Wireless (IP:Port)");
    println!("  [3]  Pair Android 11+ (No USB)");
    println!("  [q]  Quit");
    println!("  --------------------------------------------------");
    if !last_msg.is_empty() {
        println!("  {last_msg}");
        println!("  --------------------------------------------------");
    }
}

#[cfg(windows)]
fn print_menu(active: &mut Option<NativeMirror>, devices: &[AdbDevice], last_msg: &str) {
    print_banner();
    let running_info = active.as_ref().and_then(|m| {
        if m.is_running() {
            let rec = if m.recording.load(Ordering::Relaxed) {
                "ON"
            } else {
                "OFF"
            };
            Some((m.device_name.clone(), m.serial.clone(), rec))
        } else {
            None
        }
    });
    match running_info {
        Some((name, serial, rec)) => {
            println!("  Status  : LIVE -> {name} ({serial}) | Rec: {rec}");
        }
        None => {
            *active = None;
            println!("  Status  : Stopped");
        }
    }
    print_devices(devices);
    println!("  --------------------------------------------------");
    println!("  [1]  Screen OFF (mirror keeps running)");
    println!("  [2]  Screen ON");
    println!("  [3]  Rotate Device");
    println!("  [4]  Back / Wake Screen");
    println!("  [5]  Notification Panel");
    println!("  [6]  Settings Panel");
    println!("  [7]  Collapse Panels");
    println!("  [8]  Reset Video");
    println!("  [9]  Toggle Recording (record.h264)");
    println!("  --------------------------------------------------");
    println!("  [10] Go Wireless (USB -> Wi-Fi 5555)");
    println!("  [11] Connect Wireless (IP:Port)");
    println!("  [12] Pair Android 11+ (No USB)");
    println!("  [13] Stop Mirror Window");
    println!("  --------------------------------------------------");
    println!("  [0]  Refresh & Reconnect");
    println!("  [q]  Quit");
    println!("  --------------------------------------------------");
    if !last_msg.is_empty() {
        println!("  {last_msg}");
        println!("  --------------------------------------------------");
    }
}

#[cfg(windows)]
fn send_ctrl(active: &Option<NativeMirror>, msg: ControlMsg, label: &str) -> String {
    match active {
        Some(m) => match &m.controller {
            Some(ctrl) => {
                if ctrl.push(msg) {
                    format!("[ok] {label}")
                } else {
                    "[err] Control channel closed.".to_string()
                }
            }
            None => "[warn] Control channel disabled.".to_string(),
        },
        None => "[warn] Mirror is not running. Press [0] to start.".to_string(),
    }
}

fn read_line(stdin: &mut impl BufRead, prompt: &str) -> io::Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut s = String::new();
    stdin.read_line(&mut s)?;
    Ok(s.trim().to_string())
}

fn is_back(input: &str) -> bool {
    input.is_empty() || input.eq_ignore_ascii_case("b") || input.eq_ignore_ascii_case("back") || input == "0"
}

fn read_or_back(stdin: &mut impl BufRead, prompt: &str) -> io::Result<Option<String>> {
    let val = read_line(stdin, prompt)?;
    if is_back(&val) {
        Ok(None)
    } else {
        Ok(Some(val))
    }
}

#[cfg(windows)]
pub fn run_auto_mirror(opts: &Options) -> Result<()> {
    set_console_title("Phone Mirror");

    let adb = AdbClient::new(opts.serial.clone());
    let server_jar = find_server_jar(opts.server_jar.as_deref());
    let mut active: Option<NativeMirror> = None;

    let mut devices = adb.list_devices().unwrap_or_default();
    let mut last_msg = String::new();

    if let (Some(dev), Some(ref jar)) = (devices.iter().find(|d| d.state == "device"), &server_jar) {
        let target = opts.serial.as_deref().unwrap_or(&dev.serial);
        match start_native_mirror(&adb, target, jar, opts) {
            Ok(m) => {
                last_msg = format!("[ok] Connected to {}", m.device_name);
                active = Some(m);
            }
            Err(e) => last_msg = format!("[err] {e}"),
        }
    }

    let stdin_raw = io::stdin();
    let mut stdin = stdin_raw.lock();

    loop {
        let has_phone = active.as_ref().map(|m| m.is_running()).unwrap_or(false)
            || devices.iter().any(|d| d.state == "device");

        if !has_phone {
            print_waiting_menu(&devices, &last_msg);
            let choice = read_line(&mut stdin, "  Select > ")?;
            last_msg.clear();
            match choice.as_str() {
                "1" | "0" => {
                    devices = adb.list_devices().unwrap_or_default();
                    if let (Some(dev), Some(ref jar)) = (
                        devices.iter().find(|d| d.state == "device"),
                        &server_jar,
                    ) {
                        match start_native_mirror(&adb, &dev.serial, jar, opts) {
                            Ok(m) => {
                                last_msg = format!("[ok] Connected to {}", m.device_name);
                                active = Some(m);
                            }
                            Err(e) => last_msg = format!("[err] {e}"),
                        }
                    } else if let Some(unauth) = devices.iter().find(|d| d.state == "unauthorized") {
                        last_msg = format!(
                            "[warn] '{}' is unauthorized. Unlock phone and tap 'Allow USB debugging'.",
                            unauth.serial
                        );
                    } else if let Some(off) = devices.iter().find(|d| d.state == "offline") {
                        last_msg = format!("[warn] '{}' is offline. Replug USB cable.", off.serial);
                    } else {
                        last_msg = "[info] No phone found. Check USB cable & USB Debugging.".to_string();
                    }
                }
                "2" => {
                    if let Some(addr) = read_or_back(&mut stdin, "  Phone IP[:Port] (b = Back) > ")? {
                        match adb.connect_wireless(&addr) {
                            Ok(msg) => {
                                last_msg = format!("[ok] {msg}");
                                devices = adb.list_devices().unwrap_or_default();
                                if let (Some(dev), Some(ref jar)) = (
                                    devices.iter().find(|d| d.state == "device"),
                                    &server_jar,
                                ) {
                                    match start_native_mirror(&adb, &dev.serial, jar, opts) {
                                        Ok(m) => active = Some(m),
                                        Err(e) => last_msg = format!("[err] {e}"),
                                    }
                                }
                            }
                            Err(e) => last_msg = format!("[err] {e}"),
                        }
                    }
                }
                "3" => {
                    if let Some(addr) = read_or_back(&mut stdin, "  Pair IP:Port (b = Back) > ")? {
                        if let Some(code) = read_or_back(&mut stdin, "  6-digit Code (b = Back) > ")? {
                            match adb.pair_wireless(&addr, &code) {
                                Ok(msg) => last_msg = format!("[ok] {msg}"),
                                Err(e) => last_msg = format!("[err] {e}"),
                            }
                        }
                    }
                }
                "q" | "Q" => break,
                "" => {}
                other => last_msg = format!("[warn] Invalid option '{other}'."),
            }
            continue;
        }

        let current_serial = devices
            .iter()
            .find(|d| d.state == "device")
            .map(|d| d.serial.clone());

        print_menu(&mut active, &devices, &last_msg);
        let choice = read_line(&mut stdin, "  Select > ")?;
        last_msg.clear();

        match choice.as_str() {
            "1" => last_msg = send_ctrl(&active, ControlMsg::SetDisplayPower { on: false }, "Screen OFF"),
            "2" => last_msg = send_ctrl(&active, ControlMsg::SetDisplayPower { on: true }, "Screen ON"),
            "3" => last_msg = send_ctrl(&active, ControlMsg::RotateDevice, "Rotated"),
            "4" => {
                let _ = send_ctrl(&active, ControlMsg::BackOrScreenOn { action: KeyEventAction::Down }, "Back/Wake");
                last_msg = send_ctrl(&active, ControlMsg::BackOrScreenOn { action: KeyEventAction::Up }, "Back/Wake sent");
            }
            "5" => last_msg = send_ctrl(&active, ControlMsg::ExpandNotificationPanel, "Notification panel opened"),
            "6" => last_msg = send_ctrl(&active, ControlMsg::ExpandSettingsPanel, "Settings panel opened"),
            "7" => last_msg = send_ctrl(&active, ControlMsg::CollapsePanels, "Panels collapsed"),
            "8" => last_msg = send_ctrl(&active, ControlMsg::ResetVideo, "Video reset"),
            "9" => match &active {
                Some(m) => {
                    let prev = m.recording.load(Ordering::Relaxed);
                    m.recording.store(!prev, Ordering::Relaxed);
                    if !prev {
                        *m.recorder_path.lock().unwrap() = Some(PathBuf::from("record.h264"));
                        last_msg = "[ok] Recording STARTED -> record.h264".to_string();
                    } else {
                        last_msg = "[ok] Recording STOPPED.".to_string();
                    }
                }
                None => last_msg = "[warn] No active mirror stream.".to_string(),
            },
            "10" => {
                let dev_adb = AdbClient::with_path(adb.adb_path().to_path_buf(), current_serial);
                match dev_adb.enable_tcpip(5555) {
                    Ok(msg) => {
                        last_msg = match dev_adb.get_device_ip() {
                            Ok(Some(ip)) => format!("[ok] {msg} | Phone IP: {ip}:5555 — unplug USB and select [11]."),
                            _ => format!("[ok] {msg} | Check phone Wi-Fi IP and select [11]."),
                        };
                    }
                    Err(e) => last_msg = format!("[err] {e}"),
                }
            }
            "11" => {
                if let Some(addr) = read_or_back(&mut stdin, "  Phone IP[:Port] (b = Back) > ")? {
                    match adb.connect_wireless(&addr) {
                        Ok(msg) => {
                            last_msg = format!("[ok] {msg}");
                            devices = adb.list_devices().unwrap_or_default();
                        }
                        Err(e) => last_msg = format!("[err] {e}"),
                    }
                }
            }
            "12" => {
                if let Some(addr) = read_or_back(&mut stdin, "  Pair IP:Port (b = Back) > ")? {
                    if let Some(code) = read_or_back(&mut stdin, "  6-digit Code (b = Back) > ")? {
                        match adb.pair_wireless(&addr, &code) {
                            Ok(msg) => last_msg = format!("[ok] {msg}"),
                            Err(e) => last_msg = format!("[err] {e}"),
                        }
                    }
                }
            }
            "13" => {
                if let Some(ref mut m) = active {
                    m.stop();
                }
                active = None;
                last_msg = "[ok] Mirror stopped.".to_string();
            }
            "0" => {
                devices = adb.list_devices().unwrap_or_default();
                if let (Some(dev), Some(ref jar)) = (
                    devices.iter().find(|d| d.state == "device"),
                    &server_jar,
                ) {
                    active = None;
                    match start_native_mirror(&adb, &dev.serial, jar, opts) {
                        Ok(m) => {
                            last_msg = format!("[ok] Connected to {}", m.device_name);
                            active = Some(m);
                        }
                        Err(e) => last_msg = format!("[err] {e}"),
                    }
                } else {
                    last_msg = "[info] No phone found.".to_string();
                }
            }
            "q" | "Q" => break,
            "" => {}
            other => last_msg = format!("[warn] Invalid option '{other}'."),
        }
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn run_auto_mirror(_opts: &Options) -> Result<()> {
    set_console_title("Phone Mirror");
    println!("Phone Mirror is currently Windows-only.");
    Ok(())
}
