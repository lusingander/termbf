use std::{
    io,
    time::{Duration, Instant},
};

use ratatui::crossterm::event::{self, Event};

pub fn wait(timeout: Option<Duration>) -> io::Result<Option<Event>> {
    if let Some(timeout) = timeout {
        if !event::poll(timeout)? {
            return Ok(None);
        }
    }
    event::read().map(Some)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed(usize);

impl Speed {
    const RATES: [u64; 4] = [4, 16, 48, 160];

    pub fn rate(self) -> u64 {
        Self::RATES[self.0]
    }

    pub fn faster(&mut self) {
        self.0 = (self.0 + 1).min(Self::RATES.len() - 1);
    }

    pub fn slower(&mut self) {
        self.0 = self.0.saturating_sub(1);
    }
}

impl Default for Speed {
    fn default() -> Self {
        Self(1)
    }
}

const STEP: u64 = 1_000_000_000;
// Longer than the slowest interval (250 ms). Do not replay a suspended session.
const STALL: Duration = Duration::from_millis(500);

pub struct Clock {
    last: Instant,
    // Accumulate fractional steps in billionths to avoid rounding each period.
    credit: u64,
    frame_at: Instant,
    frame_interval: Duration,
    dirty: bool,
}

impl Clock {
    pub fn new(now: Instant, fps: u32) -> Self {
        Self {
            last: now,
            credit: 0,
            frame_at: now,
            frame_interval: Duration::from_secs(1) / fps,
            dirty: false,
        }
    }

    pub fn restart(&mut self, now: Instant) {
        self.last = now;
        self.credit = 0;
    }

    pub fn timeout(&self, now: Instant, speed: Speed) -> Duration {
        let nanos = STEP.saturating_sub(self.credit).div_ceil(speed.rate());
        let step_at = self.last + Duration::from_nanos(nanos);
        let deadline = if self.dirty {
            step_at.min(self.frame_at)
        } else {
            step_at
        };
        deadline.saturating_duration_since(now)
    }

    // Consume at most one instruction before polling input again.
    pub fn step_due(&mut self, now: Instant, speed: Speed) -> bool {
        let elapsed = now.duration_since(self.last);
        self.last = now;
        if elapsed >= STALL {
            self.credit = STEP;
        } else {
            self.credit += elapsed.as_nanos() as u64 * speed.rate();
        }
        if self.credit < STEP {
            return false;
        }
        self.credit -= STEP;
        self.dirty = true;
        true
    }

    pub fn frame_timeout(&self, now: Instant) -> Duration {
        self.frame_at.saturating_duration_since(now)
    }

    pub fn frame_due(&self, now: Instant) -> bool {
        self.dirty && now >= self.frame_at
    }

    pub fn drawn(&mut self, now: Instant) {
        self.dirty = false;
        self.frame_at = now + self.frame_interval;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_preserve_each_rate_independently_of_frame_rate() {
        for fps in [30, 60] {
            for speed in [Speed(0), Speed(1), Speed(2), Speed(3)] {
                let mut time = Instant::now();
                let end = time + Duration::from_secs(1);
                let mut clock = Clock::new(time, fps);
                clock.drawn(time);
                let mut steps = 0;
                let mut frames = 0;
                while time < end {
                    let wait = clock.timeout(time, speed);
                    assert!(!wait.is_zero());
                    time += wait;
                    if clock.step_due(time, speed) {
                        steps += 1;
                    }
                    if clock.frame_due(time) {
                        frames += 1;
                        clock.drawn(time);
                    }
                }
                assert_eq!(time, end);
                assert_eq!(steps, speed.rate());
                assert_eq!(frames, u64::from(fps).min(steps));
            }
        }
    }

    #[test]
    fn restart_discards_fractional_steps_and_stalls_do_not_create_a_backlog() {
        let start = Instant::now();
        let mut clock = Clock::new(start, 30);
        assert!(!clock.step_due(start + Duration::from_millis(60), Speed::default()));
        let resumed = start + Duration::from_secs(60);
        clock.restart(resumed);
        let fast = Speed(3);
        assert_eq!(clock.timeout(resumed, fast), Duration::from_micros(6250));
        let later = resumed + Duration::from_secs(10);
        assert!(clock.step_due(later, fast));
        assert!(!clock.step_due(later, fast));
    }
}
