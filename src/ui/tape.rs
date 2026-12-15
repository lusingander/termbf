use ratatui::buffer::Buffer;

use super::{App, Change, ColorTheme, Layout, glow};

// Project an address into the rows drawn by Memory::render_neighbors. The
// current row can have a third line for the pointer on tall terminals.
fn position(parts: &Layout, addr: usize) -> Option<(u16, u16)> {
    let window = parts.window;
    let row = addr / window.count;
    let current = window.base / window.count;
    let y = if row < current {
        parts
            .tape
            .y
            .checked_sub(u16::try_from(2 * (current - row)).ok()?)?
    } else {
        (parts.tape.bottom() - 2).checked_add(u16::try_from(2 * (row - current)).ok()?)?
    };
    if y < parts.trace.top() || y >= parts.detail.y.saturating_sub(1) {
        return None;
    }
    let x = window.center(window.base + addr % window.count)?;
    Some((x, y))
}

pub(super) fn render(buf: &mut Buffer, parts: &Layout, app: &App) {
    draw_moves(buf, parts, app);
    let theme = &app.theme;
    let undo = app
        .motion
        .rewind()
        .and_then(|(event, t)| match event.change {
            Change::Write { before, after } | Change::Input { before, after, .. }
                if before != after =>
            {
                Some((event.ptr_before, event.change, 1. - t))
            }
            _ => None,
        });
    for (addr, change, fade) in app.motion.writes().chain(undo) {
        let Some((x, y)) = position(parts, addr) else {
            continue;
        };
        let active = addr == app.interpreter.current_ptr();
        // Give a later move, branch or output priority on the selected cell.
        if active && undo.is_none() && app.recent().next().map(|e| e.change) != Some(change) {
            continue;
        }
        let width = app.value_format.label(app.interpreter.memory()[addr]).len() as u16;
        let left = x - width / 2;
        let pad = u16::from(!active);
        let color = theme.change(change);
        let strength = if active { fade * fade } else { fade * 0.38 };
        for col in left - pad..left + width + pad {
            let cell = &mut buf[(col, y + 1)];
            cell.set_bg(glow::blend(cell.bg, color, strength));
        }
    }
}

// Use the address line for movement so the value tint stays independent.
fn draw_moves(buf: &mut Buffer, parts: &Layout, app: &App) {
    let theme = &app.theme;
    let moves = app.motion.trail().map(|(pulse, fade)| {
        // The single-row viewport may have scrolled while Tape stayed fixed.
        let travel = if pulse.is_fast() || pulse.steps_ago > 0 {
            1.
        } else {
            pulse.progress()
        };
        (pulse.event.ptr_before, pulse.event.ptr_after, travel, fade)
    });
    let undo = app.motion.rewind().and_then(|(event, t)| {
        (event.change == Change::Move).then_some((
            event.ptr_after,
            event.ptr_before,
            (t / 0.75).min(1.),
            1. - t,
        ))
    });
    for (from, to, travel, fade) in moves.chain(undo) {
        let start = position(parts, from);
        let end = position(parts, to);
        // Pulse the two labels in order, leaving their text and the value
        // row intact. Completed segments retain only the connecting line.
        if travel < 1. {
            let leaving = (1. - travel * 2.).max(0.);
            let arriving = (1. - (travel - 0.7).abs() / 0.3).max(0.);
            for (addr, point, light) in [(from, start, leaving), (to, end, arriving)] {
                let Some((x, y)) = point else { continue };
                let width = addr.to_string().len().max(2) as u16;
                let left = x - width / 2;
                for col in left..left + width {
                    let cell = &mut buf[(col, y)];
                    cell.set_bg(glow::blend(cell.bg, theme.movement, light * 0.55));
                }
            }
        }
        if let (Some((x, y)), Some((next, row))) = (start, end)
            && y == row
        {
            segment(buf, theme, y, x, next, travel, fade);
        } else {
            // Cross a row break at the two margins, never through other cells.
            // Either end can be clipped in a short terminal.
            let last = parts.tape.width - 1;
            let (exit, entry) = if from < to { (last, 0) } else { (0, last) };
            if let Some((x, y)) = start {
                segment(buf, theme, y, x, exit, (travel * 2.).min(1.), fade);
            }
            if let Some((x, y)) = end
                && travel >= 0.5
            {
                segment(buf, theme, y, entry, x, travel * 2. - 1., fade);
            }
        }
    }
}

fn segment(
    buf: &mut Buffer,
    theme: &ColorTheme,
    y: u16,
    from: u16,
    to: u16,
    travel: f32,
    fade: f32,
) {
    let distance = from.abs_diff(to);
    let head = (travel * f32::from(distance)).round() as u16;
    let mut tip = None;
    for offset in 0..=head {
        let x = if from < to {
            from + offset
        } else {
            from - offset
        };
        let cell = &mut buf[(x, y)];
        if matches!(cell.symbol(), " " | "─" | "→" | "←") && cell.fg != theme.ink {
            cell.set_fg(glow::blend(cell.bg, theme.movement, fade * 0.65))
                .set_char('─');
            tip = Some(x);
        }
    }
    if let Some(x) = tip {
        let cell = &mut buf[(x, y)];
        cell.set_fg(glow::blend(cell.bg, theme.movement, fade))
            .set_char(if from < to { '→' } else { '←' });
    }
}
