//! Receives and dispatches `DeviceMsg` packets from the Android server.
//! Ported from `app/src/receiver.c`.

use std::io::Read;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crate::device_msg::{DeviceMsg, DEVICE_MSG_MAX_SIZE};
use crate::error::Result;
use crate::util::AckSync;

pub struct Receiver {
    thread: Option<JoinHandle<Result<()>>>,
}

impl Receiver {
    pub fn start<R, F>(mut reader: R, ack_sync: Arc<AckSync>, mut on_message: F) -> Self
    where
        R: Read + Send + 'static,
        F: FnMut(DeviceMsg) + Send + 'static,
    {
        let thread = thread::spawn(move || {
            let mut buf = Vec::with_capacity(DEVICE_MSG_MAX_SIZE.min(4096));
            let mut tmp = [0u8; 4096];
            loop {
                let n = reader.read(&mut tmp)?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);

                loop {
                    match DeviceMsg::deserialize(&buf)? {
                        Some((msg, consumed)) => {
                            buf.drain(..consumed);
                            if let DeviceMsg::AckClipboard { sequence } = msg {
                                ack_sync.ack(sequence);
                            }
                            on_message(msg);
                        }
                        None => break,
                    }
                }
            }
            Ok(())
        });

        Self {
            thread: Some(thread),
        }
    }

    pub fn join(mut self) -> Result<()> {
        if let Some(t) = self.thread.take() {
            match t.join() {
                Ok(res) => res,
                Err(_) => Ok(()),
            }
        } else {
            Ok(())
        }
    }
}
