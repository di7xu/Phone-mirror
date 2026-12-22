//! Video packet recorder (raw Annex-B/elementary stream writer).
//! Ported from `app/src/recorder.c`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::demuxer::MediaPacket;
use crate::error::Result;
use crate::packet_merger::PacketMerger;

pub struct Recorder {
    writer: BufWriter<File>,
    merger: PacketMerger,
    packets_written: u64,
    bytes_written: u64,
}

impl Recorder {
    pub fn create(path: &Path) -> Result<Self> {
        let file = File::create(path)?;
        Ok(Self {
            writer: BufWriter::new(file),
            merger: PacketMerger::new(),
            packets_written: 0,
            bytes_written: 0,
        })
    }

    pub fn write_packet(&mut self, packet: &MediaPacket) -> Result<()> {
        let mut owned = packet.clone();
        self.merger.merge(&mut owned);
        if owned.is_config {
            return Ok(());
        }
        self.writer.write_all(&owned.data)?;
        self.packets_written += 1;
        self.bytes_written += owned.data.len() as u64;
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        self.writer.flush()?;
        Ok(())
    }

    pub fn packets_written(&self) -> u64 {
        self.packets_written
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written
    }
}
