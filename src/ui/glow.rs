use ratatui::{buffer::Buffer, style::Color};

use super::{App, Change, Layout, MINT, PANEL, Scene, State, View};

pub(super) fn blend(from: Color, to: Color, t: f32) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(x, y, z)) = (from, to) else {
        return to;
    };
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    Color::Rgb(channel(r, x), channel(g, y), channel(b, z))
}

fn highlight_cell(buf: &mut Buffer, parts: &Layout, app: &App, x: u16, color: Color) {
    let bottom = parts.tape.bottom() - 1;
    for row in [bottom - 1, bottom] {
        let decimal =
            row == bottom && app.value_format == crate::widget::memory::ValueFormat::Decimal;
        for col in x - 1..=x + u16::from(decimal) {
            buf[(col, row)].set_bg(color);
        }
    }
}

pub(super) fn tape(buf: &mut Buffer, parts: &Layout, app: &App) {
    let window = app.tape_window(parts.tape.width);
    for pulse in app.motion.iter() {
        let event = pulse.event;
        let Some(x) = window.center(event.ptr_after) else {
            continue;
        };
        let t = pulse.progress();
        let active = event.ptr_after == app.interpreter.current_ptr();
        let base = if active { GOLD } else { PANEL };
        let color = match event.change {
            Change::Write { before, after } if before.wrapping_sub(1) == after => {
                let coral = Color::Rgb(255, 137, 105);
                // Let the pulse expand into the padding, never into a neighboring cell.
                let radius = (parts.tape.width / window.count as u16 / 2).min(8);
                let front = 1. + t * f32::from(radius - 1);
                for distance in 1..radius {
                    let strength = (1. - (f32::from(distance) - front).abs()).max(0.) * (1. - t);
                    if strength > 0. {
                        for col in [x - 1 - distance, x + distance] {
                            buf[(col, parts.tape.bottom() - 1)]
                                .set_bg(blend(base, coral, strength));
                        }
                    }
                }
                coral
            }
            Change::Write { .. } => MINT,
            Change::Move => {
                if app.view == View::Trace
                    && !pulse.shifted
                    && parts.trace.height > 0
                    && let Some(start) = window.center(event.ptr_before)
                {
                    let head = x as f32 + (start as f32 - x as f32) * (1. - t).powi(3);
                    for col in start.min(x)..=start.max(x) {
                        let intensity = if pulse.fast {
                            0.35 * (1. - t)
                        } else {
                            (1. - (head - col as f32).abs() / 4.).max(0.) * (1. - t)
                        };
                        if intensity > 0. {
                            buf[(col, parts.trace.bottom() - 1)]
                                .set_bg(blend(PANEL, CYAN, intensity));
                        }
                    }
                }
                CYAN
            }
            Change::Branch { .. } => Color::Rgb(192, 154, 255),
            Change::Input { .. } => blend(CYAN, Color::Rgb(255, 255, 255), 0.4),
            Change::Output { .. } => Color::Rgb(255, 250, 205),
        };
        let strength = if active { 1. - t } else { 0.35 * (1. - t) };
        highlight_cell(buf, parts, app, x, blend(base, color, strength));
    }
}

pub(super) const GOLD: Color = Color::Rgb(255, 220, 113);
const CYAN: Color = Color::Rgb(86, 186, 202);

pub(super) fn transfers(
    buf: &mut Buffer,
    parts: &Layout,
    app: &App,
    glyph: Option<u16>,
    tail: Option<(u16, u16)>,
) {
    let window = app.tape_window(parts.tape.width);
    for pulse in app.motion.iter() {
        let event = pulse.event;
        let t = pulse.progress();
        let (row, target, color, travel) = match event.change {
            Change::Input { .. } if !parts.input.is_empty() => {
                // The unread byte already points ahead. Light the consumed count instead.
                let end = 7 + app.interpreter.input_pos().to_string().len() as u16;
                for col in 1..end.min(parts.input.width) {
                    buf[(col, parts.input.y)].set_fg(blend(GOLD, CYAN, t));
                }
                (parts.input.y, 7, CYAN, 1. - t)
            }
            Change::Output { .. } => {
                let ms = pulse.age.as_secs_f32() * 1000.;
                let sweep = ((ms - 140.) / 180.).clamp(0., 1.);
                if let Some(x) = glyph {
                    for col in 0..5 {
                        let fade = (sweep * 5. - col as f32).clamp(0., 1.);
                        for y in parts.banner.top()..parts.banner.bottom() {
                            buf[(x + col, y)].set_fg(blend(GOLD, MINT, fade));
                        }
                    }
                }
                if let Some(pos) = tail {
                    buf[pos].set_fg(blend(GOLD, MINT, sweep));
                }
                let target = glyph
                    .map(|x| x + 2)
                    .or_else(|| tail.map(|p| p.0))
                    .unwrap_or(1);
                (parts.output_title.y, target, GOLD, ms / 140.)
            }
            _ => continue,
        };
        if travel > 1. {
            continue;
        }
        let Some(x) = window.center(event.ptr_after) else {
            continue;
        };
        // Follow the column down, then travel along the band without replacing text.
        let (start, end) = (parts.tape.bottom() - 1, row);
        let head_y = start as f32 + (end - start) as f32 * (travel * 3.).min(1.);
        let head_x = x as f32 + (target as f32 - x as f32) * ((travel * 3. - 1.) / 2.).max(0.);
        for y in start + 1..=end {
            let center = if y == end { head_x } else { x as f32 };
            for col in (center as u16).saturating_sub(2)
                ..=(center as u16).saturating_add(2).min(parts.tape.width - 1)
            {
                let dist = (col as f32 - center).abs() + (y as f32 - head_y).abs();
                let strength = (1. - dist / 3.).max(0.) * (1. - t) * 0.5;
                if strength == 0. {
                    continue;
                }
                let cell = &mut buf[(col, y)];
                cell.set_bg(blend(cell.bg, color, strength));
            }
        }
    }
}

pub(super) fn transition(buf: &mut Buffer, parts: &Layout, app: &App) {
    let window = app.tape_window(parts.tape.width);
    let x = window.center(app.interpreter.current_ptr()).unwrap();
    if matches!(app.state, State::Error(_)) {
        let red = Color::Rgb(255, 102, 122);
        let color = match app.motion.scene() {
            Some((Scene::Error, t)) => blend(Color::Rgb(255, 210, 210), red, t),
            _ => red,
        };
        highlight_cell(buf, parts, app, x, color);
        return;
    }
    match app.motion.scene() {
        Some((Scene::Play, t)) if app.view == View::Trace && !parts.trace.is_empty() => {
            let y = parts.trace.bottom() - 1;
            for edge in [0, parts.trace.width - 1] {
                let head = x as f32 + (edge as f32 - x as f32) * (1. - t).powi(2);
                for col in edge.min(x)..=edge.max(x) {
                    let light = (1. - (head - col as f32).abs() / 5.).max(0.);
                    if light > 0. {
                        buf[(col, y)].set_bg(blend(PANEL, GOLD, light * 0.55));
                    }
                }
            }
        }
        Some((Scene::Finish, t)) if !parts.banner.is_empty() || app.output.following() => {
            let area = if parts.banner.is_empty() {
                parts.output
            } else {
                parts.banner
            };
            let width = area
                .rows()
                .filter_map(|row| {
                    (row.left()..row.right())
                        .rev()
                        .find(|&col| buf[(col, row.y)].symbol() != " ")
                })
                .max()
                .unwrap_or(0);
            let head = t * (width as f32 + 12.) - 6.;
            for row in area.rows() {
                for col in row.left()..row.right() {
                    let cell = &mut buf[(col, row.y)];
                    let strength = 1. - (col as f32 - head).abs() / 6.;
                    if strength > 0. && cell.symbol() != " " {
                        cell.set_fg(blend(cell.fg, GOLD, strength));
                    }
                }
            }
        }
        Some((Scene::ReturnOutput { byte, addr }, t)) => {
            let Some(target) = window.center(*addr) else {
                return;
            };
            // Carry the removed byte along the title, then lift the light into the cell.
            let row = parts.output_title.y;
            let start = 10.;
            let col = (start + (target as f32 - start) * (t * 1.5).min(1.)).round() as u16;
            let rise = (t * 3. - 2.).max(0.);
            let bottom = parts.tape.bottom() - 1;
            let head = row as f32 - (row - bottom) as f32 * rise;
            if rise == 0. && buf[(col, row)].symbol() == " " {
                let ch = if byte.is_ascii_graphic() {
                    char::from(*byte)
                } else {
                    '·'
                };
                buf[(col, row)].set_char(ch).set_fg(blend(GOLD, PANEL, t));
            }
            for y in bottom..=row {
                let strength = (1. - (head - y as f32).abs()).max(0.);
                if strength > 0. {
                    let cell = &mut buf[(col, y)];
                    cell.set_bg(blend(cell.bg, Color::Rgb(255, 250, 205), strength * 0.45));
                }
            }
        }
        Some((Scene::Reset { window, trail }, t)) if app.view == View::Trace => {
            // Scatter only the old path. The new tape and output are already final.
            for (i, &addr) in trail
                .iter()
                .take(usize::from(parts.trace.height) * 4)
                .enumerate()
            {
                let Some(col) = window.center(addr) else {
                    continue;
                };
                let lifetime = ((i * 37 + addr * 13 + 47) % 64 + 1) as f32 / 64.;
                let y = parts.trace.bottom() - 1 - (i / 4) as u16;
                if lifetime > t && col < parts.trace.width {
                    buf[(col, y)].set_char('·').set_fg(blend(MINT, PANEL, t));
                }
            }
        }
        _ => {}
    }
}
