//! Stream-to-system clock synchronization (exponential moving average offset).
//! Ported from `app/src/clock.c`.

#[derive(Debug, Clone)]
pub struct Clock {
    range: u32,
    count: u32,
    left_sum: i64,
    right_sum: i64,
    offset: i64,
    initialized: bool,
}

impl Clock {
    pub fn new(range: u32) -> Self {
        Self {
            range: range.max(1),
            count: 0,
            left_sum: 0,
            right_sum: 0,
            offset: 0,
            initialized: false,
        }
    }

    /// Update the estimated offset given `(system_time_us, stream_pts_us)`.
    pub fn update(&mut self, system: i64, stream: i64) {
        let diff = system - stream;
        if !self.initialized {
            self.offset = diff;
            self.initialized = true;
            return;
        }

        if self.count < self.range {
            self.left_sum += diff;
            self.count += 1;
            self.offset = self.left_sum / self.count as i64;
        } else {
            self.right_sum += diff;
            self.count += 1;
            let n = self.range as i64;
            let right_count = (self.count - self.range) as i64;
            self.offset = (self.left_sum * (n - right_count) / n + self.right_sum) / n;
            if self.count >= self.range * 2 {
                self.left_sum = self.right_sum;
                self.right_sum = 0;
                self.count = self.range;
            }
        }
    }

    pub fn to_system_time(&self, stream_pts: i64) -> i64 {
        stream_pts + self.offset
    }

    pub fn offset(&self) -> i64 {
        self.offset
    }
}
