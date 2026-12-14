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

pub enum Scene {
    Intro,
    Play,
    Pause,
    Finish,
    ReturnOutput {
        byte: u8,
        addr: usize,
    },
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
            Self::ReturnOutput { .. } => 200,
            Self::Error => 260,
            Self::Reset { .. } => 240,
        })
    }
}

#[derive(Default)]
pub struct Motion {
    pulses: Vec<Pulse>,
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
        self.scene.is_some() || !self.pulses.is_empty()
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

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Pulse> {
        self.pulses.iter()
    }

    pub fn clear(&mut self) {
        self.interrupt();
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
