//! String, UTF-8 truncation, and random utility helpers.
//! Ported from `app/src/util/str.c`, `app/src/util/rand.c`, and `app/src/util/acksync.c`.

use std::sync::{Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Truncate a UTF-8 string to at most `max_bytes` bytes without splitting a multi-byte char.
/// Mirrors `sc_str_utf8_truncation_index`.
pub fn utf8_truncation_index(s: &str, max_bytes: usize) -> usize {
    if s.len() <= max_bytes {
        return s.len();
    }
    let mut len = max_bytes;
    while len > 0 && !s.is_char_boundary(len) {
        len -= 1;
    }
    len
}

/// Generate a pseudo-random 31-bit scid (used to identify a Phone Mirror server session).
pub fn generate_scid() -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let pid = std::process::id();
    // Simple mixing, masked to 31 bits (8-hex-digit non-negative session ID)
    (nanos ^ pid.wrapping_mul(0x9E37_79B9)) & 0x7FFF_FFFF
}

/// Thread synchronization primitive for clipboard ACK sequences.
/// Ported from `app/src/util/acksync.c`.
pub struct AckSync {
    state: Mutex<u64>,
    cond: Condvar,
}

impl AckSync {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(0),
            cond: Condvar::new(),
        }
    }

    pub fn ack(&self, sequence: u64) {
        let mut current = self.state.lock().unwrap();
        if sequence > *current {
            *current = sequence;
            self.cond.notify_all();
        }
    }

    pub fn wait(&self, sequence: u64) {
        let mut current = self.state.lock().unwrap();
        while *current < sequence {
            current = self.cond.wait(current).unwrap();
        }
    }

    pub fn current(&self) -> u64 {
        *self.state.lock().unwrap()
    }
}

impl Default for AckSync {
    fn default() -> Self {
        Self::new()
    }
}
