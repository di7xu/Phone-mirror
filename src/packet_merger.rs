//! Merges codec config packets (SPS/PPS) onto subsequent key frames.
//! Ported from `app/src/packet_merger.c`.

use crate::demuxer::MediaPacket;

#[derive(Debug, Default)]
pub struct PacketMerger {
    config: Option<Vec<u8>>,
}

impl PacketMerger {
    pub fn new() -> Self {
        Self { config: None }
    }

    pub fn merge(&mut self, packet: &mut MediaPacket) {
        if packet.is_config {
            self.config = Some(packet.data.clone());
        } else if packet.is_key_frame {
            if let Some(ref cfg) = self.config {
                let mut merged = Vec::with_capacity(cfg.len() + packet.data.len());
                merged.extend_from_slice(cfg);
                merged.extend_from_slice(&packet.data);
                packet.data = merged;
            }
        }
    }

    pub fn clear(&mut self) {
        self.config = None;
    }
}
