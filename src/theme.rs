use ratatui::style::Color;

use crate::interpreter::Change;

pub struct ColorTheme {
    pub background: Color,
    pub panel: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub comment: Color,
    pub guide: Color,
    pub accent: Color,
    pub active: Color,
    pub ink: Color,
    pub selection: Color,
    pub notice: Color,
    pub error: Color,
    pub flash: Color,
    pub add: Color,
    pub subtract: Color,
    pub movement: Color,
    pub branch: Color,
    pub io: Color,
    pub output: Color,
}

impl Default for ColorTheme {
    fn default() -> Self {
        let gold = Color::Rgb(255, 220, 113);
        let mint = Color::Rgb(81, 224, 197);
        Self {
            background: Color::Rgb(13, 19, 27),
            panel: Color::Rgb(21, 34, 46),
            text: Color::Rgb(232, 239, 244),
            secondary: Color::Rgb(191, 206, 219),
            muted: Color::Rgb(146, 168, 189),
            comment: Color::Rgb(121, 142, 163),
            guide: Color::Rgb(43, 59, 73),
            accent: mint,
            active: Color::Rgb(212, 231, 97),
            ink: Color::Rgb(13, 19, 27),
            selection: Color::Rgb(42, 73, 114),
            notice: gold,
            error: Color::Rgb(255, 102, 122),
            flash: Color::Rgb(255, 255, 255),
            add: mint,
            subtract: Color::Rgb(255, 137, 105),
            movement: Color::Rgb(86, 186, 202),
            branch: Color::Rgb(192, 154, 255),
            io: gold,
            output: mint,
        }
    }
}

impl ColorTheme {
    pub fn change(&self, change: Change) -> Color {
        match change {
            Change::Write { before, after } if after == before.wrapping_sub(1) => self.subtract,
            Change::Write { .. } => self.add,
            Change::Move => self.movement,
            Change::Branch { .. } => self.branch,
            Change::Input { .. } | Change::Output { .. } => self.io,
        }
    }

    pub fn instruction(&self, byte: u8) -> Color {
        match byte {
            b'+' => self.add,
            b'-' => self.subtract,
            b'>' | b'<' => self.movement,
            b'[' | b']' => self.branch,
            b'.' | b',' => self.io,
            _ => self.comment,
        }
    }
}
