use crate::program::{Op, Position, Program};

pub const DEFAULT_CELLS: usize = 30_000;
const MAX_OUTPUT: usize = 16 * 1024 * 1024;
const MAX_CELLS: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeError {
    pub position: Position,
    pub kind: RuntimeErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeErrorKind {
    StepOverflow,
    CellOverflow,
    CellUnderflow,
    RightBound,
    LeftBound,
    OutputLimit,
    OutputAllocation,
}

impl std::fmt::Display for RuntimeErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::StepOverflow => "step counter overflow",
            Self::CellOverflow => "cell overflow",
            Self::CellUnderflow => "cell underflow",
            Self::RightBound => "past right end of tape",
            Self::LeftBound => "past left end of tape",
            Self::OutputLimit => "output limit reached (16 MiB)",
            Self::OutputAllocation => "cannot allocate output",
        })
    }
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.position.line + 1,
            self.position.column + 1,
            self.kind
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepEvent {
    pub pc_before: usize,
    pub pc_after: usize,
    pub ptr_before: usize,
    pub ptr_after: usize,
    pub change: Change,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Write {
        before: u8,
        after: u8,
    },
    Move,
    Branch {
        taken: bool,
        matching_pc: usize,
    },
    Input {
        before: u8,
        after: u8,
        consumed: bool,
    },
    Output {
        byte: u8,
    },
}

pub struct Interpreter {
    memory: Vec<u8>,
    ptr: usize,
    strict: bool,

    program: Program,
    cur: usize,
    input: Vec<u8>,
    input_pos: usize,
    output: Vec<u8>,

    step_count: usize,
}

impl Interpreter {
    pub fn new(program: Program, input: &[u8], cells: usize, strict: bool) -> Result<Self, String> {
        if !(1..=MAX_CELLS).contains(&cells) {
            return Err(format!("--cells must be between 1 and {MAX_CELLS}"));
        }
        let mut memory = Vec::new();
        memory
            .try_reserve_exact(cells)
            .map_err(|_| format!("cannot allocate {cells} cells"))?;
        memory.resize(cells, 0);
        Ok(Self {
            memory,
            strict,
            ptr: 0,
            program,
            cur: 0,
            input: input.to_vec(),
            input_pos: 0,
            output: Vec::new(),
            step_count: 0,
        })
    }

    pub fn input_pos(&self) -> usize {
        self.input_pos
    }

    pub fn unread_input(&self) -> &[u8] {
        &self.input[self.input_pos..]
    }

    pub fn input(&self) -> &[u8] {
        &self.input
    }

    pub fn set_program(&mut self, program: Program) {
        self.program = program;
        self.reset();
    }

    pub fn set_input(&mut self, input: &[u8]) {
        self.input = input.to_vec();
        self.input_pos = 0;
    }

    pub fn output(&self) -> &[u8] {
        &self.output
    }

    pub fn memory(&self) -> &[u8] {
        &self.memory
    }

    pub fn current_ptr(&self) -> usize {
        self.ptr
    }

    pub fn total_step_count(&self) -> usize {
        self.step_count
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    pub fn current_position(&self) -> Option<Position> {
        self.program.instructions.get(self.cur).map(|i| i.position)
    }

    pub fn end(&self) -> bool {
        self.cur == self.program.instructions.len()
    }

    pub fn reset(&mut self) {
        self.memory.fill(0);
        self.ptr = 0;
        self.cur = 0;
        self.input_pos = 0;
        self.output.clear();
        self.step_count = 0;
    }

    /// Undo the latest successful step of this run, in reverse execution order.
    pub fn undo(&mut self, event: StepEvent) {
        debug_assert_eq!(self.cur, event.pc_after);
        debug_assert_eq!(self.ptr, event.ptr_after);
        match event.change {
            Change::Write { before, .. } => self.memory[event.ptr_before] = before,
            Change::Input {
                before, consumed, ..
            } => {
                self.memory[event.ptr_before] = before;
                self.input_pos -= usize::from(consumed);
            }
            Change::Output { byte } => {
                let removed = self.output.pop();
                debug_assert_eq!(removed, Some(byte));
            }
            Change::Move | Change::Branch { .. } => {}
        }
        self.ptr = event.ptr_before;
        self.cur = event.pc_before;
        self.step_count -= 1;
    }

    pub fn step(&mut self) -> Result<Option<StepEvent>, RuntimeError> {
        let Some(instruction) = self.program.instructions.get(self.cur) else {
            return Ok(None);
        };
        let error = |kind| RuntimeError {
            position: instruction.position,
            kind,
        };
        let steps = self
            .step_count
            .checked_add(1)
            .ok_or_else(|| error(RuntimeErrorKind::StepOverflow))?;
        let before = self.memory[self.ptr];
        let mut ptr_after = self.ptr;
        let mut pc_after = self.cur + 1;
        let change = match instruction.op {
            Op::Plus if self.strict && before == u8::MAX => {
                return Err(error(RuntimeErrorKind::CellOverflow));
            }
            Op::Minus if self.strict && before == 0 => {
                return Err(error(RuntimeErrorKind::CellUnderflow));
            }
            Op::Plus => Change::Write {
                before,
                after: before.wrapping_add(1),
            },
            Op::Minus => Change::Write {
                before,
                after: before.wrapping_sub(1),
            },
            Op::Right if self.ptr == self.memory.len() - 1 => {
                return Err(error(RuntimeErrorKind::RightBound));
            }
            Op::Left if self.ptr == 0 => return Err(error(RuntimeErrorKind::LeftBound)),
            Op::Right => {
                ptr_after += 1;
                Change::Move
            }
            Op::Left => {
                ptr_after -= 1;
                Change::Move
            }
            Op::Open(matching_pc) | Op::Close(matching_pc) => {
                let taken = match instruction.op {
                    Op::Open(_) => before == 0,
                    _ => before != 0,
                };
                if taken {
                    pc_after = matching_pc + 1;
                }
                Change::Branch { taken, matching_pc }
            }
            Op::Output => {
                if self.output.len() == MAX_OUTPUT {
                    return Err(error(RuntimeErrorKind::OutputLimit));
                }
                self.output
                    .try_reserve(1)
                    .map_err(|_| error(RuntimeErrorKind::OutputAllocation))?;
                Change::Output { byte: before }
            }
            Op::Input => {
                let byte = self.input.get(self.input_pos);
                Change::Input {
                    before,
                    after: byte.copied().unwrap_or(0),
                    consumed: byte.is_some(),
                }
            }
        };

        // All fallible checks have passed. Apply exactly the change we report.
        let event = StepEvent {
            pc_before: self.cur,
            pc_after,
            ptr_before: self.ptr,
            ptr_after,
            change,
        };
        match change {
            Change::Write { after, .. } => self.memory[self.ptr] = after,
            Change::Input {
                after, consumed, ..
            } => {
                self.memory[self.ptr] = after;
                self.input_pos += usize::from(consumed);
            }
            Change::Output { byte } => self.output.push(byte),
            Change::Move | Change::Branch { .. } => {}
        }
        self.ptr = ptr_after;
        self.cur = pc_after;
        self.step_count = steps;
        Ok(Some(event))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vm(source: &str, cells: usize, strict: bool) -> Interpreter {
        Interpreter::new(Program::parse(source.into()).unwrap(), b"", cells, strict).unwrap()
    }

    fn assert_failure(vm: &mut Interpreter, message: &'static str) {
        let position = vm.current_position().unwrap();
        let state = |vm: &Interpreter| {
            (
                vm.cur,
                vm.ptr,
                vm.step_count,
                vm.memory.clone(),
                vm.input.clone(),
                vm.input_pos,
                vm.output.clone(),
            )
        };
        let before = state(vm);
        let error = vm.step().unwrap_err();
        assert_eq!(error.position, position);
        assert_eq!(error.kind.to_string(), message);
        assert_eq!(state(vm), before);
    }

    #[test]
    fn events_separate_matching_brackets_from_destinations() {
        use Change::*;
        let mut tape = vm("[+]>++[-]<.", 2, false);
        let branch = |taken, matching_pc| Branch { taken, matching_pc };
        let write = |before, after| Write { before, after };
        for (pc_before, pc_after, ptr_before, ptr_after, change) in [
            (0, 3, 0, 0, branch(true, 2)),
            (3, 4, 0, 1, Move),
            (4, 5, 1, 1, write(0, 1)),
            (5, 6, 1, 1, write(1, 2)),
            (6, 7, 1, 1, branch(false, 8)),
            (7, 8, 1, 1, write(2, 1)),
            (8, 7, 1, 1, branch(true, 6)),
            (7, 8, 1, 1, write(1, 0)),
            (8, 9, 1, 1, branch(false, 6)),
            (9, 10, 1, 0, Move),
            (10, 11, 0, 0, Output { byte: 0 }),
        ] {
            assert_eq!(
                tape.step(),
                Ok(Some(StepEvent {
                    pc_before,
                    pc_after,
                    ptr_before,
                    ptr_after,
                    change
                }))
            );
        }
        assert_eq!(tape.step(), Ok(None));
    }

    #[test]
    fn input_events_distinguish_nul_from_eof_even_without_a_value_change() {
        let mut tape = vm(",,", 1, false);
        tape.set_input(&[0]);
        for consumed in [true, false] {
            let event = tape.step().unwrap().unwrap();
            assert_eq!(
                event.change,
                Change::Input {
                    before: 0,
                    after: 0,
                    consumed
                }
            );
        }
    }

    #[test]
    fn every_step_round_trips_and_replays_identically() {
        let mut tape = vm(",>++[<+>-]<.", 2, false);
        tape.set_input(b"A");
        let snapshot = |vm: &Interpreter| {
            (
                vm.cur,
                vm.current_position(),
                vm.ptr,
                vm.memory.clone(),
                vm.input_pos,
                vm.output.clone(),
                vm.step_count,
            )
        };
        let mut states = vec![snapshot(&tape)];
        let mut events = Vec::new();
        for _ in 0..17 {
            events.push(tape.step().unwrap().unwrap());
            states.push(snapshot(&tape));
        }
        assert!(tape.end());
        assert_eq!(tape.output(), b"C");
        assert_eq!(events[9].pc_after, 5);
        assert_eq!(events[14].pc_after, 10);
        for (index, &event) in events.iter().enumerate().rev() {
            tape.undo(event);
            assert_eq!(snapshot(&tape), states[index], "undo to step {index}");
        }
        for (index, &event) in events.iter().enumerate() {
            assert_eq!(tape.step(), Ok(Some(event)));
            assert_eq!(snapshot(&tape), states[index + 1]);
        }
    }

    #[test]
    fn undo_restores_wrapping_writes_and_eof_without_rewinding_unread_bytes() {
        let mut tape = vm("-,.,.", 1, false);
        tape.set_input(b"A");
        let events: Vec<_> = (0..5).map(|_| tape.step().unwrap().unwrap()).collect();
        assert_eq!(tape.output(), &[b'A', 0]);
        tape.undo(events[4]);
        assert_eq!(tape.output(), b"A");
        tape.undo(events[3]);
        assert_eq!(tape.memory(), b"A");
        assert!(tape.unread_input().is_empty());
        tape.undo(events[2]);
        tape.undo(events[1]);
        assert_eq!(tape.memory(), &[255]);
        assert_eq!(tape.unread_input(), b"A");
        tape.undo(events[0]);
        assert_eq!(tape.memory(), &[0]);
    }

    #[test]
    fn rejects_invalid_tape_sizes() {
        for cells in [0, MAX_CELLS + 1, usize::MAX] {
            assert!(
                Interpreter::new(Program::parse(String::new()).unwrap(), b"", cells, false)
                    .is_err()
            );
        }
    }

    #[test]
    fn replacing_source_preserves_input_and_vm_options() {
        let mut tape = vm(",.>", 2, true);
        tape.set_input(b"A");
        for _ in 0..3 {
            tape.step().unwrap();
        }
        tape.set_program(Program::parse("-,.".into()).unwrap());
        assert_eq!(tape.program().source(), "-,.");
        assert!(tape.program().reads_input());
        assert_eq!(tape.memory(), &[0, 0]);
        assert_eq!(tape.current_ptr(), 0);
        assert_eq!(tape.total_step_count(), 0);
        assert!(tape.output().is_empty());
        assert_eq!(tape.unread_input(), tape.input());
        assert_eq!(tape.input(), b"A");
        assert_failure(&mut tape, "cell underflow");
    }

    #[test]
    fn tape_bounds_do_not_wrap() {
        let mut tape = vm(&(">".repeat(255) + "+>"), 256, false);
        for _ in 0..256 {
            assert!(tape.step().unwrap().is_some());
        }
        assert_eq!(tape.current_ptr(), 255);
        assert_eq!(tape.memory()[255], 1);
        assert_failure(&mut tape, "past right end of tape");
        assert_failure(&mut vm("<", 1, false), "past left end of tape");
        assert_failure(&mut vm(">", 1, true), "past right end of tape");
    }

    #[test]
    fn cell_arithmetic_wraps_unless_strict() {
        let mut tape = vm("-+", 1, false);
        tape.step().unwrap();
        assert_eq!(tape.memory(), &[255]);
        tape.step().unwrap();
        assert_eq!(tape.memory(), &[0]);
        assert_eq!(tape.step(), Ok(None));
        assert_eq!(tape.total_step_count(), 2);
        assert_failure(&mut vm("-", 1, true), "cell underflow");
        let mut strict = vm(&"+".repeat(256), 1, true);
        for _ in 0..255 {
            strict.step().unwrap();
        }
        assert_failure(&mut strict, "cell overflow");
    }

    #[test]
    fn empty_and_nested_programs_stop_at_the_end() {
        for (source, steps) in [("", 0), ("説明のみ", 0), ("[[]]", 1)] {
            let mut vm = vm(source, DEFAULT_CELLS, false);
            vm.step().unwrap();
            vm.step().unwrap();
            assert!(vm.end());
            assert_eq!(vm.total_step_count(), steps);
        }
    }

    #[test]
    fn eof_writes_zero_without_consuming_another_byte() {
        let mut tape = vm(",,.", 1, false);
        tape.set_input(b"A");
        tape.step().unwrap();
        assert_eq!(tape.memory(), b"A");
        tape.step().unwrap();
        assert_eq!(tape.input_pos, 1);
        assert!(tape.unread_input().is_empty());
        tape.step().unwrap();
        assert_eq!(tape.output(), &[0]);
        assert_eq!(tape.step(), Ok(None));
        assert_eq!(tape.output(), &[0]);
        assert_eq!(tape.total_step_count(), 3);
    }

    #[test]
    fn reads_and_writes_one_byte_per_instruction() {
        let mut tape = vm(",.,.,.>", 1, true);
        let bytes = "あ".as_bytes();
        tape.set_input(bytes);
        for i in 1..=3 {
            tape.step().unwrap();
            assert_eq!(tape.unread_input(), &bytes[i..]);
            tape.step().unwrap();
            assert_eq!(tape.output(), &bytes[..i]);
        }
        assert_failure(&mut tape, "past right end of tape");
        tape.reset();
        assert_eq!(tape.unread_input(), bytes);
        assert!(tape.output().is_empty());
        tape.step().unwrap();
        assert_eq!(tape.memory(), &[0xe3]);
    }

    #[test]
    fn output_limit_stops_before_appending() {
        let mut tape = vm("..", 1, false);
        tape.output.resize(MAX_OUTPUT - 1, 1);
        tape.step().unwrap();
        assert_eq!(tape.output().len(), MAX_OUTPUT);
        assert_failure(&mut tape, "output limit reached (16 MiB)");
    }

    #[test]
    fn sample_outputs_and_step_counts() {
        for (file, input, steps, output) in [
            ("hello.bf", "", 906, "Hello World!\n"),
            ("hello2.bf", "", 906, "Hello World!\n"),
            ("echo.bf", "Rust", 14, "Rust"),
            (
                "termbf.bf",
                "",
                959,
                "termbf - Terminal Brainf*ck visualizer",
            ),
        ] {
            let source = std::fs::read_to_string(format!("bf/{file}")).unwrap();
            let mut interpreter = Interpreter::new(
                Program::parse(source).unwrap(),
                input.as_bytes(),
                DEFAULT_CELLS,
                false,
            )
            .unwrap();
            for step in 0..steps {
                assert!(!interpreter.end(), "{file} ended at step {step}");
                interpreter.step().unwrap();
            }
            assert!(interpreter.end(), "{file}");
            assert_eq!(interpreter.total_step_count(), steps, "{file}");
            assert_eq!(interpreter.output(), output.as_bytes(), "{file}");
        }
    }
}
