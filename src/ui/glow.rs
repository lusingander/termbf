use ratatui::{buffer::Buffer, style::Color};

use super::{App, Change, Layout, Scene, State, View};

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

// Project each segment from tape addresses, so scrolling never leaves a trail
// attached to the previous screen columns. Leave the selected cell untouched.
fn pointer_trail(buf: &mut Buffer, parts: &Layout, app: &App) {
    if app.monochrome {
        return;
    }
    let theme = &app.theme;
    let window = parts.window;
    let y = parts.tape.bottom() - 2;
    for (pulse, fade) in app.motion.trail() {
        let (Some(from), Some(to)) = (
            window.center(pulse.event.ptr_before),
            window.center(pulse.event.ptr_after),
        ) else {
            continue;
        };
        let travel = pulse.travel();
        for x in from.min(to)..=from.max(to) {
            let along = x.abs_diff(from) as f32 / from.abs_diff(to) as f32;
            if along > travel {
                continue;
            }
            let strength = fade * (0.65 + 0.35 * along);
            for (row, weight) in [(y, 0.45), (y + 1, 0.16)] {
                let cell = &mut buf[(x, row)];
                if cell.bg == theme.active {
                    continue;
                }
                let opacity = if cell.symbol() == " " { weight } else { 0.14 };
                cell.set_bg(blend(theme.panel, theme.movement, strength * opacity));
            }
        }
    }
}

fn rewind_move(buf: &mut Buffer, parts: &Layout, app: &App, from: u16, x: u16, t: f32) {
    let head = from as f32 + (x as f32 - from as f32) * (t / 0.75).min(1.);
    for col in from.min(x)..=from.max(x) {
        let light = (1. - (col as f32 - head).abs() / 3.).max(0.);
        for y in parts.tape.bottom() - 2..parts.tape.bottom() {
            let cell = &mut buf[(col, y)];
            if cell.bg != app.theme.active {
                let weight = if cell.symbol() == " " { 0.65 } else { 0.28 };
                cell.set_bg(blend(
                    cell.bg,
                    app.theme.movement,
                    light * weight * (1. - t),
                ));
            }
        }
    }
}

pub(super) fn tape(buf: &mut Buffer, parts: &Layout, app: &App) {
    if app.view != View::Tape {
        pointer_trail(buf, parts, app);
    }
    let theme = &app.theme;
    let window = parts.window;
    let reverse = app.motion.rewind().is_some();
    for (event, t) in app.motion.effects() {
        let addr = if reverse {
            event.ptr_before
        } else {
            event.ptr_after
        };
        let Some(x) = window.center(addr) else {
            continue;
        };
        if app.view == View::Tape
            && matches!(
                event.change,
                Change::Move | Change::Write { .. } | Change::Input { .. }
            )
        {
            // Tape handles these across multiple rows.
            continue;
        }
        let active = addr == app.interpreter.current_ptr();
        let base = if active { theme.active } else { theme.panel };
        let mut color = theme.change(event.change);
        let mut fade = 1. - t;
        if reverse {
            if event.change == Change::Move
                && let Some(from) = window.center(event.ptr_after)
            {
                rewind_move(buf, parts, app, from, x, t);
            }
            // The restored value is already visible. Peak as the light reaches it.
            fade = (1. - (t - 0.75).abs() * 4.).max(0.);
        } else if matches!(event.change, Change::Output { .. }) {
            color = blend(theme.flash, theme.io, (t * 5.).min(1.));
            fade = (fade / 0.8).min(1.);
        }
        if let Change::Write { before, after } = event.change
            && (reverse || before.wrapping_sub(1) == after)
        {
            // Expand into the padding on decrement, contract on undo of either write.
            let radius = (parts.tape.width / window.count as u16 / 2).min(8);
            let front = if reverse {
                (1. - t / 0.75).max(0.) * f32::from(radius - 1)
            } else {
                1. + t * f32::from(radius - 1)
            };
            for distance in 1..radius {
                let strength = (1. - (f32::from(distance) - front).abs()).max(0.)
                    * if reverse { 0.8 } else { 1. - t };
                if strength > 0. {
                    for col in [x - 1 - distance, x + distance] {
                        let cell = &mut buf[(col, parts.tape.bottom() - 1)];
                        cell.set_bg(blend(cell.bg, color, strength));
                    }
                }
            }
        }
        let strength = if active { fade } else { 0.35 * fade };
        highlight_cell(buf, parts, app, x, blend(base, color, strength));
    }
}

fn marker(byte: u8) -> char {
    if byte.is_ascii_graphic() {
        char::from(byte)
    } else {
        '·'
    }
}

pub(super) fn transfers(
    buf: &mut Buffer,
    parts: &Layout,
    app: &App,
    tail: Option<(u16, u16)>,
    gap: std::ops::Range<u16>,
) {
    let theme = &app.theme;
    let window = parts.window;
    let output = app
        .motion
        .iter()
        .find(|p| matches!(p.event.change, Change::Output { .. }));
    // Spend 140 ms in flight, then 180 ms building the latest glyph.
    let (flight, assembly) = output.map_or((1., 1.), |p| {
        let ms = p.age.as_secs_f32() * 1000.;
        (ms / 140., ((ms - 140.) / 180.).clamp(0., 1.))
    });
    let glyph = super::banner::render(
        buf,
        parts.banner,
        app.interpreter.output(),
        theme,
        if app.monochrome { 1. } else { assembly },
    );
    let reverse = app.motion.rewind().is_some();
    for (event, t) in app.motion.effects() {
        let (row, target, travel) = match event.change {
            Change::Input { consumed, .. } if !parts.input.is_empty() => {
                // The unread byte already points ahead. Light the consumed count instead.
                let end = 7 + app.interpreter.input_pos().to_string().len() as u16;
                for col in 1..end.min(parts.input.width) {
                    buf[(col, parts.input.y)].set_fg(blend(theme.io, theme.muted, t));
                }
                if reverse && !consumed {
                    continue;
                }
                (parts.input.y, 7, if reverse { t } else { 1. - t })
            }
            Change::Output { .. } if reverse => {
                // Aim just past the restored text, keeping the byte clear of both labels.
                let start = glyph
                    .map(|x| x.saturating_add(8))
                    .or_else(|| tail.map(|p| p.0 + 1))
                    .unwrap_or(10)
                    .max(10)
                    .min(gap.end.saturating_sub(1));
                (parts.output_title.y, start, 1. - t)
            }
            Change::Output { .. } => {
                if let Some(pos) = tail {
                    buf[pos].set_fg(blend(theme.io, theme.output, assembly));
                }
                let target = glyph
                    .map(|x| x + 2)
                    .or_else(|| tail.map(|p| p.0))
                    .unwrap_or(1);
                (parts.output_title.y, target, flight)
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
        let col = head_x.round() as u16;
        if let Change::Output { byte } = event.change
            && travel >= 1. / 3.
            && gap.contains(&col)
            && (reverse || !app.monochrome)
        {
            let color = if reverse { theme.io } else { theme.flash };
            buf[(col, end)].set_char(marker(byte)).set_fg(color);
        }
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
                cell.set_bg(blend(cell.bg, theme.io, strength));
            }
        }
    }
}

pub(super) fn transition(buf: &mut Buffer, parts: &Layout, app: &App) {
    let theme = &app.theme;
    let window = parts.window;
    let x = window.center(app.interpreter.current_ptr()).unwrap();
    if matches!(app.state, State::Error(_)) {
        let color = match app.motion.scene() {
            Some((Scene::Error, t)) => blend(theme.flash, theme.error, t),
            _ => theme.error,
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
                        buf[(col, y)].set_bg(blend(theme.panel, theme.active, light * 0.55));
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
                        cell.set_fg(blend(cell.fg, theme.io, strength));
                    }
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
                    buf[(col, y)]
                        .set_char('·')
                        .set_fg(blend(theme.accent, theme.panel, t));
                }
            }
        }
        _ => {}
    }
}
