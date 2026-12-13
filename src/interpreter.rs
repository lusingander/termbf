use crate::program::{Op, Position, Program};

pub const DEFAULT_CELLS: usize = 30_000;
const MAX_CELLS: usize = 16 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub position: Position,
    pub message: &'static str,
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.position.line + 1,
            self.position.column + 1,
            self.message
        )
    }
}

pub struct Interpreter {
    memory: Vec<u8>,
    ptr: usize,
    strict: bool,

    program: Program,
    cur: usize,
    input: String,
    output: String,

    step_count: usize,
}

impl Interpreter {
    pub fn new(program: Program, input: &str, cells: usize, strict: bool) -> Result<Self, String> {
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
            input: input.to_string(),
            output: String::new(),
            step_count: 0,
        })
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn set_input(&mut self, input: String) {
        self.input = input;
    }

    pub fn output(&self) -> &str {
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

    pub fn running(&self) -> bool {
        self.step_count > 0
    }

    pub fn reset(&mut self, input: &str) {
        self.memory.fill(0);
        self.ptr = 0;
        self.cur = 0;
        self.input = input.to_owned();
        self.output.clear();
        self.step_count = 0;
    }

    pub fn step(&mut self) -> Result<Option<()>, RuntimeError> {
        let Some(instruction) = self.program.instructions.get(self.cur) else {
            return Ok(None);
        };
        let error = |message| RuntimeError {
            position: instruction.position,
            message,
        };
        let steps = self
            .step_count
            .checked_add(1)
            .ok_or_else(|| error("step counter overflow"))?;
        let cells = self.memory.len();
        let value = &mut self.memory[self.ptr];
        let mut next = self.cur + 1;
        match instruction.op {
            Op::Plus if self.strict && *value == u8::MAX => return Err(error("cell overflow")),
            Op::Minus if self.strict && *value == 0 => return Err(error("cell underflow")),
            Op::Plus => *value = value.wrapping_add(1),
            Op::Minus => *value = value.wrapping_sub(1),
            Op::Right if self.ptr == cells - 1 => return Err(error("past right end of tape")),
            Op::Left if self.ptr == 0 => return Err(error("past left end of tape")),
            Op::Right => self.ptr += 1,
            Op::Left => self.ptr -= 1,
            Op::Open(close) if *value == 0 => next = close + 1,
            Op::Close(open) if *value != 0 => next = open + 1,
            Op::Open(_) | Op::Close(_) => {}
            Op::Output => self.output.push(*value as char),
            Op::Input => {
                let mut chars = self.input.chars();
                *value = chars.next().unwrap_or_default() as u8;
                self.input = chars.collect();
            }
        }
        self.cur = next;
        self.step_count = steps;
        Ok(Some(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vm(source: &str, cells: usize, strict: bool) -> Interpreter {
        Interpreter::new(Program::parse(source.into()).unwrap(), "", cells, strict).unwrap()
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
                vm.output.clone(),
            )
        };
        let before = state(vm);
        assert_eq!(vm.step(), Err(RuntimeError { position, message }));
        assert_eq!(state(vm), before);
    }

    #[test]
    fn rejects_invalid_tape_sizes() {
        for cells in [0, MAX_CELLS + 1, usize::MAX] {
            assert!(
                Interpreter::new(Program::parse(String::new()).unwrap(), "", cells, false).is_err()
            );
        }
    }

    #[test]
    fn tape_bounds_do_not_wrap() {
        let mut tape = vm(&(">".repeat(255) + "+>"), 256, false);
        for _ in 0..256 {
            assert_eq!(tape.step(), Ok(Some(())));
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
            let mut interpreter =
                Interpreter::new(Program::parse(source).unwrap(), input, DEFAULT_CELLS, false)
                    .unwrap();
            for step in 0..steps {
                assert!(!interpreter.end(), "{file} ended at step {step}");
                interpreter.step().unwrap();
            }
            assert!(interpreter.end(), "{file}");
            assert_eq!(interpreter.total_step_count(), steps, "{file}");
            assert_eq!(interpreter.output(), output, "{file}");
        }
    }
}
