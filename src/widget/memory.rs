use crate::theme::ColorTheme;
use ratatui::{buffer::Buffer, layout::Rect, style::Style, widgets::Widget};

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

    // Leave a gutter on each side of a Bits or Bars column.
    pub fn column_radius(self) -> u16 {
        (self.width / self.count).saturating_sub(3) as u16 / 2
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

    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Decimal => "DEC",
            Self::Ascii => "ASCII",
        }
    }

    pub(crate) fn label(self, value: u8) -> String {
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
    pub theme: &'a ColorTheme,
    pub window: TapeWindow,
    pub bytes: &'a [u8],
    pub ptr: usize,
    pub format: ValueFormat,
}

impl Widget for Memory<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        self.render_row(area, buf, 0);
    }
}

impl Memory<'_> {
    // Keep the active row aligned with Trace even when the first or last row is partial.
    pub fn render_neighbors(&self, buf: &mut Buffer, extra: Rect, current: &mut Rect) {
        let cols = self.window.count;
        let before = self.window.base.div_ceil(cols);
        let after = self
            .bytes
            .len()
            .saturating_sub(self.window.base + cols)
            .div_ceil(cols);
        let rows = usize::from(extra.height / 2).min(before + after);
        let above = (rows / 2).max(rows.saturating_sub(after)).min(before);
        current.y = extra.bottom() - ((rows - above) * 2) as u16;
        for i in 0..=rows {
            if i == above {
                continue;
            }
            let delta = i as isize - above as isize;
            let y = if i < above {
                current.y - ((above - i) * 2) as u16
            } else {
                current.bottom() + ((i - above - 1) * 2) as u16
            };
            self.render_row(
                Rect::new(extra.x, y, extra.width, 2),
                buf,
                delta * cols as isize,
            );
        }
    }

    fn render_row(&self, area: Rect, buf: &mut Buffer, offset: isize) {
        if area.height < 2 || area.width < 2 || usize::from(area.width) != self.window.width {
            return;
        }
        let window = self.window;
        for i in 0..window.count {
            let column = window.base + i;
            let Some(address) = column.checked_add_signed(offset) else {
                continue;
            };
            let Some(&value) = self.bytes.get(address) else {
                continue;
            };
            let center = area.x + window.center(column).unwrap();
            let left = area.x + (i * window.width / window.count) as u16;
            let right = area.x + ((i + 1) * window.width / window.count) as u16;
            let active = address == self.ptr;
            let theme = self.theme;
            let y = area.bottom() - 2;
            let addr = format!("{address:02}");
            let label = self.format.label(value);
            let mut style = Style::new().fg(theme.secondary);
            if offset == 0 {
                style = style.bg(theme.panel);
                buf.set_style(Rect::new(left, y, right - left, 2), style);
            }
            if active {
                // Keep the highlight close to the digits even on very wide tapes.
                let width = (addr.len().max(label.len()) as u16 + 2).min(right - left);
                let start = (center - width / 2).clamp(left, right - width);
                style = Style::new().bg(theme.active).fg(theme.ink);
                buf.set_style(Rect::new(start, y, width, 2), style);
                if area.height >= 3 {
                    buf.set_string(center, y - 1, "▼", theme.active);
                }
            }
            if addr.len() > usize::from(right - left) {
                continue;
            }
            let address_style = if active { style } else { style.fg(theme.muted) };
            let value_style = if !active && value == 0 {
                style
            } else {
                style.bold()
            };
            buf.set_string(center - addr.len() as u16 / 2, y, addr, address_style);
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
        let theme = ColorTheme::default();
        let mut bytes = vec![0; 70_000];
        bytes[69_999] = 0xff;
        for width in [24, 40, 60, 80, 120] {
            let window = TapeWindow::follow(0, 69_999, bytes.len(), width);
            assert_eq!(window.base + window.count, bytes.len());
            let area = Rect::new(0, 0, width, 3);
            let mut buf = Buffer::empty(area);
            Memory {
                theme: &theme,
                window,
                bytes: &bytes,
                format: ValueFormat::Hex,
                ptr: 69_999,
            }
            .render(area, &mut buf);
            let x = window.center(69_999).unwrap();
            assert_eq!(buf[(x, 0)].symbol(), "▼");
            assert_eq!(buf[(x, 2)].symbol(), "F");
            assert_eq!(buf[(x, 2)].bg, theme.active);
            let addr: String = (x - 2..=x + 2).map(|x| buf[(x, 1)].symbol()).collect();
            assert_eq!(addr, "69999");
        }
    }

    #[test]
    fn tape_rows_keep_partial_edges_aligned_and_show_each_address_once() {
        let theme = ColorTheme::default();
        let bytes = (0..19).collect::<Vec<u8>>();
        for base in [0, 5, 11] {
            let ptr = base + 3;
            let window = TapeWindow::follow(base, ptr, bytes.len(), 80);
            let memory = Memory {
                theme: &theme,
                window,
                bytes: &bytes,
                ptr,
                format: ValueFormat::Decimal,
            };
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 8));
            let mut current = Rect::new(0, 6, 80, 2);
            memory.render_neighbors(&mut buf, Rect::new(0, 0, 80, 6), &mut current);
            memory.render(current, &mut buf);
            assert_eq!(
                buf[(window.center(ptr).unwrap(), current.y)].bg,
                theme.active
            );
            let mut seen = Vec::new();
            for y in (0..8).step_by(2) {
                for x in (5..80).step_by(10) {
                    let addr: String = (x - 1..=x).map(|col| buf[(col, y)].symbol()).collect();
                    if !addr.trim().is_empty() {
                        let value: String = (x - 1..=x + 1)
                            .map(|col| buf[(col, y + 1)].symbol())
                            .collect();
                        let addr = addr.parse::<u8>().unwrap();
                        assert_eq!(value.trim().parse::<u8>().unwrap(), addr);
                        seen.push(addr);
                    }
                }
            }
            assert_eq!(seen, bytes);
        }
    }
}
