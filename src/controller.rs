//! Threaded controller that serializes and sends `ControlMsg` over the control socket.
//! Ported from `app/src/controller.c`.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::control_msg::ControlMsg;
use crate::error::Result;

const QUEUE_CAPACITY: usize = 64;

struct ControllerQueue {
    items: VecDeque<ControlMsg>,
    stopped: bool,
}

#[derive(Clone)]
pub struct ControllerHandle {
    shared: Arc<(Mutex<ControllerQueue>, Condvar)>,
}

impl ControllerHandle {
    /// Enqueue a control message. Drops older droppable messages when the queue is full.
    pub fn push(&self, msg: ControlMsg) -> bool {
        let (lock, cond) = &*self.shared;
        let mut queue = lock.lock().unwrap();
        if queue.stopped {
            return false;
        }
        if queue.items.len() >= QUEUE_CAPACITY {
            if msg.is_droppable() {
                return false;
            }
            // Try removing the oldest droppable message to make room.
            if let Some(pos) = queue.items.iter().position(|m| m.is_droppable()) {
                queue.items.remove(pos);
            }
        }
        queue.items.push_back(msg);
        cond.notify_one();
        true
    }

    pub fn stop(&self) {
        let (lock, cond) = &*self.shared;
        let mut queue = lock.lock().unwrap();
        queue.stopped = true;
        cond.notify_all();
    }
}

pub struct Controller {
    handle: ControllerHandle,
    thread: Option<JoinHandle<Result<()>>>,
}

impl Controller {
    pub fn start<W: Write + Send + 'static>(mut writer: W) -> Self {
        let shared = Arc::new((
            Mutex::new(ControllerQueue {
                items: VecDeque::with_capacity(QUEUE_CAPACITY),
                stopped: false,
            }),
            Condvar::new(),
        ));
        let handle = ControllerHandle {
            shared: Arc::clone(&shared),
        };

        let thread = thread::spawn(move || {
            let (lock, cond) = &*shared;
            loop {
                let msg = {
                    let mut queue = lock.lock().unwrap();
                    while queue.items.is_empty() && !queue.stopped {
                        queue = cond.wait(queue).unwrap();
                    }
                    match queue.items.pop_front() {
                        Some(m) => m,
                        None => break,
                    }
                };
                let bytes = msg.serialize();
                writer.write_all(&bytes)?;
                writer.flush()?;
            }
            Ok(())
        });

        Self {
            handle,
            thread: Some(thread),
        }
    }

    pub fn handle(&self) -> ControllerHandle {
        self.handle.clone()
    }

    pub fn stop_and_join(mut self) -> Result<()> {
        self.handle.stop();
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
