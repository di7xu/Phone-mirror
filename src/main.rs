use std::env;
use std::io;
use std::process::ExitCode;
use std::sync::Arc;

use phone_mirror::adb::AdbClient;
use phone_mirror::cli::{help_text, parse_args, CliAction};
use phone_mirror::controller::Controller;
use phone_mirror::demuxer::{read_codec_id, read_stream_item, StreamItem};
use phone_mirror::device_msg::DeviceMsg;
use phone_mirror::error::{Result, MirrorError};
use phone_mirror::fps_counter::FpsCounter;
use phone_mirror::menu::run_auto_mirror;
use phone_mirror::options::Options;
use phone_mirror::receiver::Receiver;
use phone_mirror::recorder::Recorder;
use phone_mirror::server::{ServerSession, APP_VERSION};
use phone_mirror::util::AckSync;

fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return run_auto_mirror(&Options::default());
    }
    let (action, opts) = parse_args(args)?;

    match action {
        CliAction::Help => {
            print!("{}", help_text());
            return Ok(());
        }
        CliAction::Version => {
            println!("phone-mirror {APP_VERSION}");
            return Ok(());
        }
        CliAction::Menu => {
            return run_auto_mirror(&opts);
        }
        CliAction::Run => {}
    }

    let adb = AdbClient::new(opts.serial.clone());

    if opts.list_devices {
        let devices = adb.list_devices()?;
        if devices.is_empty() {
            println!("No ADB devices connected.");
        } else {
            for dev in devices {
                let model = dev.model.unwrap_or_else(|| "unknown".to_string());
                println!("{}\t{}\tmodel:{model}", dev.serial, dev.state);
            }
        }
        return Ok(());
    }

    let server_jar = opts.server_jar.clone().ok_or_else(|| {
        MirrorError::InvalidOption(
            "Missing --server-jar <path-to-mirror-server.jar>. Use --list-devices or --help."
                .to_string(),
        )
    })?;

    println!("[phone-mirror] Starting server from '{}'...", server_jar.display());
    let session = ServerSession::start(adb, &server_jar, &opts)?;
    println!(
        "[phone-mirror] Connected to device '{}' (scid={:08x})",
        session.device_name, session.scid
    );

    let ack_sync = Arc::new(AckSync::new());

    let _controller = if let Some(ref ctrl_sock) = session.control_socket {
        Some(Controller::start(ctrl_sock.try_clone()?))
    } else {
        None
    };

    let _receiver = if let Some(ref ctrl_sock) = session.control_socket {
        Some(Receiver::start(
            ctrl_sock.try_clone()?,
            Arc::clone(&ack_sync),
            |msg| match msg {
                DeviceMsg::Clipboard { text } => {
                    println!("[clipboard] {text}");
                }
                DeviceMsg::AckClipboard { sequence } => {
                    println!("[clipboard] ACK seq={sequence}");
                }
                DeviceMsg::UhidOutput { id, data } => {
                    println!("[uhid] id={id} len={}", data.len());
                }
            },
        ))
    } else {
        None
    };

    let mut recorder = match opts.record_path {
        Some(ref path) => {
            println!("[phone-mirror] Recording video stream to '{}'", path.display());
            Some(Recorder::create(path)?)
        }
        None => None,
    };

    if let Some(ref video_sock) = session.video_socket {
        let mut reader = video_sock.try_clone()?;
        let codec = read_codec_id(&mut reader)?;
        println!("[video] Codec: {}", codec.name());

        let mut fps = FpsCounter::new();
        if opts.print_fps {
            fps.start();
        }

        loop {
            match read_stream_item(&mut reader) {
                Ok(StreamItem::Session(header)) => {
                    println!(
                        "[video] Session {}x{} (client_resized={})",
                        header.width, header.height, header.client_resized
                    );
                }
                Ok(StreamItem::Packet(packet)) => {
                    if let Some(ref mut rec) = recorder {
                        rec.write_packet(&packet)?;
                    }
                    if let Some((rendered, skipped)) = fps.add_rendered_frame() {
                        println!("[video] {rendered} fps ({skipped} skipped)");
                    }
                }
                Err(MirrorError::Io(ref e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    println!("[video] Stream closed.");
                    break;
                }
                Err(e) => return Err(e),
            }
        }
    }

    if let Some(ref mut rec) = recorder {
        rec.flush()?;
        println!(
            "[phone-mirror] Saved {} packets ({} bytes).",
            rec.packets_written(),
            rec.bytes_written()
        );
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
