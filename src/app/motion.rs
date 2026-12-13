use std::time::Duration;

use crate::interpreter::{Change, StepEvent};

#[derive(Clone, Copy)]
pub struct Pulse {
    pub event: StepEvent,
    pub age: Duration,
    duration: Duration,
    pub shifted: bool,
}

impl Pulse {
    pub fn progress(self) -> f32 {
        self.age.as_secs_f32() / self.duration.as_secs_f32()
    }
}

#[derive(Default)]
pub struct Motion {
    pulses: Vec<Pulse>,
}

impl Motion {
    pub fn iter(&self) -> impl Iterator<Item = &Pulse> {
        self.pulses.iter()
    }

    pub fn clear(&mut self) {
        self.pulses.clear();
    }

    pub fn elapse(&mut self, elapsed: Duration) {
        self.pulses.retain_mut(|pulse| {
            pulse.age += elapsed;
            pulse.age < pulse.duration
        });
    }

    pub fn start(&mut self, event: StepEvent, shifted: bool, rate: u64) {
        let ms = match event.change {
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
                (Change::Move, Change::Move)
                | (Change::Branch { .. }, Change::Branch { .. })
                | (Change::Input { .. }, Change::Input { .. })
                | (Change::Output { .. }, Change::Output { .. }) => false,
                _ => true,
            });
        self.pulses.push(Pulse {
            event,
            age: Duration::ZERO,
            duration: Duration::from_millis(ms),
            shifted,
        });
    }
}
