use ratatui::{buffer::Buffer, layout::Rect, style::Color};

use super::{App, Change, glow};
use crate::widget::memory::TapeWindow;

// Round to eighths of a terminal row, reserving empty and full for the endpoints.
fn height(value: u8, rows: u16) -> u32 {
    let full = u32::from(rows) * 8;
    match value {
        0 => 0,
        255 => full,
        _ => ((u32::from(value) * full + 127) / 255).clamp(1, full - 1),
    }
}

pub(super) fn render(buf: &mut Buffer, area: Rect, window: TapeWindow, app: &App) {
    let theme = &app.theme;
    if area.is_empty() {
        return;
    }
    let radius = window.column_radius();
    let blocks = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    for addr in window.base..window.base + window.count {
        let center = area.x + window.center(addr).unwrap();
        let color = if addr == app.interpreter.current_ptr() {
            theme.active
        } else {
            theme.accent
        };
        let value = app.interpreter.memory()[addr];
        let mut remaining = height(value, area.height);
        for y in (area.top()..area.bottom()).rev() {
            let symbol = blocks[remaining.min(8) as usize];
            for x in center - radius..=center + radius {
                buf[(x, y)]
                    .set_char(symbol)
                    .set_fg(color)
                    .set_bg(theme.panel);
            }
            remaining = remaining.saturating_sub(8);
        }
        if !app.monochrome {
            let column = Rect::new(center - radius, area.y, radius * 2 + 1, area.height);
            highlight_change(buf, column, app, addr, value);
        }
    }
}

// Keep every block at its committed height, even when a step rounds to the
// same eighth of a row. Only the gutters carry extra symbols.
fn highlight_change(buf: &mut Buffer, column: Rect, app: &App, addr: usize, value: u8) {
    let rewind = app.motion.rewind();
    let (change, t, fast) = if let Some((event, progress)) = rewind {
        if event.ptr_before != addr {
            return;
        }
        (event.change, progress, false)
    } else if let Some(pulse) = app.motion.cell_pulse(addr) {
        (pulse.event.change, pulse.progress(), pulse.is_fast())
    } else {
        return;
    };
    let (before, after) = match change {
        Change::Write { before, after } | Change::Input { before, after, .. } => (before, after),
        _ => return,
    };
    // Keep the instruction color in sync with UNDO, but point toward the restored level.
    let (from, to) = if rewind.is_some() {
        (after, before)
    } else {
        (before, after)
    };
    if from == to || to != value {
        return;
    }
    let theme = &app.theme;
    let color = theme.change(change);
    let fade = 1. - t;
    let tip = |v| column.bottom() - 1 - (height(v, column.height).saturating_sub(1) / 8) as u16;
    let y = tip(to);
    light_row(buf, column, y, color, fade);

    let input = matches!(change, Change::Input { .. });
    let wrap = !input && from.abs_diff(to) == 255;
    if input || wrap {
        // Leave a short reference mark at the old level. A wrap crosses
        // the scale boundary without sweeping through intervening values.
        let old = tip(from);
        if old != y {
            light_row(buf, column, old, color, fade * 0.45);
            buf[(column.x - 1, old)].set_char('─').set_fg(glow::blend(
                theme.background,
                color,
                fade,
            ));
        }
        if input {
            return;
        }
    }

    let up = to == from.wrapping_add(1);
    let symbol = match (wrap, up) {
        (true, true) => '↻',
        (true, false) => '↺',
        (false, true) => '↑',
        (false, false) => '↓',
    };
    let x = column.right();
    let mut marker = y;
    if !wrap
        && !fast
        && let Some(next) = y.checked_add_signed(if up { -1 } else { 1 })
        && (column.y..column.bottom()).contains(&next)
    {
        let travel = (t * 2.).min(1.);
        for (row, strength) in [(y, 1. - travel), (next, travel)] {
            let cell = &mut buf[(x, row)];
            cell.set_bg(glow::blend(theme.background, color, strength * fade * 0.25));
        }
        if travel >= 0.5 {
            marker = next;
        }
    }
    buf[(x, marker)]
        .set_char(symbol)
        .set_fg(glow::blend(theme.background, color, 1. - t * t));
}

fn light_row(buf: &mut Buffer, column: Rect, y: u16, color: Color, strength: f32) {
    for x in column.left()..column.right() {
        let cell = &mut buf[(x, y)];
        cell.set_fg(glow::blend(cell.fg, color, strength));
        cell.set_bg(glow::blend(cell.bg, color, strength * 0.2));
    }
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
        render(&mut buf, area, app.tape_window(area.width), app);
        buf
    }

    #[test]
    fn equal_heights_still_show_the_direction_without_changing_blocks() {
        for (source, start, arrow, next) in [(",+", 127, "↑", 3), (",-", 128, "↓", 5)] {
            let mut app = example(source, &[start]);
            step(&mut app, 4);
            step(&mut app, 4);
            let tint = if start == 127 {
                app.theme.add
            } else {
                app.theme.subtract
            };
            let lit = draw(&app, 8);
            assert_eq!(lit[(5, 4)].fg, tint);
            assert_eq!(lit[(9, 4)].symbol(), arrow);
            app.motion.elapse(Duration::from_millis(90));
            let moving = draw(&app, 8);
            assert_eq!(moving[(9, next)].symbol(), arrow);
            assert_ne!(moving[(5, 4)].fg, tint);
            app.motion.elapse(Duration::from_millis(90));
            let settled = draw(&app, 8);
            assert_eq!(settled[(5, 4)].fg, app.theme.active);
            assert_eq!(settled[(9, next)].symbol(), " ");
            for y in 0..8 {
                for x in 2..=8 {
                    assert_eq!(lit[(x, y)].symbol(), settled[(x, y)].symbol());
                    assert_eq!(moving[(x, y)].symbol(), settled[(x, y)].symbol());
                }
            }
        }
    }

    #[test]
    fn input_marks_the_previous_level_even_when_the_new_bar_covers_it() {
        let mut app = example(",,,", &[64, 192, 192]);
        step(&mut app, 4);
        step(&mut app, 4);
        let frame = draw(&app, 8);
        assert_eq!(frame[(1, 6)].symbol(), "─");
        assert_eq!(frame[(5, 6)].symbol(), "█");
        assert_eq!(frame[(5, 2)].fg, app.theme.io);
        step(&mut app, 4);
        let unchanged = draw(&app, 8);
        app.motion.clear();
        assert_eq!(unchanged, draw(&app, 8));
    }

    #[test]
    fn wraps_light_only_the_endpoints_and_input_never_wraps() {
        let mut app = example("-+,", &[255]);
        for (marker, end) in [("↺", 0), ("↻", 7), (" ", 0)] {
            step(&mut app, 4);
            let frame = draw(&app, 8);
            assert_eq!(frame[(9, end)].symbol(), marker);
            assert_eq!(frame[(1, 7 - end)].symbol(), "─");
            for y in [0, 7] {
                assert_ne!(frame[(5, y)].bg, app.theme.panel);
            }
            for y in 1..7 {
                assert_eq!(frame[(5, y)].bg, app.theme.panel);
            }
            let expected = if end == 0 { "█" } else { " " };
            assert!((0..8).all(|y| frame[(5, y)].symbol() == expected));
        }
    }

    #[test]
    fn fast_steps_keep_markers_at_the_tip_and_clear_on_disable() {
        let mut app = example(",+", &[127]);
        step(&mut app, 160);
        step(&mut app, 160);
        app.motion.drawn();
        app.motion.elapse(Duration::from_millis(50));
        let frame = draw(&app, 8);
        assert_eq!(frame[(9, 4)].symbol(), "↑");
        assert_eq!(frame[(1, 7)].symbol(), " ");
        app.monochrome = true;
        let plain = draw(&app, 8);
        app.monochrome = false;
        app.motion.set_enabled(false);
        assert_eq!(draw(&app, 8), plain);
        assert_eq!(plain[(9, 4)].symbol(), " ");
        assert_eq!(plain[(5, 4)].fg, app.theme.active);
    }

    #[test]
    fn single_row_markers_stay_inside_the_last_column() {
        let mut app = example(">>>>>>>-", b"");
        for _ in 0..8 {
            step(&mut app, 4);
        }
        let area = Rect::new(3, 2, 40, 1);
        let window = app.tape_window(area.width);
        let mut buf = Buffer::empty(area);
        render(&mut buf, area, window, &app);
        assert_eq!(buf[(area.right() - 1, area.y)].symbol(), "↺");
        assert_eq!(buf[(area.right() - 3, area.y)].symbol(), "█");
        assert_eq!(buf[(area.right() - 6, area.y)].symbol(), " ");
    }

    #[test]
    fn bars_keep_a_fixed_scale_and_distinct_endpoints() {
        for rows in [1, 7, 8, 19, u16::MAX] {
            let full = u32::from(rows) * 8;
            assert_eq!(height(0, rows), 0);
            assert_eq!(height(255, rows), full);
            for value in 1..255 {
                let units = height(value, rows);
                assert!((1..full).contains(&units));
                assert!(units >= height(value - 1, rows));
            }
        }
        assert_eq!(height(0x27, 8), 10);
        assert_eq!(height(128, 8), 32);
    }
}
