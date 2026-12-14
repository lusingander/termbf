use ratatui::{buffer::Buffer, layout::Rect};

use super::{App, Change, glow};
use crate::widget::memory::TapeWindow;

pub(super) fn render(buf: &mut Buffer, area: Rect, window: TapeWindow, app: &App) {
    let theme = &app.theme;
    if area.height < 4 {
        return;
    }
    let packed = area.height < 8;
    let rows = if packed { 4 } else { 8 };
    let top = area.bottom() - rows - (area.height - rows) / 2;
    let radius = window.column_radius();
    for addr in window.base..window.base + window.count {
        let center = window.center(addr).unwrap();
        let value = app.interpreter.memory()[addr];
        let on = if addr == app.interpreter.current_ptr() {
            theme.active
        } else {
            theme.accent
        };
        let mut colors = [theme.panel; 8];
        for (bit, color) in colors.iter_mut().enumerate() {
            if value & (1 << bit) != 0 {
                *color = on;
            }
        }
        // Packed flashes need two colors to encode both halves of a block.
        // Without color, keep the glyph for the committed pair of bits.
        for pulse in app
            .motion
            .iter()
            .rev()
            .filter(|p| !app.monochrome && p.event.ptr_after == addr)
        {
            let (Change::Write { before, after } | Change::Input { before, after, .. }) =
                pulse.event.change
            else {
                continue;
            };
            let strength = (1. - pulse.age.as_secs_f32() / 0.18).max(0.);
            for (bit, color) in colors.iter_mut().enumerate() {
                if (before ^ after) & (1 << bit) != 0 {
                    *color = glow::blend(*color, theme.flash, strength);
                }
            }
            break;
        }

        for row in 0..rows {
            let bit = 7 - row * if packed { 2 } else { 1 };
            let y = top + row;
            if addr == window.base && !packed {
                buf[(0, y)]
                    .set_char(char::from(b'0' + bit as u8))
                    .set_fg(theme.muted);
            }
            let upper = colors[bit as usize];
            let (symbol, fg, bg) = if packed {
                let lower = colors[bit as usize - 1];
                match (value >> (bit - 1)) & 3 {
                    0 if upper == lower => (' ', theme.panel, upper),
                    1 => ('▄', lower, upper),
                    3 if upper == lower => ('█', upper, theme.panel),
                    _ => ('▀', upper, lower),
                }
            } else if value & (1 << bit) != 0 {
                ('█', upper, theme.panel)
            } else {
                (' ', theme.panel, upper)
            };
            for x in center - radius..=center + radius {
                buf[(x, y)].set_char(symbol).set_fg(fg).set_bg(bg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::Interpreter, program::Program};
    use std::time::Duration;

    #[test]
    fn only_changed_bits_flash_on_input_and_carry() {
        let program = Program::parse(",+".into()).unwrap();
        let mut app = App::new(Interpreter::new(program, &[3], 1, false).unwrap(), false);
        let draw = |app: &App| {
            let area = Rect::new(0, 0, 24, 8);
            let mut buf = Buffer::empty(area);
            render(&mut buf, area, app.tape_window(24), app);
            buf
        };
        for changed in [2, 3] {
            let event = app.interpreter.step().unwrap().unwrap();
            app.motion.start(event, false, 4);
            let flash = draw(&app);
            app.motion.elapse(Duration::from_millis(180));
            let settled = draw(&app);
            for bit in 0..8 {
                let pos = (12, 7 - bit);
                assert_eq!(flash[pos] != settled[pos], bit < changed);
            }
        }
    }
}
