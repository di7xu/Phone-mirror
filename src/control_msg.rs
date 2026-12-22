//! Control message types and binary serialization.
//! 100% wire-compatible with `app/src/control_msg.h` and `app/src/control_msg.c` (Phone Mirror v5.2).

use crate::binary::{float_to_i16fp, float_to_u16fp, write_i32_be, write_u16_be, write_u32_be, write_u64_be};
use crate::coords::Position;
use crate::util::utf8_truncation_index;

pub const CONTROL_MSG_MAX_SIZE: usize = 1 << 18; // 256 KiB
pub const INJECT_TEXT_MAX_LENGTH: usize = 300;
pub const CLIPBOARD_TEXT_MAX_LENGTH: usize = CONTROL_MSG_MAX_SIZE - 14;
pub const SCAN_FILE_PATH_MAX_LENGTH: usize = 256;

pub const POINTER_ID_MOUSE: u64 = u64::MAX; // -1
pub const POINTER_ID_GENERIC_FINGER: u64 = u64::MAX - 1; // -2
pub const POINTER_ID_VIRTUAL_FINGER: u64 = u64::MAX - 2; // -3

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum KeyEventAction {
    Down = 0,
    Up = 1,
    Multiple = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MotionEventAction {
    Down = 0,
    Up = 1,
    Move = 2,
    Cancel = 3,
    Outside = 4,
    PointerDown = 5,
    PointerUp = 6,
    HoverMove = 7,
    Scroll = 8,
    HoverEnter = 9,
    HoverExit = 10,
    ButtonPress = 11,
    ButtonRelease = 12,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CopyKey {
    None = 0,
    Copy = 1,
    Cut = 2,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlMsg {
    InjectKeycode {
        action: KeyEventAction,
        keycode: u32,
        repeat: u32,
        metastate: u32,
    },
    InjectText {
        text: String,
    },
    InjectTouchEvent {
        action: MotionEventAction,
        pointer_id: u64,
        position: Position,
        pressure: f32,
        action_button: u32,
        buttons: u32,
    },
    InjectScrollEvent {
        position: Position,
        hscroll: f32,
        vscroll: f32,
        buttons: u32,
    },
    BackOrScreenOn {
        action: KeyEventAction,
    },
    ExpandNotificationPanel,
    ExpandSettingsPanel,
    CollapsePanels,
    GetClipboard {
        copy_key: CopyKey,
    },
    SetClipboard {
        sequence: u64,
        paste: bool,
        text: String,
    },
    SetDisplayPower {
        on: bool,
    },
    RotateDevice,
    UhidCreate {
        id: u16,
        vendor_id: u16,
        product_id: u16,
        name: String,
        report_desc: Vec<u8>,
    },
    UhidInput {
        id: u16,
        data: Vec<u8>,
    },
    UhidDestroy {
        id: u16,
    },
    OpenHardKeyboardSettings,
    StartApp {
        name: String,
    },
    ResetVideo,
    CameraSetTorch {
        on: bool,
    },
    CameraZoomIn,
    CameraZoomOut,
    ResizeDisplay {
        width: u16,
        height: u16,
    },
    ScanFile {
        path: String,
    },
}

fn write_position(buf: &mut [u8], pos: &Position) {
    write_i32_be(&mut buf[0..4], pos.point.x);
    write_i32_be(&mut buf[4..8], pos.point.y);
    write_u16_be(&mut buf[8..10], pos.screen_size.width);
    write_u16_be(&mut buf[10..12], pos.screen_size.height);
}

fn write_string_u32(out: &mut Vec<u8>, s: &str, max_len: usize) {
    let n = utf8_truncation_index(s, max_len);
    out.extend_from_slice(&(n as u32).to_be_bytes());
    out.extend_from_slice(&s.as_bytes()[..n]);
}

fn write_string_u8(out: &mut Vec<u8>, s: &str, max_len: usize) {
    let n = utf8_truncation_index(s, max_len.min(0xFF));
    out.push(n as u8);
    out.extend_from_slice(&s.as_bytes()[..n]);
}

impl ControlMsg {
    /// Returns the Phone Mirror v5.2 wire message type ID.
    pub fn type_id(&self) -> u8 {
        match self {
            ControlMsg::InjectKeycode { .. } => 0,
            ControlMsg::InjectText { .. } => 1,
            ControlMsg::InjectTouchEvent { .. } => 2,
            ControlMsg::InjectScrollEvent { .. } => 3,
            ControlMsg::BackOrScreenOn { .. } => 4,
            ControlMsg::ExpandNotificationPanel => 5,
            ControlMsg::ExpandSettingsPanel => 6,
            ControlMsg::CollapsePanels => 7,
            ControlMsg::GetClipboard { .. } => 8,
            ControlMsg::SetClipboard { .. } => 9,
            ControlMsg::SetDisplayPower { .. } => 10,
            ControlMsg::RotateDevice => 11,
            ControlMsg::UhidCreate { .. } => 12,
            ControlMsg::UhidInput { .. } => 13,
            ControlMsg::UhidDestroy { .. } => 14,
            ControlMsg::OpenHardKeyboardSettings => 15,
            ControlMsg::StartApp { .. } => 16,
            ControlMsg::ResetVideo => 17,
            ControlMsg::CameraSetTorch { .. } => 18,
            ControlMsg::CameraZoomIn => 19,
            ControlMsg::CameraZoomOut => 20,
            ControlMsg::ResizeDisplay { .. } => 21,
            ControlMsg::ScanFile { .. } => 22,
        }
    }

    /// Whether the message can safely be dropped when the controller queue is full.
    /// Mirrors `sc_control_msg_is_droppable`.
    pub fn is_droppable(&self) -> bool {
        match self {
            ControlMsg::InjectTouchEvent {
                action: MotionEventAction::Move | MotionEventAction::HoverMove,
                ..
            } => true,
            ControlMsg::InjectScrollEvent { .. } => true,
            _ => false,
        }
    }

    /// Serialize this control message into its exact big-endian wire format.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        out.push(self.type_id());

        match self {
            ControlMsg::InjectKeycode {
                action,
                keycode,
                repeat,
                metastate,
            } => {
                out.push(*action as u8);
                let mut tail = [0u8; 12];
                write_u32_be(&mut tail[0..4], *keycode);
                write_u32_be(&mut tail[4..8], *repeat);
                write_u32_be(&mut tail[8..12], *metastate);
                out.extend_from_slice(&tail);
            }
            ControlMsg::InjectText { text } => {
                write_string_u32(&mut out, text, INJECT_TEXT_MAX_LENGTH);
            }
            ControlMsg::InjectTouchEvent {
                action,
                pointer_id,
                position,
                pressure,
                action_button,
                buttons,
            } => {
                out.push(*action as u8);
                let mut body = [0u8; 30];
                write_u64_be(&mut body[0..8], *pointer_id);
                write_position(&mut body[8..20], position);
                write_u16_be(&mut body[20..22], float_to_u16fp(*pressure));
                write_u32_be(&mut body[22..26], *action_button);
                write_u32_be(&mut body[26..30], *buttons);
                out.extend_from_slice(&body);
            }
            ControlMsg::InjectScrollEvent {
                position,
                hscroll,
                vscroll,
                buttons,
            } => {
                let mut body = [0u8; 20];
                write_position(&mut body[0..12], position);
                let h_norm = (hscroll / 16.0).clamp(-1.0, 1.0);
                let v_norm = (vscroll / 16.0).clamp(-1.0, 1.0);
                write_u16_be(&mut body[12..14], float_to_i16fp(h_norm) as u16);
                write_u16_be(&mut body[14..16], float_to_i16fp(v_norm) as u16);
                write_u32_be(&mut body[16..20], *buttons);
                out.extend_from_slice(&body);
            }
            ControlMsg::BackOrScreenOn { action } => {
                out.push(*action as u8);
            }
            ControlMsg::GetClipboard { copy_key } => {
                out.push(*copy_key as u8);
            }
            ControlMsg::SetClipboard {
                sequence,
                paste,
                text,
            } => {
                let mut seq = [0u8; 8];
                write_u64_be(&mut seq, *sequence);
                out.extend_from_slice(&seq);
                out.push(if *paste { 1 } else { 0 });
                write_string_u32(&mut out, text, CLIPBOARD_TEXT_MAX_LENGTH);
            }
            ControlMsg::SetDisplayPower { on } => {
                out.push(if *on { 1 } else { 0 });
            }
            ControlMsg::UhidCreate {
                id,
                vendor_id,
                product_id,
                name,
                report_desc,
            } => {
                out.extend_from_slice(&id.to_be_bytes());
                out.extend_from_slice(&vendor_id.to_be_bytes());
                out.extend_from_slice(&product_id.to_be_bytes());
                write_string_u8(&mut out, name, 127);
                out.extend_from_slice(&(report_desc.len() as u16).to_be_bytes());
                out.extend_from_slice(report_desc);
            }
            ControlMsg::UhidInput { id, data } => {
                out.extend_from_slice(&id.to_be_bytes());
                out.extend_from_slice(&(data.len() as u16).to_be_bytes());
                out.extend_from_slice(data);
            }
            ControlMsg::UhidDestroy { id } => {
                out.extend_from_slice(&id.to_be_bytes());
            }
            ControlMsg::StartApp { name } => {
                write_string_u8(&mut out, name, 255);
            }
            ControlMsg::CameraSetTorch { on } => {
                out.push(if *on { 1 } else { 0 });
            }
            ControlMsg::ResizeDisplay { width, height } => {
                out.extend_from_slice(&width.to_be_bytes());
                out.extend_from_slice(&height.to_be_bytes());
            }
            ControlMsg::ScanFile { path } => {
                write_string_u32(&mut out, path, SCAN_FILE_PATH_MAX_LENGTH);
            }
            ControlMsg::ExpandNotificationPanel
            | ControlMsg::ExpandSettingsPanel
            | ControlMsg::CollapsePanels
            | ControlMsg::RotateDevice
            | ControlMsg::OpenHardKeyboardSettings
            | ControlMsg::ResetVideo
            | ControlMsg::CameraZoomIn
            | ControlMsg::CameraZoomOut => {}
        }

        out
    }
}
