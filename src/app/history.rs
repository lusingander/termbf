use std::collections::VecDeque;

use crate::interpreter::{Change, StepEvent};

const UNDO_LIMIT: usize = 10_000;
pub(crate) const RECENT_LIMIT: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Iteration {
    pub number: usize,
    // Total steps immediately after the opening '[' or a back edge at ']'.
    pub start: usize,
}

struct Entry {
    event: StepEvent,
    // A closing bracket removes one frame. Keep it with the undo record.
    ended: Option<Iteration>,
}

pub(super) struct History {
    events: VecDeque<Entry>,
    loops: Vec<Iteration>,
    undo_limit: usize,
    // Keep recent events even when no more steps can be undone.
    undoable: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new(UNDO_LIMIT)
    }
}

impl History {
    pub(super) fn new(undo_limit: usize) -> Self {
        Self {
            events: VecDeque::with_capacity(undo_limit + RECENT_LIMIT),
            loops: Vec::new(),
            undo_limit,
            undoable: 0,
        }
    }

    pub(super) fn record(&mut self, event: StepEvent, step: usize) {
        let mut ended = None;
        if let Change::Branch { taken, matching_pc } = event.change {
            if matching_pc < event.pc_before {
                // A jump from ']' resumes after '[', so start the next pass here.
                let current = self.loops.pop().expect("closing an active loop");
                ended = Some(current);
                if taken {
                    self.loops.push(Iteration {
                        number: current.number + 1,
                        start: step,
                    });
                }
            } else if !taken {
                self.loops.push(Iteration {
                    number: 1,
                    start: step,
                });
            }
        }
        if self.events.len() == self.undo_limit + RECENT_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(Entry { event, ended });
        self.undoable = (self.undoable + 1).min(self.undo_limit);
    }

    pub(super) fn pop_undo(&mut self) -> Option<StepEvent> {
        self.undoable = self.undoable.checked_sub(1)?;
        let Entry { event, ended } = self.events.pop_back()?;
        // Entering '[' and repeating ']' both started a new iteration.
        if let Change::Branch { taken, matching_pc } = event.change
            && (matching_pc < event.pc_before) == taken
        {
            self.loops.pop();
        }
        if let Some(previous) = ended {
            self.loops.push(previous);
        }
        Some(event)
    }

    pub(super) fn iteration(&self) -> Option<Iteration> {
        self.loops.last().copied()
    }

    // Match the current pass against the previous one by step within the loop.
    // Above the latest back edge, keep the original path of the previous pass.
    pub(super) fn loop_echo(
        &self,
        now: usize,
        exit_age: Option<usize>,
    ) -> Option<impl Iterator<Item = (usize, &StepEvent)>> {
        let entry = |age| self.events.iter().rev().nth(age);
        let current = match exit_age {
            Some(age) => entry(age)?.ended?,
            None => self.iteration()?,
        };
        let elapsed = now - current.start;
        let previous = entry(elapsed)?.ended?;
        let length = current.start - previous.start;
        let end = (elapsed + length).min(RECENT_LIMIT);
        Some((exit_age.unwrap_or(0)..end).filter_map(move |age| {
            let source = if age < elapsed { age + length } else { age };
            // Inner loops may make two passes different lengths.
            if source < elapsed {
                return None;
            }
            Some((age, &entry(source)?.event))
        }))
    }

    pub(super) fn recent(&self) -> impl Iterator<Item = &StepEvent> {
        self.events
            .iter()
            .rev()
            .take(RECENT_LIMIT)
            .map(|entry| &entry.event)
    }

    pub(super) fn reset(&mut self) {
        self.events.clear();
        self.loops.clear();
        self.undoable = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::Interpreter, program::Program};

    #[test]
    fn echo_uses_previous_addresses_even_when_the_loop_moves_on() {
        let mut history = History::default();
        let program = Program::parse(">+<+[>]".into()).unwrap();
        let mut vm = Interpreter::new(program, b"", 3, false).unwrap();
        for _ in 0..8 {
            let event = vm.step().unwrap().unwrap();
            history.record(event, vm.total_step_count());
        }
        assert_eq!(vm.current_ptr(), 2);
        let echo = history
            .loop_echo(8, None)
            .unwrap()
            .map(|(age, event)| (age, event.ptr_before, event.ptr_after))
            .collect::<Vec<_>>();
        assert_eq!(echo, [(0, 0, 1), (1, 1, 1), (2, 0, 1)]);
    }

    #[test]
    fn longer_second_pass_does_not_echo_unrelated_steps() {
        let mut history = History::default();
        // The first pass skips [-], the second enters it.
        let program = Program::parse("++[>[-]+<-]".into()).unwrap();
        let mut vm = Interpreter::new(program, b"", 2, false).unwrap();
        for _ in 0..17 {
            let event = vm.step().unwrap().unwrap();
            history.record(event, vm.total_step_count());
        }
        assert!(vm.end());
        let echo = history
            .loop_echo(vm.total_step_count(), Some(0))
            .unwrap()
            .map(|(age, event)| (age, event.pc_before))
            .collect::<Vec<_>>();
        assert_eq!(echo.len(), 12);
        assert_eq!(echo[0], (2, 10));
        assert_eq!(echo[5], (7, 3));
        assert_eq!(echo[6], (8, 10));
    }

    #[test]
    fn evicts_old_events_but_keeps_recent_events_at_the_undo_boundary() {
        let mut history = History::new(2);
        let program = Program::parse("+".repeat(RECENT_LIMIT + 5)).unwrap();
        let mut vm = Interpreter::new(program, b"", 1, false).unwrap();
        for _ in 0..RECENT_LIMIT + 5 {
            let event = vm.step().unwrap().unwrap();
            history.record(event, vm.total_step_count());
        }
        assert!(vm.end());
        assert_eq!(history.events.len(), RECENT_LIMIT + 2);
        for _ in 0..2 {
            vm.undo(history.pop_undo().unwrap());
        }
        assert_eq!(history.pop_undo(), None);
        assert!(
            history
                .recent()
                .map(|event| event.pc_before)
                .eq((3..RECENT_LIMIT + 3).rev())
        );

        let event = vm.step().unwrap().unwrap();
        history.record(event, vm.total_step_count());
        assert_eq!(history.recent().next(), Some(&event));
        assert_eq!(history.pop_undo(), Some(event));
        assert_eq!(history.pop_undo(), None);
        history.reset();
        assert_eq!(history.recent().next(), None);
        assert_eq!(history.pop_undo(), None);
    }
}
