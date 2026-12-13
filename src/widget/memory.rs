use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

#[derive(Clone, Copy, Debug)]
pub struct TapeWindow {
    pub base: usize,
    pub count: usize,
    width: usize,
}

impl TapeWindow {
    pub fn follow(base: usize, ptr: usize, cells: usize, width: u16) -> Self {
        let width = usize::from(width);
        let digits = (cells - 1).to_string().len().max(2);
        let count = (width / (digits + 3)).clamp(1, 8).min(cells);
        let mut base = base.min(cells - count);
        let margin = usize::from(count >= 4);
        if ptr < base + margin {
            base = ptr.saturating_sub(margin);
        } else if ptr + margin >= base + count {
            base = (ptr + margin + 1 - count).min(cells - count);
        }
        Self { base, count, width }
    }

    // Shared by the tape and any history projected above it.
    pub fn center(self, address: usize) -> Option<u16> {
        let i = address.checked_sub(self.base)?;
        (i < self.count).then(|| ((2 * i + 1) * self.width / (2 * self.count)) as u16)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueFormat {
    Hex,
    Decimal,
    Ascii,
}

impl ValueFormat {
    pub fn next(self) -> Self {
        match self {
            Self::Hex => Self::Decimal,
            Self::Decimal => Self::Ascii,
            Self::Ascii => Self::Hex,
        }
    }

    fn label(self, value: u8) -> String {
        match self {
            Self::Hex => format!("{value:02X}"),
            Self::Decimal => format!("{value:3}"),
            Self::Ascii => ascii(value),
        }
    }
}

pub(crate) fn ascii(byte: u8) -> String {
    match byte {
        b' ' => "SP".into(),
        b'!'..=b'~' => char::from(byte).to_string(),
        _ => ".".into(),
    }
}

pub struct Memory<'a> {
    pub window: TapeWindow,
    pub bytes: &'a [u8],
    pub ptr: usize,
    pub format: ValueFormat,
}

impl Widget for Memory<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.height < 2 || area.width < 2 || usize::from(area.width) != self.window.width {
            return;
        }
        let window = self.window;
        for i in 0..window.count {
            let address = window.base + i;
            let value = self.bytes[address];
            let center = area.x + window.center(address).unwrap();
            let left = area.x + (i * window.width / window.count) as u16;
            let right = area.x + ((i + 1) * window.width / window.count) as u16;
            let active = address == self.ptr;
            let style = if active {
                Style::new().bg(Color::Yellow).fg(Color::Black).bold()
            } else {
                Style::new().bg(Color::Rgb(21, 34, 46)).fg(Color::Gray)
            };
            let y = area.bottom() - 2;
            buf.set_style(Rect::new(left, y, right - left, 2), style);
            if active && area.height >= 3 {
                buf.set_string(center, y - 1, "▼", Style::new().fg(Color::Yellow));
            }
            let addr = format!("{address:02}");
            if addr.len() > usize::from(right - left) {
                continue;
            }
            let address_style = if active {
                style
            } else {
                style.fg(Color::DarkGray)
            };
            let value_style = if !active && value == 0 {
                address_style
            } else {
                style
            };
            buf.set_string(center - addr.len() as u16 / 2, y, addr, address_style);
            let label = self.format.label(value);
            buf.set_string(center - label.len() as u16 / 2, y + 1, label, value_style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_formats_cycle_and_keep_nonprinting_bytes_visible() {
        let hex = ValueFormat::Hex;
        assert_eq!(hex.label(10), "0A");
        let dec = hex.next();
        assert_eq!(dec.label(10), " 10");
        assert_eq!(dec.label(255), "255");
        let ascii = dec.next();
        assert_eq!(ascii.label(32), "SP");
        assert_eq!(ascii.label(65), "A");
        for byte in [0, 10, 127, 255] {
            assert_eq!(ascii.label(byte), ".");
        }
        assert_eq!(ascii.next(), hex);
    }

    #[test]
    fn stable_window_has_room_to_move_and_clips_offscreen_history() {
        let mut view = TapeWindow::follow(0, 0, 30_000, 80);
        for ptr in 0..=6 {
            view = TapeWindow::follow(view.base, ptr, 30_000, 80);
            assert_eq!((view.base, view.count), (0, 8));
        }
        assert_eq!(view.center(0), Some(5));
        assert_eq!(view.center(7), Some(75));
        view = TapeWindow::follow(view.base, 7, 30_000, 80);
        assert_eq!(view.base, 1);
        assert_eq!(view.center(0), None);
        assert_eq!(view.center(9), None);
        assert_eq!(TapeWindow::follow(1, 6, 30_000, 80).base, 1);
        assert_eq!(TapeWindow::follow(1, 1, 30_000, 80).base, 0);
    }

    #[test]
    fn shows_the_final_address_and_value_after_resize() {
        let mut bytes = vec![0; 70_000];
        bytes[69_999] = 0xff;
        for width in [24, 40, 60, 80, 120] {
            let window = TapeWindow::follow(0, 69_999, bytes.len(), width);
            assert_eq!(window.base + window.count, bytes.len());
            let area = Rect::new(0, 0, width, 3);
            let mut buf = Buffer::empty(area);
            Memory {
                window,
                bytes: &bytes,
                format: ValueFormat::Hex,
                ptr: 69_999,
            }
            .render(area, &mut buf);
            let x = window.center(69_999).unwrap();
            assert_eq!(buf[(x, 0)].symbol(), "▼");
            assert_eq!(buf[(x, 2)].symbol(), "F");
            assert_eq!(buf[(x, 2)].bg, Color::Yellow);
            let addr: String = (x - 2..=x + 2).map(|x| buf[(x, 1)].symbol()).collect();
            assert_eq!(addr, "69999");
        }
    }
}
