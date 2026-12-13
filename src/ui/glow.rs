use ratatui::{buffer::Buffer, style::Color};

use super::{App, Change, Layout, MINT, PANEL};

pub(super) fn blend(from: Color, to: Color, t: f32) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(x, y, z)) = (from, to) else {
        return to;
    };
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    Color::Rgb(channel(r, x), channel(g, y), channel(b, z))
}

pub(super) fn tape(buf: &mut Buffer, parts: &Layout, app: &App) {
    let window = app.tape_window(parts.tape.width);
    for pulse in app.motion.iter() {
        let event = pulse.event;
        let Some(x) = window.center(event.ptr_after) else {
            continue;
        };
        let t = pulse.progress();
        let color = match event.change {
            Change::Write { before, after } if before.wrapping_sub(1) == after => {
                Color::Rgb(255, 137, 105)
            }
            Change::Write { .. } => MINT,
            Change::Move => {
                let cyan = Color::Rgb(86, 186, 202);
                if !pulse.shifted && parts.trace.height > 0 {
                    if let Some(start) = window.center(event.ptr_before) {
                        let head = x as f32 + (start as f32 - x as f32) * (1. - t).powi(3);
                        for col in start.min(x)..=start.max(x) {
                            let intensity =
                                (1. - (head - col as f32).abs() / 4.).max(0.) * (1. - t);
                            if intensity > 0. {
                                buf[(col, parts.trace.bottom() - 1)]
                                    .set_bg(blend(PANEL, cyan, intensity));
                            }
                        }
                    }
                }
                cyan
            }
            Change::Branch { .. } => Color::Rgb(192, 154, 255),
            _ => continue,
        };
        let active = event.ptr_after == app.interpreter.current_ptr();
        let base = if active {
            Color::Rgb(255, 220, 113)
        } else {
            PANEL
        };
        let strength = if active { 1. - t } else { 0.35 * (1. - t) };
        for row in parts.tape.bottom() - 2..parts.tape.bottom() {
            for col in x - 1..=x {
                buf[(col, row)].set_bg(blend(base, color, strength));
            }
        }
    }
}
