use ratatui::buffer::Buffer;

use super::{App, Change, Layout, glow};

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
