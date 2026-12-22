//! Single-process native Rust mirror engine:
//! `ServerSession` -> `Demuxer` -> `PacketMerger` -> `openh264` -> `NativeWindow` (Win32)
//! Zero external mirror binary, zero SDL3.dll, zero FFmpeg DLLs!

#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use openh264::decoder::Decoder;
#[cfg(windows)]
use openh264::formats::YUVSource;

#[cfg(windows)]
use crate::adb::AdbClient;
#[cfg(windows)]
use crate::controller::{Controller, ControllerHandle};
#[cfg(windows)]
use crate::demuxer::{read_codec_id, read_stream_item, CodecId, StreamItem};
#[cfg(windows)]
use crate::device_msg::DeviceMsg;
#[cfg(windows)]
use crate::error::{Result, MirrorError};
#[cfg(windows)]
use crate::fps_counter::FpsCounter;
#[cfg(windows)]
use crate::native_window::{NativeWindow, SharedFrame};
#[cfg(windows)]
use crate::options::Options;
#[cfg(windows)]
use crate::packet_merger::PacketMerger;
#[cfg(windows)]
use crate::receiver::Receiver;
#[cfg(windows)]
use crate::recorder::Recorder;
#[cfg(windows)]
use crate::server::ServerSession;
#[cfg(windows)]
use crate::util::AckSync;

#[cfg(windows)]
pub struct NativeMirror {
    pub device_name: String,
    pub serial: String,
    pub controller: Option<ControllerHandle>,
    pub recording: Arc<AtomicBool>,
    pub recorder_path: Arc<Mutex<Option<PathBuf>>>,
    running: Arc<AtomicBool>,
    _session: ServerSession,
    _ctrl: Option<Controller>,
    _recv: Option<Receiver>,
}

#[cfg(windows)]
impl NativeMirror {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

#[cfg(windows)]
impl Drop for NativeMirror {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Fast integer YUV420p -> BGRA32 conversion directly into `dst`.
#[cfg(windows)]
fn yuv420_to_bgra(yuv: &impl YUVSource, dst: &mut Vec<u8>) -> (u32, u32) {
    let (w, h) = yuv.dimensions();
    let (y_stride, u_stride, v_stride) = yuv.strides();
    let y_plane = yuv.y();
    let u_plane = yuv.u();
    let v_plane = yuv.v();

    let needed = w * h * 4;
    if dst.len() != needed {
        dst.resize(needed, 255);
    }

    for row in 0..h {
        let y_row = row * y_stride;
        let uv_row_u = (row >> 1) * u_stride;
        let uv_row_v = (row >> 1) * v_stride;
        let out_row = row * w * 4;

        for col in 0..w {
            let y = y_plane[y_row + col] as i32;
            let u = u_plane[uv_row_u + (col >> 1)] as i32 - 128;
            let v = v_plane[uv_row_v + (col >> 1)] as i32 - 128;

            // Fixed-point BT.601 YUV -> RGB
            let c = (y - 16).max(0) * 298;
            let r = ((c + 409 * v + 128) >> 8).clamp(0, 255) as u8;
            let g = ((c - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
            let b = ((c + 516 * u + 128) >> 8).clamp(0, 255) as u8;

            let idx = out_row + col * 4;
            dst[idx] = b;
            dst[idx + 1] = g;
            dst[idx + 2] = r;
            dst[idx + 3] = 255;
        }
    }

    (w as u32, h as u32)
}

#[cfg(windows)]
pub fn start_native_mirror(
    adb: &AdbClient,
    serial: &str,
    server_jar: &Path,
    opts: &Options,
) -> Result<NativeMirror> {
    let mut native_opts = opts.clone();
    // Use H.264 for pure-Rust OpenH264 decoding and disable audio for minimal latency.
    native_opts.video_codec = "h264".to_string();
    native_opts.audio = false;
    // Keep sharp resolution: max_size applies to the LONGEST edge!
    // (1080 would shrink a 1080x2392 phone down to 488x1080 = blurry!)
    if native_opts.max_size.is_none() {
        native_opts.max_size = Some(1920);
    }
    if native_opts.video_bit_rate.is_none() {
        native_opts.video_bit_rate = Some(12_000_000);
    }

    let dev_adb = AdbClient::with_path(adb.adb_path().to_path_buf(), Some(serial.to_string()));
    let session = ServerSession::start(dev_adb, server_jar, &native_opts)?;
    let device_name = session.device_name.clone();

    let ack_sync = Arc::new(AckSync::new());

    let (ctrl_thread, ctrl_handle) = if let Some(ref sock) = session.control_socket {
        let ctrl = Controller::start(sock.try_clone()?);
        let h = ctrl.handle();
        (Some(ctrl), Some(h))
    } else {
        (None, None)
    };

    let recv_thread = if let Some(ref sock) = session.control_socket {
        Some(Receiver::start(
            sock.try_clone()?,
            Arc::clone(&ack_sync),
            |msg| match msg {
                DeviceMsg::Clipboard { text } => println!("\n[clipboard] {text}"),
                DeviceMsg::AckClipboard { sequence } => println!("\n[clipboard] ACK seq={sequence}"),
                DeviceMsg::UhidOutput { id, data } => {
                    println!("\n[uhid] id={id} len={}", data.len())
                }
            },
        ))
    } else {
        None
    };

    let running = Arc::new(AtomicBool::new(true));
    let recording = Arc::new(AtomicBool::new(native_opts.record_path.is_some()));
    let recorder_path = Arc::new(Mutex::new(native_opts.record_path.clone()));

    let shared_frame = Arc::new(Mutex::new(SharedFrame {
        width: 0,
        height: 0,
        bgra: Vec::new(),
        dirty: false,
    }));

    let dev_size = Arc::new(Mutex::new((540u16, 1200u16)));

    // Thread 1: Native Win32 window + mouse/touch/scroll loop
    {
        let win_frame = Arc::clone(&shared_frame);
        let win_ctrl = ctrl_handle.clone();
        let win_running = Arc::clone(&running);
        let win_size = Arc::clone(&dev_size);
        let title = format!("Phone Mirror — {device_name}");

        thread::spawn(move || {
            let Some(mut win) = NativeWindow::open(&title, 420, 900, win_ctrl, win_frame) else {
                eprintln!("[err] Failed to create native Win32 window.");
                win_running.store(false, Ordering::Relaxed);
                return;
            };

            while win_running.load(Ordering::Relaxed) {
                if let Ok((w, h)) = win_size.lock().map(|g| *g) {
                    win.set_device_size(w, h);
                }
                if !win.pump_and_present() {
                    win_running.store(false, Ordering::Relaxed);
                    break;
                }
                thread::sleep(Duration::from_millis(2));
            }
        });
    }

    // Thread 2: Demuxer + OpenH264 decoder + YUV->BGRA + optional recorder
    if let Some(ref video_sock) = session.video_socket {
        let mut reader = video_sock.try_clone()?;
        let dec_frame = Arc::clone(&shared_frame);
        let dec_running = Arc::clone(&running);
        let dec_size = Arc::clone(&dev_size);
        let rec_flag = Arc::clone(&recording);
        let rec_path = Arc::clone(&recorder_path);
        let print_fps = native_opts.print_fps;

        thread::spawn(move || {
            let codec = match read_codec_id(&mut reader) {
                Ok(c) => c,
                Err(_) => {
                    dec_running.store(false, Ordering::Relaxed);
                    return;
                }
            };
            if codec != CodecId::H264 {
                eprintln!("[err] Native Rust decoder currently supports H.264 (got {}).", codec.name());
                dec_running.store(false, Ordering::Relaxed);
                return;
            }

            let mut decoder = match Decoder::new() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("[err] OpenH264 init failed: {e}");
                    dec_running.store(false, Ordering::Relaxed);
                    return;
                }
            };

            let mut merger = PacketMerger::new();
            let mut fps = FpsCounter::new();
            if print_fps {
                fps.start();
            }
            let mut recorder: Option<Recorder> = None;

            while dec_running.load(Ordering::Relaxed) {
                match read_stream_item(&mut reader) {
                    Ok(StreamItem::Session(h)) => {
                        if let Ok(mut s) = dec_size.lock() {
                            *s = (h.width as u16, h.height as u16);
                        }
                    }
                    Ok(StreamItem::Packet(mut pkt)) => {
                        merger.merge(&mut pkt);

                        if rec_flag.load(Ordering::Relaxed) {
                            if recorder.is_none() {
                                let path = rec_path
                                    .lock()
                                    .unwrap()
                                    .clone()
                                    .unwrap_or_else(|| PathBuf::from("record.h264"));
                                if let Ok(r) = Recorder::create(&path) {
                                    recorder = Some(r);
                                }
                            }
                            if let Some(ref mut r) = recorder {
                                let _ = r.write_packet(&pkt);
                            }
                        } else if let Some(mut r) = recorder.take() {
                            let _ = r.flush();
                        }

                        if pkt.is_config {
                            continue;
                        }

                        if let Ok(Some(yuv)) = decoder.decode(&pkt.data) {
                            if let Ok(mut frame) = dec_frame.lock() {
                                let (w, h) = yuv420_to_bgra(&yuv, &mut frame.bgra);
                                frame.width = w;
                                frame.height = h;
                                frame.dirty = true;
                            }
                            if let Some((rendered, skipped)) = fps.add_rendered_frame() {
                                println!("[native-rs] {rendered} fps ({skipped} skipped)");
                            }
                        }
                    }
                    Err(MirrorError::Io(ref e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                        break;
                    }
                    Err(_) => break,
                }
            }

            if let Some(mut r) = recorder.take() {
                let _ = r.flush();
            }
            dec_running.store(false, Ordering::Relaxed);
        });
    }

    Ok(NativeMirror {
        device_name,
        serial: serial.to_string(),
        controller: ctrl_handle,
        recording,
        recorder_path,
        running,
        _session: session,
        _ctrl: ctrl_thread,
        _recv: recv_thread,
    })
}
