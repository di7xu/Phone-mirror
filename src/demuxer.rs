//! Video/Audio stream demuxer matching Phone Mirror v5.2 framing.
//! Ported from `app/src/demuxer.c`.

use std::io::Read;

use crate::binary::{read_u32_be, read_u64_be};
use crate::error::{Result, MirrorError};

pub const PACKET_HEADER_SIZE: usize = 12;
pub const PACKET_MAX_SIZE: usize = 64 * 1024 * 1024; // 64 MiB

pub const PACKET_FLAG_CONFIG: u64 = 1 << 62;
pub const PACKET_FLAG_KEY_FRAME: u64 = 1 << 61;
pub const PACKET_PTS_MASK: u64 = PACKET_FLAG_KEY_FRAME - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecId {
    H264,
    H265,
    Av1,
    Vp8,
    Vp9,
    Opus,
    Aac,
    Flac,
    Raw,
}

impl CodecId {
    pub fn from_u32(value: u32) -> Result<Self> {
        match value {
            0x6832_3634 => Ok(CodecId::H264), // "h264"
            0x6832_3635 => Ok(CodecId::H265), // "h265"
            0x0061_7631 => Ok(CodecId::Av1),  // "av1"
            0x0076_7038 => Ok(CodecId::Vp8),  // "vp8"
            0x0076_7039 => Ok(CodecId::Vp9),  // "vp9"
            0x6f70_7573 => Ok(CodecId::Opus), // "opus"
            0x0061_6163 => Ok(CodecId::Aac),  // "aac"
            0x666c_6163 => Ok(CodecId::Flac), // "flac"
            0x0072_6177 => Ok(CodecId::Raw),  // "raw"
            other => Err(MirrorError::Protocol(format!(
                "Unknown codec id: 0x{other:08x}"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CodecId::H264 => "h264",
            CodecId::H265 => "h265",
            CodecId::Av1 => "av1",
            CodecId::Vp8 => "vp8",
            CodecId::Vp9 => "vp9",
            CodecId::Opus => "opus",
            CodecId::Aac => "aac",
            CodecId::Flac => "flac",
            CodecId::Raw => "raw",
        }
    }

    pub fn is_video(self) -> bool {
        matches!(
            self,
            CodecId::H264 | CodecId::H265 | CodecId::Av1 | CodecId::Vp8 | CodecId::Vp9
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoSessionHeader {
    pub width: u32,
    pub height: u32,
    pub client_resized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaPacket {
    pub pts: Option<u64>,
    pub is_config: bool,
    pub is_key_frame: bool,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamItem {
    Session(VideoSessionHeader),
    Packet(MediaPacket),
}

pub fn read_codec_id<R: Read>(reader: &mut R) -> Result<CodecId> {
    let mut buf = [0u8; 4];
    reader.read_exact(&mut buf)?;
    CodecId::from_u32(read_u32_be(&buf))
}

pub fn parse_session_header(header: &[u8; PACKET_HEADER_SIZE]) -> VideoSessionHeader {
    VideoSessionHeader {
        width: read_u32_be(&header[4..8]),
        height: read_u32_be(&header[8..12]),
        client_resized: (header[3] & 1) != 0,
    }
}

pub fn read_stream_item<R: Read>(reader: &mut R) -> Result<StreamItem> {
    let mut header = [0u8; PACKET_HEADER_SIZE];
    reader.read_exact(&mut header)?;

    if (header[0] & 0x80) != 0 {
        return Ok(StreamItem::Session(parse_session_header(&header)));
    }

    let pts_flags = read_u64_be(&header[0..8]);
    let len = read_u32_be(&header[8..12]) as usize;

    if len == 0 {
        return Err(MirrorError::Protocol("Invalid packet length: 0".to_string()));
    }
    if len > PACKET_MAX_SIZE {
        return Err(MirrorError::Protocol(format!(
            "Invalid packet length: {len} (max {PACKET_MAX_SIZE})"
        )));
    }

    let mut data = vec![0u8; len];
    reader.read_exact(&mut data)?;

    let is_config = (pts_flags & PACKET_FLAG_CONFIG) != 0;
    let is_key_frame = (pts_flags & PACKET_FLAG_KEY_FRAME) != 0;
    let pts = if is_config {
        None
    } else {
        Some(pts_flags & PACKET_PTS_MASK)
    };

    Ok(StreamItem::Packet(MediaPacket {
        pts,
        is_config,
        is_key_frame,
        data,
    }))
}
