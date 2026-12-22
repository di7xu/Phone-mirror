use std::io::Cursor;

use phone_mirror::adb::parse_devices;
use phone_mirror::binary::{float_to_i16fp, float_to_u16fp};
use phone_mirror::cli::{parse_args, parse_bit_rate, parse_port_range, CliAction};
use phone_mirror::clock::Clock;
use phone_mirror::control_msg::{
    ControlMsg, CopyKey, KeyEventAction, MotionEventAction, POINTER_ID_MOUSE,
};
use phone_mirror::coords::Position;
use phone_mirror::demuxer::{
    read_codec_id, read_stream_item, CodecId, MediaPacket, StreamItem, PACKET_FLAG_CONFIG,
    PACKET_FLAG_KEY_FRAME,
};
use phone_mirror::device_msg::DeviceMsg;
use phone_mirror::packet_merger::PacketMerger;
use phone_mirror::server::ServerSession;
use phone_mirror::util::utf8_truncation_index;

#[test]
fn test_control_msg_inject_keycode_wire_format() {
    let msg = ControlMsg::InjectKeycode {
        action: KeyEventAction::Down,
        keycode: 0x0000_0004, // AKEYCODE_BACK
        repeat: 0,
        metastate: 0,
    };
    let bytes = msg.serialize();
    assert_eq!(bytes.len(), 14);
    assert_eq!(bytes[0], 0);
    assert_eq!(bytes[1], 0);
    assert_eq!(&bytes[2..6], &[0, 0, 0, 4]);
    assert_eq!(&bytes[6..14], &[0; 8]);
}

#[test]
fn test_control_msg_inject_touch_wire_format() {
    let msg = ControlMsg::InjectTouchEvent {
        action: MotionEventAction::Down,
        pointer_id: POINTER_ID_MOUSE,
        position: Position::new(100, 200, 1080, 1920),
        pressure: 1.0,
        action_button: 1,
        buttons: 1,
    };
    let bytes = msg.serialize();
    assert_eq!(bytes.len(), 32);
    assert_eq!(bytes[0], 2);
    assert_eq!(bytes[1], 0);
    assert_eq!(&bytes[2..10], &u64::MAX.to_be_bytes());
    assert_eq!(&bytes[10..14], &100i32.to_be_bytes());
    assert_eq!(&bytes[14..18], &200i32.to_be_bytes());
    assert_eq!(&bytes[18..20], &1080u16.to_be_bytes());
    assert_eq!(&bytes[20..22], &1920u16.to_be_bytes());
    assert_eq!(&bytes[22..24], &0xFFFFu16.to_be_bytes());
    assert_eq!(&bytes[24..28], &1u32.to_be_bytes());
    assert_eq!(&bytes[28..32], &1u32.to_be_bytes());
}

#[test]
fn test_control_msg_set_clipboard_and_droppable() {
    let msg = ControlMsg::SetClipboard {
        sequence: 42,
        paste: true,
        text: "hello".to_string(),
    };
    let bytes = msg.serialize();
    assert_eq!(bytes[0], 9);
    assert_eq!(&bytes[1..9], &42u64.to_be_bytes());
    assert_eq!(bytes[9], 1);
    assert_eq!(&bytes[10..14], &5u32.to_be_bytes());
    assert_eq!(&bytes[14..], b"hello");
    assert!(!msg.is_droppable());

    let get_cb = ControlMsg::GetClipboard {
        copy_key: CopyKey::Copy,
    };
    assert_eq!(get_cb.serialize(), vec![8, 1]);

    let scroll = ControlMsg::InjectScrollEvent {
        position: Position::new(10, 20, 1080, 1920),
        hscroll: 1.0,
        vscroll: -1.0,
        buttons: 0,
    };
    assert!(scroll.is_droppable());
    assert_eq!(scroll.serialize().len(), 21);
}

#[test]
fn test_device_msg_deserialize() {
    // Clipboard message
    let mut buf = vec![0u8];
    buf.extend_from_slice(&5u32.to_be_bytes());
    buf.extend_from_slice(b"world");
    let (msg, n) = DeviceMsg::deserialize(&buf).unwrap().unwrap();
    assert_eq!(n, 10);
    assert_eq!(
        msg,
        DeviceMsg::Clipboard {
            text: "world".to_string()
        }
    );

    // Partial buffer -> None
    assert!(DeviceMsg::deserialize(&buf[..4]).unwrap().is_none());

    // Ack clipboard
    let mut ack = vec![1u8];
    ack.extend_from_slice(&99u64.to_be_bytes());
    let (msg, n) = DeviceMsg::deserialize(&ack).unwrap().unwrap();
    assert_eq!(n, 9);
    assert_eq!(msg, DeviceMsg::AckClipboard { sequence: 99 });

    // UHID output
    let mut uhid = vec![2u8];
    uhid.extend_from_slice(&7u16.to_be_bytes());
    uhid.extend_from_slice(&3u16.to_be_bytes());
    uhid.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
    let (msg, n) = DeviceMsg::deserialize(&uhid).unwrap().unwrap();
    assert_eq!(n, 8);
    assert_eq!(
        msg,
        DeviceMsg::UhidOutput {
            id: 7,
            data: vec![0xAA, 0xBB, 0xCC]
        }
    );
}

#[test]
fn test_demuxer_session_and_media_packet() {
    let mut stream = Vec::new();
    stream.extend_from_slice(b"h264");
    // Session packet: MSB=1, client_resized=1, 1080x2400
    stream.extend_from_slice(&[0x80, 0x00, 0x00, 0x01]);
    stream.extend_from_slice(&1080u32.to_be_bytes());
    stream.extend_from_slice(&2400u32.to_be_bytes());
    // Config packet
    let cfg_flags = PACKET_FLAG_CONFIG;
    stream.extend_from_slice(&cfg_flags.to_be_bytes());
    stream.extend_from_slice(&4u32.to_be_bytes());
    stream.extend_from_slice(&[0, 0, 0, 1]);
    // Key frame packet
    let kf_flags = PACKET_FLAG_KEY_FRAME | 12345u64;
    stream.extend_from_slice(&kf_flags.to_be_bytes());
    stream.extend_from_slice(&3u32.to_be_bytes());
    stream.extend_from_slice(&[9, 8, 7]);

    let mut cursor = Cursor::new(stream);
    assert_eq!(read_codec_id(&mut cursor).unwrap(), CodecId::H264);

    match read_stream_item(&mut cursor).unwrap() {
        StreamItem::Session(s) => {
            assert_eq!(s.width, 1080);
            assert_eq!(s.height, 2400);
            assert!(s.client_resized);
        }
        other => panic!("Expected session header, got {other:?}"),
    }

    let cfg = match read_stream_item(&mut cursor).unwrap() {
        StreamItem::Packet(p) => p,
        other => panic!("Expected config packet, got {other:?}"),
    };
    assert!(cfg.is_config);
    assert_eq!(cfg.pts, None);

    let mut kf = match read_stream_item(&mut cursor).unwrap() {
        StreamItem::Packet(p) => p,
        other => panic!("Expected keyframe packet, got {other:?}"),
    };
    assert!(kf.is_key_frame);
    assert_eq!(kf.pts, Some(12345));

    let mut merger = PacketMerger::new();
    let mut cfg_clone = cfg.clone();
    merger.merge(&mut cfg_clone);
    merger.merge(&mut kf);
    assert_eq!(kf.data, vec![0, 0, 0, 1, 9, 8, 7]);
}

#[test]
fn test_adb_parser_handles_spaces_in_serial() {
    let output = "\
List of devices attached
* daemon not running; starting now at tcp:5037
emulator-5554\tdevice product:sdk model:Pixel_8 transport_id:1
my device serial\tunauthorized usb:1-2 model:TestPhone
";
    let devices = parse_devices(output);
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].serial, "emulator-5554");
    assert_eq!(devices[0].state, "device");
    assert_eq!(devices[0].model.as_deref(), Some("Pixel_8"));
    assert_eq!(devices[1].serial, "my device serial");
    assert_eq!(devices[1].state, "unauthorized");
    assert_eq!(devices[1].model.as_deref(), Some("TestPhone"));
}

#[test]
fn test_cli_helpers_and_args() {
    assert_eq!(parse_bit_rate("8M").unwrap(), 8_000_000);
    assert_eq!(parse_bit_rate("500K").unwrap(), 500_000);
    assert_eq!(parse_port_range("27183:27190").unwrap(), (27183, 27190));

    let (action, opts) = parse_args(vec![
        "--serial".into(),
        "ABC123".into(),
        "-m".into(),
        "1280".into(),
        "-b".into(),
        "4M".into(),
        "--no-audio".into(),
        "--print-fps".into(),
    ])
    .unwrap();
    assert_eq!(action, CliAction::Run);
    assert_eq!(opts.serial.as_deref(), Some("ABC123"));
    assert_eq!(opts.max_size, Some(1280));
    assert_eq!(opts.video_bit_rate, Some(4_000_000));
    assert!(!opts.audio);
    assert!(opts.print_fps);
}

#[test]
fn test_binary_utf8_clock_and_server_meta() {
    assert_eq!(float_to_u16fp(0.0), 0);
    assert_eq!(float_to_u16fp(1.0), 0xFFFF);
    assert_eq!(float_to_i16fp(0.0), 0);
    assert_eq!(float_to_i16fp(1.0), 0x7FFF);
    assert_eq!(float_to_i16fp(-1.0), -0x8000);

    // Multi-byte UTF-8 truncation (₹ is 3 bytes)
    let rupee = "₹₹";
    assert_eq!(utf8_truncation_index(rupee, 4), 3);

    // Clock sync
    let mut clock = Clock::new(4);
    clock.update(1000, 500);
    assert_eq!(clock.offset(), 500);
    assert_eq!(clock.to_system_time(200), 700);

    // Server 64-byte device metadata
    let mut meta = [0u8; 64];
    meta[..7].copy_from_slice(b"Pixel 9");
    let mut cursor = Cursor::new(meta);
    assert_eq!(ServerSession::read_device_meta(&mut cursor).unwrap(), "Pixel 9");
}

#[test]
fn test_media_packet_empty_merger_passthrough() {
    let mut merger = PacketMerger::new();
    let mut pkt = MediaPacket {
        pts: Some(100),
        is_config: false,
        is_key_frame: true,
        data: vec![1, 2, 3],
    };
    merger.merge(&mut pkt);
    assert_eq!(pkt.data, vec![1, 2, 3]);
}

#[test]
fn test_presets_and_ui_flags() {
    use phone_mirror::presets::{all_presets, presets_as_json};

    let presets = all_presets();
    assert_eq!(presets.len(), 7);
    assert_eq!(presets[0].id, "hq_h265_keyboard");
    assert!(presets[0].short_cmd.contains("-m1920"));
    assert!(presets[6].short_cmd.contains("-G"));

    let json = presets_as_json();
    assert!(json.starts_with('[') && json.ends_with(']'));
    assert!(json.contains("virtual_display_vlc"));
    assert!(json.contains("otg_control"));

    let (action_menu, _) = parse_args(vec!["--menu".into()]).unwrap();
    assert_eq!(action_menu, CliAction::Menu);
}

#[test]
fn test_wireless_adb_helpers() {
    use phone_mirror::adb::{normalize_adb_addr, parse_device_ip};

    assert_eq!(
        normalize_adb_addr("192.168.1.42", 5555).unwrap(),
        "192.168.1.42:5555"
    );
    assert_eq!(
        normalize_adb_addr("192.168.1.42:40123", 5555).unwrap(),
        "192.168.1.42:40123"
    );
    assert!(normalize_adb_addr("   ", 5555).is_err());

    let route = "192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.42\n";
    assert_eq!(parse_device_ip(route).as_deref(), Some("192.168.1.42"));

    let addr = "    inet 127.0.0.1/8 scope host lo\n    inet 10.0.0.15/24 brd 10.0.0.255 scope global wlan0\n";
    assert_eq!(parse_device_ip(addr).as_deref(), Some("10.0.0.15"));
}

#[cfg(windows)]
#[test]
fn test_embedded_adb_extracts_and_runs() {
    use phone_mirror::embedded_adb::{embedded_size_bytes, ensure_extracted, ensure_server_extracted};

    assert!(embedded_size_bytes() > 8_000_000);
    let adb_path = ensure_extracted().expect("embedded adb should extract on Windows");
    let dir = adb_path.parent().unwrap();
    assert!(adb_path.exists());
    assert!(dir.join("AdbWinApi.dll").exists());
    assert!(dir.join("AdbWinUsbApi.dll").exists());
    assert!(ensure_server_extracted()
        .expect("embedded mirror-server should extract")
        .exists());
}
