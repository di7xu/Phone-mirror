//! FPS counter tracking rendered and skipped frames per second.
//! Ported from `app/src/fps_counter.c`.

use std::time::{Duration, Instant};

pub struct FpsCounter {
    started: bool,
    last_report: Instant,
    rendered: u32,
    skipped: u32,
    report_interval: Duration,
}

impl FpsCounter {
    pub fn new() -> Self {
        Self {
            started: false,
            last_report: Instant::now(),
            rendered: 0,
            skipped: 0,
            report_interval: Duration::from_secs(1),
        }
    }

    pub fn start(&mut self) {
        self.started = true;
        self.last_report = Instant::now();
        self.rendered = 0;
        self.skipped = 0;
    }

    pub fn stop(&mut self) {
        self.started = false;
    }

    /// Record a rendered frame. Returns `Some((rendered_fps, skipped))` every interval.
    pub fn add_rendered_frame(&mut self) -> Option<(u32, u32)> {
        if !self.started {
            return None;
        }
        self.rendered += 1;
        self.maybe_report()
    }

    pub fn add_skipped_frame(&mut self) -> Option<(u32, u32)> {
        if !self.started {
            return None;
        }
        self.skipped += 1;
        self.maybe_report()
    }

    fn maybe_report(&mut self) -> Option<(u32, u32)> {
        let now = Instant::now();
        if now.duration_since(self.last_report) >= self.report_interval {
            let result = (self.rendered, self.skipped);
            self.rendered = 0;
            self.skipped = 0;
            self.last_report = now;
            Some(result)
        } else {
            None
        }
    }
}

impl Default for FpsCounter {
    fn default() -> Self {
        Self::new()
    }
}
