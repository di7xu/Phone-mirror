//! Clean, zero-lag GPU (D3D11VA) terminal launcher & live numbered menu for Phone Mirror.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::adb::{AdbClient, AdbDevice};
use crate::embedded_adb::ensure_gpu_engine_extracted;
use crate::error::Result;
use crate::options::Options;
use crate::presets::all_presets;

const GITHUB_URL: &str = "https://github.com/di7xu/Phone-mirror";
const PROFILE_URL: &str = "https://github.com/di7xu";

struct ActiveMirror {
    label: String,
    serial: String,
    child: Child,
}

impl ActiveMirror {
    fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for ActiveMirror {
    fn drop(&mut self) {
        self.stop();
    }
}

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

fn spawn_gpu_mirror(
    engine_exe: &Path,
    serial: Option<&str>,
    model: Option<&str>,
    extra_args: &[&str],
    label: &str,
) -> Result<ActiveMirror> {
    let mut cmd = Command::new(engine_exe);
    let is_otg = extra_args.iter().any(|a| *a == "--otg");
    if !is_otg {
        if let Some(s) = serial {
            cmd.arg("-s").arg(s);
        }
    }
    let title = match model {
        Some(m) if !m.is_empty() => format!("Phone Mirror — {m}"),
        _ => "Phone Mirror".to_string(),
    };
    cmd.arg("--window-title").arg(&title);
    for arg in extra_args {
        cmd.arg(arg);
    }
    // Silence noisy child stdout; keep stderr piped to a temp file so we can report real errors if startup fails.
    let err_log = std::env::temp_dir().join("phone_mirror_engine_err.log");
    let stderr_cfg = std::fs::File::create(&err_log)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    cmd.stdout(Stdio::null()).stderr(stderr_cfg);
    let mut child = cmd.spawn()?;

    // Brief check to catch immediate startup failures (bad flags, missing OTG device, etc.)
    thread::sleep(Duration::from_millis(300));
    if let Ok(Some(status)) = child.try_wait() {
        let details = std::fs::read_to_string(&err_log)
            .unwrap_or_default()
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("engine exited immediately")
            .trim()
            .to_string();
        return Err(crate::error::MirrorError::Adb(format!(
            "{label} failed ({status}): {details}"
        )));
    }

    Ok(ActiveMirror {
        label: label.to_string(),
        serial: serial.unwrap_or("OTG").to_string(),
        child,
    })
}

fn start_or_restart(
    active: &mut Option<ActiveMirror>,
    engine_exe: Option<&Path>,
    serial: Option<&str>,
    model: Option<&str>,
    args: &[&str],
    label: &str,
) -> String {
    let Some(exe) = engine_exe else {
        return "[err] GPU engine could not be extracted.".to_string();
    };
    if let Some(ref mut prev) = active {
        prev.stop();
        // Give ADB / device server a moment to release the previous socket cleanly.
        thread::sleep(Duration::from_millis(250));
    }
    *active = None;
    match spawn_gpu_mirror(exe, serial, model, args, label) {
        Ok(m) => {
            *active = Some(m);
            format!("[ok] Started {label}")
        }
        Err(e) => format!("[err] {e}"),
    }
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
    println!("  [4]  OTG Control (No USB Debugging)");
    println!("  [q]  Quit");
    println!("  --------------------------------------------------");
    if !last_msg.is_empty() {
        println!("  {last_msg}");
        println!("  --------------------------------------------------");
    }
}

fn print_menu(active: &mut Option<ActiveMirror>, devices: &[AdbDevice], last_msg: &str) {
    print_banner();
    let running_info = active.as_mut().and_then(|m| {
        if m.is_running() {
            Some((m.label.clone(), m.serial.clone()))
        } else {
            None
        }
    });
    match running_info {
        Some((label, serial)) => {
            println!("  Status  : LIVE -> {label} ({serial})");
        }
        None => {
            *active = None;
            println!("  Status  : Stopped");
        }
    }
    print_devices(devices);
    println!("  --------------------------------------------------");
    println!("  [1]  Normal Mirror (GPU, Zero Lag)");
    println!("  [2]  Mirror + Screen OFF + Stay Awake (-S -w)");
    println!("  [3]  Smooth 60fps H.265 + No Audio + Keyboard");
    println!("  [4]  Virtual Display 1080p + VLC");
    println!("  [5]  Flex Display 16Mbps H.265 (Keep Active)");
    println!("  [6]  Record Camera 1080p (H.265 MP4)");
    println!("  [7]  Record Screen (MP4)");
    println!("  [8]  Gamepad Mode (UHID)");
    println!("  [9]  OTG Control (No Mirror, No USB Debugging)");
    println!("  --------------------------------------------------");
    println!("  [10] Go Wireless (USB -> Wi-Fi 5555)");
    println!("  [11] Connect Wireless (IP:Port)");
    println!("  [12] Pair Android 11+ (No USB)");
    println!("  [13] Stop Mirror Window");
    println!("  --------------------------------------------------");
    println!("  [0]  Refresh Devices");
    println!("  [q]  Quit");
    println!("  --------------------------------------------------");
    if !last_msg.is_empty() {
        println!("  {last_msg}");
        println!("  --------------------------------------------------");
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
    input.is_empty()
        || input.eq_ignore_ascii_case("b")
        || input.eq_ignore_ascii_case("back")
        || input == "0"
}

fn read_or_back(stdin: &mut impl BufRead, prompt: &str) -> io::Result<Option<String>> {
    let val = read_line(stdin, prompt)?;
    if is_back(&val) {
        Ok(None)
    } else {
        Ok(Some(val))
    }
}

pub fn run_auto_mirror(opts: &Options) -> Result<()> {
    set_console_title("Phone Mirror");

    let adb = AdbClient::new(opts.serial.clone());
    let engine_exe = ensure_gpu_engine_extracted();
    let mut active: Option<ActiveMirror> = None;

    let mut devices = adb.list_devices().unwrap_or_default();
    let mut last_msg = String::new();

    if let Some(dev) = devices.iter().find(|d| d.state == "device") {
        let target = opts.serial.as_deref().unwrap_or(&dev.serial);
        last_msg = start_or_restart(
            &mut active,
            engine_exe.as_deref(),
            Some(target),
            dev.model.as_deref(),
            &[],
            "Normal Mirror",
        );
    }

    let stdin_raw = io::stdin();
    let mut stdin = stdin_raw.lock();
    let presets = all_presets();

    loop {
        let has_phone = active.as_mut().map(|m| m.is_running()).unwrap_or(false)
            || devices.iter().any(|d| d.state == "device");

        if !has_phone {
            print_waiting_menu(&devices, &last_msg);
            let choice = read_line(&mut stdin, "  Select > ")?;
            last_msg.clear();
            match choice.as_str() {
                "1" | "0" => {
                    devices = adb.list_devices().unwrap_or_default();
                    if let Some(dev) = devices.iter().find(|d| d.state == "device") {
                        let target = opts.serial.as_deref().unwrap_or(&dev.serial);
                        last_msg = start_or_restart(
                            &mut active,
                            engine_exe.as_deref(),
                            Some(target),
                            dev.model.as_deref(),
                            &[],
                            "Normal Mirror",
                        );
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
                                devices = adb.list_devices().unwrap_or_default();
                                if let Some(dev) = devices.iter().find(|d| d.state == "device") {
                                    last_msg = start_or_restart(
                                        &mut active,
                                        engine_exe.as_deref(),
                                        Some(&dev.serial),
                                        dev.model.as_deref(),
                                        &[],
                                        "Wireless Mirror",
                                    );
                                } else {
                                    last_msg = format!("[ok] {msg}");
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
                "4" => {
                    last_msg = start_or_restart(
                        &mut active,
                        engine_exe.as_deref(),
                        None,
                        None,
                        &["--otg"],
                        "OTG Mode",
                    );
                }
                "q" | "Q" => break,
                "" => {}
                other => last_msg = format!("[warn] Invalid option '{other}'."),
            }
            continue;
        }

        let current_dev = devices.iter().find(|d| d.state == "device").cloned();
        let current_serial = current_dev.as_ref().map(|d| d.serial.as_str());
        let current_model = current_dev.as_ref().and_then(|d| d.model.as_deref());

        print_menu(&mut active, &devices, &last_msg);
        let choice = read_line(&mut stdin, "  Select > ")?;
        last_msg.clear();

        match choice.as_str() {
            "1" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    &[],
                    "Normal Mirror",
                );
            }
            "2" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    &["-S", "-w"],
                    "Mirror + Screen OFF",
                );
            }
            "3" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    presets[0].args,
                    presets[0].title,
                );
            }
            "4" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    presets[1].args,
                    presets[1].title,
                );
            }
            "5" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    presets[2].args,
                    presets[2].title,
                );
            }
            "6" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    presets[3].args,
                    presets[3].title,
                );
            }
            "7" => {
                if let Some(raw) = read_or_back(&mut stdin, "  Filename e.g. screen.mp4 (b = Back) > ")? {
                    let fname = if raw.contains('.') {
                        raw
                    } else {
                        format!("{raw}.mp4")
                    };
                    last_msg = start_or_restart(
                        &mut active,
                        engine_exe.as_deref(),
                        current_serial,
                        current_model,
                        &["-r", &fname],
                        "Record Screen",
                    );
                }
            }
            "8" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    current_serial,
                    current_model,
                    presets[6].args,
                    presets[6].title,
                );
            }
            "9" => {
                last_msg = start_or_restart(
                    &mut active,
                    engine_exe.as_deref(),
                    None,
                    None,
                    presets[5].args,
                    presets[5].title,
                );
            }
            "10" => {
                let dev_adb = AdbClient::with_path(
                    adb.adb_path().to_path_buf(),
                    current_serial.map(str::to_string),
                );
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
                last_msg = "[ok] Devices refreshed.".to_string();
            }
            "q" | "Q" => break,
            "" => {}
            other => last_msg = format!("[warn] Invalid option '{other}'."),
        }
    }

    Ok(())
}
