use crate::program::{Op, Position, Program};

pub struct Interpreter {
    memory: Vec<u8>,
    ptr: u8,

    program: Program,
    cur: usize,
    input: String,
    output: String,

    step_count: usize,
}

impl Interpreter {
    pub fn new(program: Program, input: &str) -> Interpreter {
        Interpreter {
            memory: vec![0; u8::MAX as usize],
            ptr: 0,
            program,
            cur: 0,
            input: input.to_string(),
            output: String::new(),
            step_count: 0,
        }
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

    pub fn memory(&self) -> &Vec<u8> {
        &self.memory
    }

    pub fn current_ptr(&self) -> u8 {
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

    pub fn step(&mut self) {
        let Some(instruction) = self.program.instructions.get(self.cur) else {
            return;
        };
        let value = &mut self.memory[self.ptr as usize];
        let mut next = self.cur + 1;
        match instruction.op {
            Op::Plus => *value = value.checked_add(1).unwrap(),
            Op::Minus => *value = value.checked_sub(1).unwrap(),
            Op::Right => self.ptr = self.ptr.checked_add(1).unwrap(),
            Op::Left => self.ptr = self.ptr.checked_sub(1).unwrap(),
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
        self.step_count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_nested_programs_stop_at_the_end() {
        for (source, steps) in [("", 0), ("説明のみ", 0), ("[[]]", 1)] {
            let mut vm = Interpreter::new(Program::parse(source.into()).unwrap(), "");
            vm.step();
            vm.step();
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
            let mut interpreter = Interpreter::new(Program::parse(source).unwrap(), input);
            for step in 0..steps {
                assert!(!interpreter.end(), "{file} ended at step {step}");
                interpreter.step();
            }
            assert!(interpreter.end(), "{file}");
            assert_eq!(interpreter.total_step_count(), steps, "{file}");
            assert_eq!(interpreter.output(), output, "{file}");
        }
    }
}
