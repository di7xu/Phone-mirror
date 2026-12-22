# phone-mirror (v5.2)

Pure Rust rewrite of the **Phone Mirror v5.2 desktop client core**, located alongside the original `scrcpy/` folder.

> Zero external C dependencies (`std` only) — builds directly with `cargo build` / `cargo test` without requiring SDL3 or FFmpeg dev libraries.

## Module Mapping (`scrcpy/app/src/` → `phone-mirror/src/`)

| Rust Module | Original C File(s) | Purpose |
|---|---|---|
| `src/binary.rs` | `util/binary.h` | Big-endian read/write & fixed-point conversions |
| `src/coords.rs` | `coords.h` | `Point`, `Size`, `Position` |
| `src/util.rs` | `util/str.c`, `rand.c`, `acksync.c` | UTF-8 truncation, SCID generator, `AckSync` |
| `src/control_msg.rs` | `control_msg.h`, `control_msg.c` | Full Phone Mirror v5.2 control message serialization (all 23 types) |
| `src/device_msg.rs` | `device_msg.h`, `device_msg.c` | Device message deserialization (clipboard, ACK, UHID output) |
| `src/adb.rs` | `adb/*.c` | ADB binary discovery, device parser (handles spaces in serial), push, reverse/forward, server spawn |
| `src/server.rs` | `server.c` | Server deployment, v5.2 arg builder, TCP tunnel handshake, device metadata reader |
| `src/demuxer.rs` | `demuxer.c` | Codec IDs, 12-byte session header & media packet parser |
| `src/packet_merger.rs` | `packet_merger.c` | SPS/PPS config packet merging onto key frames |
| `src/controller.rs` | `controller.c` | Threaded bounded control message queue with droppable eviction |
| `src/receiver.rs` | `receiver.c` | Threaded device message reader & clipboard ACK notifier |
| `src/clock.rs` | `clock.c` | Stream-to-system clock synchronization |
| `src/fps_counter.rs` | `fps_counter.c` | Per-second rendered/skipped frame counter |
| `src/recorder.rs` | `recorder.c` | Raw elementary stream recorder |
| `src/options.rs` | `options.h` | Runtime configuration options |
| `src/cli.rs` | `cli.c` | Zero-dependency CLI parser |

## Note on Android Server & Live Video Window

- **Android Server (`scrcpy/server/`)**: Runs on the Android device via `app_process` and calls hidden Android Java framework APIs (`SurfaceControl`, `InputManager`, `WindowManager`, etc.), so `phone-mirror` stays 100% wire-compatible with `mirror-server.jar` v5.2.
- **Live GUI Rendering**: This pure-Rust core handles the full protocol, ADB tunnel, stream demuxing, recording, control/receiver threads, and CLI. A live SDL3/wgpu window + FFmpeg decoder can be layered on top as an optional crate feature later.

## Build & Test

```powershell
cd c:\MyProject\Mycreate\Mirror\phone-mirror
cargo test
cargo build --release
```

## Usage

```powershell
# List connected ADB devices
.\target\release\phone-mirror.exe --list-devices

# Connect to a device and record the video stream
.\target\release\phone-mirror.exe --server-jar path\to\mirror-server.jar -r output.h264 --print-fps
```
