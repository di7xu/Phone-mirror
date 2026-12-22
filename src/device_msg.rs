//! Device-to-client message deserialization.
//! 100% wire-compatible with `app/src/device_msg.h` and `app/src/device_msg.c`.

use crate::binary::{read_u16_be, read_u32_be, read_u64_be};
use crate::error::{Result, MirrorError};

pub const DEVICE_MSG_MAX_SIZE: usize = 1 << 18; // 256 KiB
pub const DEVICE_MSG_TEXT_MAX_LENGTH: usize = DEVICE_MSG_MAX_SIZE - 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceMsg {
    Clipboard { text: String },
    AckClipboard { sequence: u64 },
    UhidOutput { id: u16, data: Vec<u8> },
}

impl DeviceMsg {
    /// Attempt to deserialize one message from `buf`.
    ///
    /// Returns:
    /// - `Ok(Some((msg, consumed)))` when a full message was decoded.
    /// - `Ok(None)` when more bytes are needed.
    /// - `Err(_)` on invalid message type or malformed UTF-8.
    pub fn deserialize(buf: &[u8]) -> Result<Option<(DeviceMsg, usize)>> {
        if buf.is_empty() {
            return Ok(None);
        }

        match buf[0] {
            0 => {
                // DEVICE_MSG_TYPE_CLIPBOARD
                if buf.len() < 5 {
                    return Ok(None);
                }
                let text_len = read_u32_be(&buf[1..5]) as usize;
                if text_len > buf.len() - 5 {
                    return Ok(None);
                }
                let text = String::from_utf8(buf[5..5 + text_len].to_vec())?;
                Ok(Some((DeviceMsg::Clipboard { text }, 5 + text_len)))
            }
            1 => {
                // DEVICE_MSG_TYPE_ACK_CLIPBOARD
                if buf.len() < 9 {
                    return Ok(None);
                }
                let sequence = read_u64_be(&buf[1..9]);
                Ok(Some((DeviceMsg::AckClipboard { sequence }, 9)))
            }
            2 => {
                // DEVICE_MSG_TYPE_UHID_OUTPUT
                if buf.len() < 5 {
                    return Ok(None);
                }
                let id = read_u16_be(&buf[1..3]);
                let size = read_u16_be(&buf[3..5]) as usize;
                if size > buf.len() - 5 {
                    return Ok(None);
                }
                let data = buf[5..5 + size].to_vec();
                Ok(Some((DeviceMsg::UhidOutput { id, data }, 5 + size)))
            }
            unknown => Err(MirrorError::Protocol(format!(
                "Unknown device message type: {unknown}"
            ))),
        }
    }
}
