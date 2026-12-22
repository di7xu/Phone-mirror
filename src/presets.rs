//! Built-in one-click presets and exact Phone Mirror command generator.

#[derive(Debug, Clone)]
pub struct Preset {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub full_cmd: &'static str,
    pub short_cmd: &'static str,
    pub args: &'static [&'static str],
}

pub fn all_presets() -> &'static [Preset] {
    &[
        Preset {
            id: "hq_h265_keyboard",
            title: "High Quality H.265 + Keyboard",
            description: "H.265, max 1920px, 60fps, no audio, physical UHID keyboard.",
            category: "Screen",
            full_cmd: "Phone Mirror --video-codec=h265 --max-size=1920 --max-fps=60 --no-audio --keyboard=uhid",
            short_cmd: "Phone Mirror --video-codec=h265 -m1920 --max-fps=60 --no-audio -K",
            args: &[
                "--video-codec=h265",
                "--max-size=1920",
                "--max-fps=60",
                "--no-audio",
                "--keyboard=uhid",
            ],
        },
        Preset {
            id: "virtual_display_vlc",
            title: "Virtual Display + VLC",
            description: "Launch VLC in a separate 1920x1080 virtual display.",
            category: "Display",
            full_cmd: "Phone Mirror --new-display=1920x1080 --start-app=org.videolan.vlc",
            short_cmd: "Phone Mirror --new-display=1920x1080 --start-app=org.videolan.vlc",
            args: &["--new-display=1920x1080", "--start-app=org.videolan.vlc"],
        },
        Preset {
            id: "flex_display_16m",
            title: "Flex Display 16Mbps (Keep Active)",
            description: "Flex display with VLC, H.265, 16 Mbps bitrate, stays awake.",
            category: "Display",
            full_cmd: "Phone Mirror --new-display -x --keep-active --start-app=org.videolan.vlc --video-codec=h265 -b16M",
            short_cmd: "Phone Mirror --new-display -x --keep-active --start-app=org.videolan.vlc --video-codec=h265 -b16M",
            args: &[
                "--new-display",
                "-x",
                "--keep-active",
                "--start-app=org.videolan.vlc",
                "--video-codec=h265",
                "-b16M",
            ],
        },
        Preset {
            id: "camera_record_mp4",
            title: "Record Camera to MP4 (H.265)",
            description: "1920x1080 rear camera + microphone saved to file.mp4.",
            category: "Camera",
            full_cmd: "Phone Mirror --video-source=camera --video-codec=h265 --camera-size=1920x1080 --record=file.mp4",
            short_cmd: "Phone Mirror --video-source=camera --video-codec=h265 --camera-size=1920x1080 -r file.mp4",
            args: &[
                "--video-source=camera",
                "--video-codec=h265",
                "--camera-size=1920x1080",
                "--record=file.mp4",
            ],
        },
        Preset {
            id: "front_cam_webcam",
            title: "Front Camera as Webcam (Linux)",
            description: "Expose front camera as /dev/video2 with no playback window.",
            category: "Camera",
            full_cmd: "Phone Mirror --video-source=camera --camera-size=1920x1080 --camera-facing=front --v4l2-sink=/dev/video2 --no-playback",
            short_cmd: "Phone Mirror --video-source=camera --camera-size=1920x1080 --camera-facing=front --v4l2-sink=/dev/video2 -N",
            args: &[
                "--video-source=camera",
                "--camera-size=1920x1080",
                "--camera-facing=front",
                "--v4l2-sink=/dev/video2",
                "--no-playback",
            ],
        },
        Preset {
            id: "otg_control",
            title: "OTG Mode (No Mirroring)",
            description: "Control device with PC keyboard & mouse; USB debugging not needed.",
            category: "Control",
            full_cmd: "Phone Mirror --otg",
            short_cmd: "Phone Mirror --otg",
            args: &["--otg"],
        },
        Preset {
            id: "gamepad_uhid",
            title: "Gamepad (UHID)",
            description: "Forward PC gamepads to Android as physical HID controllers.",
            category: "Control",
            full_cmd: "Phone Mirror --gamepad=uhid",
            short_cmd: "Phone Mirror -G",
            args: &["--gamepad=uhid"],
        },
    ]
}

pub fn presets_as_json() -> String {
    let mut out = String::from("[");
    for (i, p) in all_presets().iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"description\":\"{}\",\"category\":\"{}\",\"full_cmd\":\"{}\",\"short_cmd\":\"{}\"}}",
            escape_json(p.id),
            escape_json(p.title),
            escape_json(p.description),
            escape_json(p.category),
            escape_json(p.full_cmd),
            escape_json(p.short_cmd),
        ));
    }
    out.push(']');
    out
}

pub fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
