use std::{fmt, ops::Range};

#[derive(Debug)]
pub struct Program {
    source: String,
    reads_input: bool,
    lines: Vec<Range<usize>>,
    pub instructions: Vec<Instruction>,
}

#[derive(Debug, Clone, Copy)]
pub struct Instruction {
    pub op: Op,
    pub position: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Plus,
    Minus,
    Right,
    Left,
    Open(usize),
    Close(usize),
    Output,
    Input,
}

/// Zero-based source coordinates. Column counts Unicode scalars, not terminal cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
    byte: usize,
}

impl Position {
    pub fn bytes(self) -> Range<usize> {
        // All eight instructions are ASCII.
        self.byte..self.byte + 1
    }
}

#[derive(Debug)]
pub struct ParseError {
    bracket: char,
    pub position: Position,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: unmatched '{}'",
            self.position.line + 1,
            self.position.column + 1,
            self.bracket
        )
    }
}

impl Program {
    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn reads_input(&self) -> bool {
        self.reads_input
    }

    pub fn lines(&self) -> impl ExactSizeIterator<Item = (usize, &str)> + DoubleEndedIterator {
        self.lines
            .iter()
            .map(|range| (range.start, &self.source[range.clone()]))
    }

    pub fn parse(source: String) -> Result<Self, ParseError> {
        let mut instructions: Vec<Instruction> = Vec::new();
        let mut stack = Vec::new();
        let mut reads_input = false;
        let mut lines = Vec::new();
        let mut start = 0;
        let mut column = 0;
        for (byte, ch) in source.char_indices() {
            let position = Position {
                line: lines.len(),
                column,
                byte,
            };
            column += 1;
            let op = match ch {
                '\n' => {
                    let end = if source[..byte].ends_with('\r') {
                        byte - 1
                    } else {
                        byte
                    };
                    lines.push(start..end);
                    start = byte + 1;
                    column = 0;
                    continue;
                }
                '+' => Op::Plus,
                '-' => Op::Minus,
                '>' => Op::Right,
                '<' => Op::Left,
                '.' => Op::Output,
                ',' => {
                    reads_input = true;
                    Op::Input
                }
                '[' => {
                    stack.push(instructions.len());
                    Op::Open(0) // Filled in when the matching ']' is found.
                }
                ']' => {
                    let open = stack.pop().ok_or(ParseError {
                        bracket: ch,
                        position,
                    })?;
                    instructions[open].op = Op::Open(instructions.len());
                    Op::Close(open)
                }
                _ => continue,
            };
            instructions.push(Instruction { op, position });
        }
        if let Some(open) = stack.pop() {
            return Err(ParseError {
                bracket: '[',
                position: instructions[open].position,
            });
        }
        if start < source.len() {
            lines.push(start..source.len());
        }
        Ok(Self {
            lines,
            source,
            reads_input,
            instructions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_commands_to_original_utf8_source() {
        let source = "あ+説明\r\n例 >移動<-,.[]\n";
        let program = Program::parse(source.into()).unwrap();
        assert_eq!(program.source, source);
        let commands: String = program
            .instructions
            .iter()
            .map(|i| &program.source[i.position.bytes()])
            .collect();
        assert_eq!(commands, "+><-,.[]");
        let first = program.instructions[0].position;
        assert_eq!((first.line, first.column, first.bytes()), (0, 1, 3..4));
        let next = program.instructions[1].position;
        assert_eq!((next.line, next.column, next.bytes()), (1, 2, 16..17));
    }

    #[test]
    fn nested_brackets_point_to_each_other() {
        let program = Program::parse("[[]]".into()).unwrap();
        let ops: Vec<_> = program.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, [Op::Open(3), Op::Open(2), Op::Close(1), Op::Close(0)]);
    }

    #[test]
    fn reports_original_location_of_unmatched_bracket() {
        for (source, expected) in [
            ("][", "1:1: unmatched ']'"),
            ("あ[\n[]", "1:2: unmatched '['"),
            ("[[]]\r\n日本語]", "2:4: unmatched ']'"),
        ] {
            assert_eq!(
                Program::parse(source.into()).unwrap_err().to_string(),
                expected
            );
        }
    }
}
