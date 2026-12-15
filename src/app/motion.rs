use std::time::Duration;

use crate::interpreter::{Change, StepEvent};

// Bound the wake in both time and instructions. Several moves can share a frame.
const TRAIL_DURATION: Duration = Duration::from_millis(320);
const TRAIL_STEPS: usize = 12;
const FAST_RATE: u64 = 48;
const WRITE_GLOW: Duration = Duration::from_millis(400);

#[derive(Clone, Copy)]
pub struct Pulse {
    pub event: StepEvent,
    pub age: Duration,
    duration: Duration,
    shifted: bool,
    pub rate: u64,
    pub steps_ago: usize,
    pending: bool,
}

impl Pulse {
    pub fn progress(self) -> f32 {
        (self.age.as_secs_f32() / self.duration.as_secs_f32()).min(1.)
    }

    pub fn is_fast(&self) -> bool {
        self.rate >= FAST_RATE
    }

    pub fn travel(&self) -> f32 {
        // A fast frame or a scrolling viewport shows the entire move at once.
        if self.is_fast() || self.shifted || self.steps_ago > 0 {
            1.
        } else {
            1. - (1. - self.progress()).powi(3)
        }
    }
}

pub enum Scene {
    Intro,
    Play,
    Pause,
    Finish,
    Rewind(StepEvent),
    Error,
    Reset {
        window: crate::widget::memory::TapeWindow,
        trail: Vec<usize>,
    },
}

impl Scene {
    fn duration(&self) -> Duration {
        Duration::from_millis(match self {
            Self::Intro => 360,
            Self::Play => 180,
            Self::Pause => 150,
            Self::Finish => 550,
            Self::Rewind(_) => 200,
            Self::Error => 260,
            Self::Reset { .. } => 240,
        })
    }
}

#[derive(Default)]
pub struct Motion {
    pulses: Vec<Pulse>,
    // Tape keeps a value tint after the normal instruction pulse has ended.
    writes: Vec<(usize, Change, Duration)>,
    disabled: bool,
    scene: Option<(Scene, Duration)>,
}

impl Motion {
    pub fn enabled(&self) -> bool {
        !self.disabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.clear();
        self.disabled = !enabled;
    }

    pub fn active(&self) -> bool {
        self.scene.is_some() || !self.pulses.is_empty() || !self.writes.is_empty()
    }

    pub fn transition(&mut self, scene: Scene) {
        if self.enabled() {
            self.scene = Some((scene, Duration::ZERO));
        }
    }

    pub fn interrupt(&mut self) {
        self.scene = None;
    }

    pub fn scene(&self) -> Option<(&Scene, f32)> {
        let (scene, age) = self.scene.as_ref()?;
        Some((scene, age.as_secs_f32() / scene.duration().as_secs_f32()))
    }

    pub fn rewind(&self) -> Option<(StepEvent, f32)> {
        match self.scene() {
            Some((Scene::Rewind(event), t)) => Some((*event, t)),
            _ => None,
        }
    }

    // A rewind clears forward pulses before starting its own scene.
    pub fn effects(&self) -> impl Iterator<Item = (StepEvent, f32)> {
        self.iter()
            .map(|p| (p.event, p.progress()))
            .chain(self.rewind())
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Pulse> {
        self.pulses.iter().filter(|p| p.age < p.duration)
    }

    // A newer input supersedes a write to the same cell and vice versa.
    // Pick the latest event even if the value did not change.
    pub fn cell_pulse(&self, addr: usize) -> Option<&Pulse> {
        self.iter().rev().find(|p| {
            p.event.ptr_after == addr
                && matches!(p.event.change, Change::Write { .. } | Change::Input { .. })
        })
    }

    pub fn trail(&self) -> impl Iterator<Item = (&Pulse, f32)> {
        self.pulses
            .iter()
            .filter(|p| p.event.change == Change::Move)
            .map(|p| {
                let time = 1. - p.age.as_secs_f32() / TRAIL_DURATION.as_secs_f32();
                let distance = 1. - p.steps_ago as f32 / TRAIL_STEPS as f32;
                (p, time * distance)
            })
    }

    pub fn record_write(&mut self, event: StepEvent) {
        let (Change::Write { before, after } | Change::Input { before, after, .. }) = event.change
        else {
            return;
        };
        if self.disabled {
            return;
        }
        self.writes.retain(|&(addr, _, _)| addr != event.ptr_after);
        if before != after {
            self.writes
                .push((event.ptr_after, event.change, Duration::ZERO));
        }
    }

    pub fn clear_writes(&mut self) {
        self.writes.clear();
    }

    pub fn writes(&self) -> impl Iterator<Item = (usize, Change, f32)> {
        self.writes.iter().map(|&(addr, change, age)| {
            (
                addr,
                change,
                1. - age.as_secs_f32() / WRITE_GLOW.as_secs_f32(),
            )
        })
    }

    pub fn clear(&mut self) {
        self.interrupt();
        self.writes.clear();
        self.pulses.clear();
    }

    // At high rates several steps share a frame. Start fading their marks together.
    pub fn drawn(&mut self) {
        for pulse in &mut self.pulses {
            pulse.pending = false;
        }
    }

    pub fn elapse(&mut self, elapsed: Duration) {
        if let Some((scene, age)) = &mut self.scene {
            *age += elapsed;
            if *age >= scene.duration() {
                self.scene = None;
            }
        }
        self.writes.retain_mut(|(_, _, age)| {
            *age += elapsed;
            *age < WRITE_GLOW
        });
        self.pulses.retain_mut(|pulse| {
            if !pulse.pending {
                pulse.age += elapsed;
            }
            if pulse.event.change == Change::Move {
                pulse.age < TRAIL_DURATION
            } else {
                pulse.age < pulse.duration
            }
        });
    }

    pub fn start(&mut self, event: StepEvent, shifted: bool, rate: u64) {
        if self.disabled {
            return;
        }
        let fast = rate >= FAST_RATE;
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
        self.pulses.retain_mut(|p| {
            p.steps_ago += 1;
            if p.event.change == Change::Move && p.steps_ago >= TRAIL_STEPS {
                return false;
            }
            match (event.change, p.event.change) {
                (Change::Write { .. }, Change::Write { .. }) => {
                    event.ptr_after != p.event.ptr_after
                }
                (Change::Move, Change::Move) => event.ptr_after != p.event.ptr_after,
                (Change::Branch { .. }, Change::Branch { .. })
                | (Change::Input { .. }, Change::Input { .. })
                | (Change::Output { .. }, Change::Output { .. }) => false,
                _ => true,
            }
        });
        self.pulses.push(Pulse {
            event,
            age: Duration::ZERO,
            duration: Duration::from_millis(ms),
            shifted,
            rate,
            steps_ago: 0,
            pending: fast,
        });
    }
}
