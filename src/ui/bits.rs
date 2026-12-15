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
    let Some(ripple) = ripple(app, addr, value) else {
        return (fill, edge);
    };
    for bit in 0..8 {
        let strength = ripple.strength(bit);
        if strength == 0. {
            continue;
        }
        if value & (1 << bit) != 0 {
            fill[bit] = glow::blend(on, theme.flash, strength);
            edge[bit] = fill[bit];
        } else {
            fill[bit] = glow::blend(theme.panel, ripple.color, strength * 0.35);
            edge[bit] = glow::blend(theme.panel, ripple.color, strength);
        }
    }
    (fill, edge)
}

struct Ripple {
    changed: u8,
    color: Color,
    progress: f32,
    delay: f32,
    reverse: bool,
}

impl Ripple {
    fn strength(&self, bit: usize) -> f32 {
        if self.changed & (1 << bit) == 0 {
            return 0.;
        }
        let highest = 7 - self.changed.leading_zeros() as usize;
        let rank = if self.reverse { highest - bit } else { bit };
        let age = self.progress - rank as f32 * self.delay;
        // A pulse timestamp and its per-bit delay round independently.
        if age.abs() <= f32::EPSILON {
            return 1.;
        }
        if age < 0. {
            return 0.;
        }
        // Leave enough time for even the last bit of a wrapping write to fade.
        let fade = 1. - highest as f32 * self.delay;
        (1. - age / fade).max(0.)
    }
}

fn ripple(app: &App, addr: usize, value: u8) -> Option<Ripple> {
    let rewind = app.motion.rewind();
    let (change, progress, delay) = if let Some((event, t)) = rewind {
        if event.ptr_before != addr {
            return None;
        }
        (event.change, t, 0.1)
    } else {
        let pulse = app.motion.iter().rev().find(|p| {
            p.event.ptr_after == addr
                && matches!(p.event.change, Change::Write { .. } | Change::Input { .. })
        })?;
        // At 4/s peaks are 18 ms apart (10% of a write). At 16/s the
        // whole carry fits in one frame. Fast writes flash together.
        let delay = if pulse.is_fast() {
            0.
        } else {
            0.1 * 4. / pulse.rate as f32
        };
        let progress = match pulse.event.change {
            Change::Input { .. } => {
                pulse.age.as_secs_f32() / if pulse.is_fast() { 0.1 } else { 0.18 }
            }
            _ => pulse.progress(),
        };
        (pulse.event.change, progress, delay)
    };
    let (before, after, delay) = match change {
        Change::Write { before, after } => (before, after, delay),
        Change::Input { before, after, .. } => (before, after, 0.),
        _ => return None,
    };
    let reverse = rewind.is_some();
    let target = if reverse { before } else { after };
    if before == after || value != target {
        return None;
    }
    Some(Ripple {
        changed: before ^ after,
        color: app.theme.change(change),
        progress,
        delay,
        reverse,
    })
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
    fn packed_rows_keep_each_half_independent_and_settle_without_motion() {
        let mut app = example(",+", &[15]);
        step(&mut app, 4);
        step(&mut app, 4);
        let first = draw(&app, 4);
        let low = &first[(2, 3)];
        assert_eq!(low.symbol(), "▀");
        assert_eq!(low.fg, app.theme.panel);
        assert_eq!(low.bg, app.theme.add);
        assert_eq!(first[(5, 1)].symbol(), "▄");
        assert_eq!(first[(5, 1)].fg, app.theme.active);
        app.motion.elapse(Duration::from_millis(18));
        let second = draw(&app, 4);
        assert_eq!(second[(2, 3)].fg, app.theme.add);
        assert_ne!(second[(2, 3)].bg, app.theme.add);
        app.motion.elapse(Duration::from_millis(54));
        assert_eq!(draw(&app, 4)[(5, 1)].fg, app.theme.flash);
        app.motion.set_enabled(false);
        let settled = draw(&app, 4);
        assert_eq!(settled[(5, 1)].fg, app.theme.active);
        assert_eq!(settled[(2, 3)].symbol(), " ");
        assert_eq!(settled[(2, 3)].bg, app.theme.panel);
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
