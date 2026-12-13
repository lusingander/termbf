use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    widgets::{Block, BlockExt, Widget},
};

const DIVIDER: &str = "│";

pub struct Memory<'a> {
    block: Option<Block<'a>>,
    style: Style,
    ptr_style: Style,
    memory: &'a [u8],
    current_ptr: usize,
}

impl<'a> Memory<'a> {
    pub fn new(memory: &'a [u8], current_ptr: usize) -> Memory<'a> {
        Memory {
            block: None,
            style: Style::default(),
            ptr_style: Style::default(),
            memory,
            current_ptr,
        }
    }

    pub fn block(mut self, block: Block<'a>) -> Memory<'a> {
        self.block = Some(block);
        self
    }

    pub fn style<S: Into<Style>>(mut self, style: S) -> Memory<'a> {
        self.style = style.into();
        self
    }

    pub fn ptr_style<S: Into<Style>>(mut self, style: S) -> Memory<'a> {
        self.ptr_style = style.into();
        self
    }
}

impl Widget for Memory<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        self.block.clone().render(area, buf);
        let inner = self.block.inner_if_some(area);
        self.render_memory(inner, buf);
    }
}

impl Memory<'_> {
    fn render_memory(&self, text_area: Rect, buf: &mut Buffer) {
        let count = (usize::from(text_area.width) + 1) / 3;
        if count == 0 || text_area.height == 0 {
            return;
        }
        let start = self
            .current_ptr
            .saturating_sub(count / 2)
            .min(self.memory.len().saturating_sub(count));
        for (offset, value) in self.memory[start..].iter().take(count).enumerate() {
            let x = text_area.x + offset as u16 * 3;
            if offset > 0 {
                buf.set_string(x - 1, text_area.y, DIVIDER, self.style);
            }
            let style = if start + offset == self.current_ptr {
                self.ptr_style
            } else {
                self.style
            };
            buf.set_string(x, text_area.y, format!("{value:02X}"), style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    #[test]
    fn keeps_the_last_cell_visible_even_beyond_terminal_coordinates() {
        let mut tape = vec![0; 70_000];
        tape[69_999] = 0xff;
        for width in [0, 1, 2, 8] {
            let area = Rect::new(0, 0, width, 1);
            let mut buf = Buffer::empty(area);
            Memory::new(&tape, 69_999)
                .ptr_style(Style::new().fg(Color::Yellow))
                .render(area, &mut buf);
            if width >= 2 {
                assert_eq!(buf[(width - 2, 0)].symbol(), "F");
                assert_eq!(buf[(width - 1, 0)].fg, Color::Yellow);
            }
        }
    }
}
