use std::collections::VecDeque;

use crate::interpreter::StepEvent;

const UNDO_LIMIT: usize = 10_000;
const RECENT_LIMIT: usize = 64;

pub(super) struct History {
    events: VecDeque<StepEvent>,
    undo_limit: usize,
    // Keep recent events even when no more steps can be undone.
    undoable: usize,
    generation: u64,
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
            undo_limit,
            undoable: 0,
            generation: 0,
        }
    }

    pub(super) fn record(&mut self, event: StepEvent) {
        if self.events.len() == self.undo_limit + RECENT_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(event);
        self.undoable = (self.undoable + 1).min(self.undo_limit);
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub(super) fn pop_undo(&mut self) -> Option<StepEvent> {
        self.undoable = self.undoable.checked_sub(1)?;
        self.events.pop_back()
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub(super) fn recent(&self) -> impl DoubleEndedIterator<Item = &StepEvent> {
        self.events.iter().rev().take(RECENT_LIMIT).rev()
    }

    pub(super) fn reset(&mut self) {
        self.events.clear();
        self.undoable = 0;
        self.generation = self.generation.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::Interpreter, program::Program};

    #[test]
    fn evicts_old_events_but_keeps_recent_events_at_the_undo_boundary() {
        let mut history = History::new(2);
        let program = Program::parse("+".repeat(RECENT_LIMIT + 5)).unwrap();
        let mut vm = Interpreter::new(program, b"", 1, false).unwrap();
        while let Some(event) = vm.step().unwrap() {
            history.record(event);
        }
        assert_eq!(history.events.len(), RECENT_LIMIT + 2);
        for _ in 0..2 {
            vm.undo(history.pop_undo().unwrap());
        }
        assert_eq!(history.pop_undo(), None);
        assert!(
            history
                .recent()
                .map(|event| event.pc_before)
                .eq(3..RECENT_LIMIT + 3)
        );

        let event = vm.step().unwrap().unwrap();
        history.record(event);
        assert_eq!(history.recent().next_back(), Some(&event));
        assert_eq!(history.pop_undo(), Some(event));
        assert_eq!(history.pop_undo(), None);
        history.reset();
        assert_eq!(history.generation, 1);
        assert_eq!(history.recent().next(), None);
        assert_eq!(history.pop_undo(), None);
    }
}
