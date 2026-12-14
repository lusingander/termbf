use ratatui::{buffer::Buffer, layout::Rect, style::Color};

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
        let (fill, edge) = column_colors(app, addr, value);
        for row in 0..rows {
            let bit = 7 - row * if packed { 2 } else { 1 };
            let y = top + row;
            if addr == window.base && !packed {
                buf[(0, y)]
                    .set_char(char::from(b'0' + bit as u8))
                    .set_fg(theme.muted);
            }
            for x in center - radius..=center + radius {
                let colors = if radius >= 2 && x.abs_diff(center) == radius {
                    &edge
                } else {
                    &fill
                };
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
                buf[(x, y)].set_char(symbol).set_fg(fg).set_bg(bg);
            }
        }
    }
}

// Keep the center legible even when the edges of a cleared bit are glowing.
fn column_colors(app: &App, addr: usize, value: u8) -> ([Color; 8], [Color; 8]) {
    let theme = &app.theme;
    let on = if addr == app.interpreter.current_ptr() {
        theme.active
    } else {
        theme.accent
    };
    let mut fill = std::array::from_fn(|bit| {
        if value & (1 << bit) != 0 {
            on
        } else {
            theme.panel
        }
    });
    let mut edge = fill;
    // Packed rows need both colors to represent the two halves of a block.
    // Without color, retain the glyph for the committed pair of bits.
    if app.monochrome {
        return (fill, edge);
    }
    for pulse in app
        .motion
        .iter()
        .rev()
        .filter(|p| p.event.ptr_after == addr)
    {
        let change = pulse.event.change;
        let (Change::Write { before, after } | Change::Input { before, after, .. }) = change else {
            continue;
        };
        let changed = before ^ after;
        if changed == 0 || after != value {
            break;
        }
        // At 4/s successive bits peak 18 ms apart. At 16/s the entire
        // carry fits in one frame. Faster playback and input flash together.
        let delay = if pulse.is_fast() || matches!(change, Change::Input { .. }) {
            0.
        } else {
            72. / pulse.rate as f32
        };
        let elapsed = pulse.age.as_secs_f32() * 1000.;
        let duration = if pulse.is_fast() { 100. } else { 180. };
        let highest = 7 - changed.leading_zeros() as usize;
        let fade = duration - highest as f32 * delay;
        for bit in 0..=highest {
            let mask = 1 << bit;
            let age = elapsed - bit as f32 * delay;
            if changed & mask == 0 || age < 0. || age >= fade {
                continue;
            }
            let strength = 1. - age / fade;
            if value & mask != 0 {
                fill[bit] = glow::blend(on, theme.flash, strength);
                edge[bit] = fill[bit];
            } else {
                let color = theme.change(change);
                fill[bit] = glow::blend(theme.panel, color, strength * 0.35);
                edge[bit] = glow::blend(theme.panel, color, strength);
            }
        }
        break;
    }
    (fill, edge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::Interpreter, program::Program};
    use std::time::Duration;

    fn example(source: &str, input: &[u8]) -> App {
        let program = Program::parse(source.into()).unwrap();
        App::new(Interpreter::new(program, input, 8, false).unwrap(), false)
    }

    fn step(app: &mut App, rate: u64) {
        let event = app.interpreter.step().unwrap().unwrap();
        app.motion.start(event, false, rate);
    }

    fn draw(app: &App, rows: u16) -> Buffer {
        let area = Rect::new(0, 0, 80, rows);
        let mut buf = Buffer::empty(area);
        render(&mut buf, area, app.tape_window(80), app);
        buf
    }

    #[test]
    fn carry_and_borrow_light_changed_bits_from_the_bottom() {
        for (op, before, after) in [(",+", 15, 16), (",-", 16, 15)] {
            let mut app = example(op, &[before]);
            step(&mut app, 4);
            step(&mut app, 4);
            assert_eq!(app.interpreter.memory()[0], after);
            for bit in 0..5 {
                let frame = draw(&app, 8);
                let y = 7 - bit;
                if after & (1 << bit) != 0 {
                    assert_eq!(frame[(5, y)].fg, app.theme.flash);
                } else {
                    let tint = if before == 15 {
                        app.theme.add
                    } else {
                        app.theme.subtract
                    };
                    assert_eq!(frame[(2, y)].bg, tint);
                    assert_eq!(frame[(5, y)].bg, glow::blend(app.theme.panel, tint, 0.35));
                }
                // Higher bits already show the committed value before the light arrives.
                for next in bit + 1..8 {
                    let cell = &frame[(5, 7 - next)];
                    assert_eq!(cell.bg, app.theme.panel);
                    if after & (1 << next) != 0 {
                        assert_eq!(cell.fg, app.theme.active);
                    }
                }
                app.motion.elapse(Duration::from_millis(18));
            }
            app.motion.elapse(Duration::from_millis(90));
            let settled = draw(&app, 8);
            app.motion.clear();
            assert_eq!(draw(&app, 8), settled);
        }
    }

    #[test]
    fn input_flashes_only_changed_bits_together_including_eof() {
        let mut app = example(",,,,", &[0x81, 0x83, 0x83]);
        step(&mut app, 4);
        let first = draw(&app, 8);
        for bit in 0..8 {
            let cell = &first[(5, 7 - bit)];
            if matches!(bit, 0 | 7) {
                assert_eq!(cell.fg, app.theme.flash);
            } else {
                assert_eq!(cell.bg, app.theme.panel);
            }
        }
        step(&mut app, 4);
        let second = draw(&app, 8);
        assert_eq!(second[(5, 6)].fg, app.theme.flash);
        assert_eq!(second[(5, 7)].fg, app.theme.active);
        step(&mut app, 4);
        assert_eq!(draw(&app, 8)[(5, 6)].fg, app.theme.active);
        step(&mut app, 4);
        let eof = draw(&app, 8);
        for y in [0, 6, 7] {
            assert_eq!(eof[(2, y)].bg, app.theme.io);
        }
    }

    #[test]
    fn wrap_reaches_the_last_bit_before_the_next_step_at_every_rate() {
        for rate in [4, 16, 48, 160] {
            let mut app = example("-", &[]);
            step(&mut app, rate);
            let first = draw(&app, 8);
            assert_eq!(first[(5, 7)].fg, app.theme.flash);
            assert_eq!(first[(5, 0)].fg == app.theme.flash, rate >= 48);
            app.motion.drawn();
            let ms = match rate {
                4 => 135,
                16 => 34,
                _ => 5,
            };
            app.motion.elapse(Duration::from_millis(ms));
            assert_ne!(draw(&app, 8)[(5, 0)].fg, app.theme.active);
            app.motion.elapse(Duration::from_millis(180));
            assert_eq!(draw(&app, 8)[(5, 0)].fg, app.theme.active);
        }
    }
}
