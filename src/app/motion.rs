use std::time::Duration;

use crate::interpreter::{Change, StepEvent};

#[derive(Clone, Copy)]
pub struct Pulse {
    pub event: StepEvent,
    pub age: Duration,
    duration: Duration,
    pub shifted: bool,
    pub fast: bool,
    pending: bool,
}

impl Pulse {
    pub fn progress(self) -> f32 {
        self.age.as_secs_f32() / self.duration.as_secs_f32()
    }
}

#[derive(Default)]
pub struct Motion {
    pulses: Vec<Pulse>,
    disabled: bool,
}

impl Motion {
    pub fn enabled(&self) -> bool {
        !self.disabled
    }

    pub fn toggle(&mut self) {
        self.clear();
        self.disabled = !self.disabled;
    }

    pub fn active(&self) -> bool {
        !self.pulses.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Pulse> {
        self.pulses.iter()
    }

    pub fn clear(&mut self) {
        self.pulses.clear();
    }

    // At high rates several steps share a frame. Start fading their marks together.
    pub fn drawn(&mut self) {
        for pulse in &mut self.pulses {
            pulse.pending = false;
        }
    }

    pub fn elapse(&mut self, elapsed: Duration) {
        self.pulses.retain_mut(|pulse| {
            if !pulse.pending {
                pulse.age += elapsed;
            }
            pulse.age < pulse.duration
        });
    }

    pub fn start(&mut self, event: StepEvent, shifted: bool, rate: u64) {
        if self.disabled {
            return;
        }
        let fast = rate >= 48;
        let ms = match event.change {
            Change::Move if fast => 80,
            Change::Write { .. } | Change::Branch { .. } if fast => 100,
            Change::Move => 115.min(1000 / rate),
            Change::Write { .. } => 180,
            Change::Branch { matching_pc, .. } if matching_pc < event.pc_before => 330,
            Change::Branch { .. } => 220,
            Change::Input { .. } => 280,
            Change::Output { .. } => 320,
        };
        // Repeated activity refreshes a target instead of queuing animations.
        self.pulses
            .retain(|p| match (event.change, p.event.change) {
                (Change::Write { .. }, Change::Write { .. }) => {
                    event.ptr_after != p.event.ptr_after
                }
                (Change::Move, Change::Move) => {
                    fast && p.fast && event.ptr_after != p.event.ptr_after
                }
                (Change::Branch { .. }, Change::Branch { .. })
                | (Change::Input { .. }, Change::Input { .. })
                | (Change::Output { .. }, Change::Output { .. }) => false,
                _ => true,
            });
        self.pulses.push(Pulse {
            event,
            age: Duration::ZERO,
            duration: Duration::from_millis(ms),
            shifted,
            fast,
            pending: fast,
        });
    }
}
