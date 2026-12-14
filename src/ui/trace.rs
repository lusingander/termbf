use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
};

use crate::{
    app::{App, RECENT_LIMIT},
    interpreter::{Change, StepEvent},
    widget::memory::TapeWindow,
};

use super::{ColorTheme, glow};

fn shade(theme: &ColorTheme, color: Color, age: usize, capacity: usize) -> Color {
    glow::blend(color, theme.background, 0.68 * age as f32 / capacity as f32)
}

// Each terminal cell holds two columns of four dots, numbered by Braille convention.
fn dot(buf: &mut Buffer, x: u16, y: u16, row: usize, horizontal: bool, color: Color) {
    let cell = &mut buf[(x, y)];
    let previous = cell.symbol().chars().next().unwrap_or(' ') as u32;
    let bits = if (0x2800..=0x28ff).contains(&previous) {
        previous
    } else {
        0x2800
    };
    let mask = if horizontal {
        [9, 18, 36, 192]
    } else {
        [1, 2, 4, 64]
    };
    cell.set_char(char::from_u32(bits | mask[row]).unwrap())
        .set_fg(color);
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Move,
    Write,
    Branch,
    Io,
}

pub(super) fn render(buf: &mut Buffer, area: Rect, window: TapeWindow, app: &App) {
    if area.is_empty() {
        return;
    }
    let theme = &app.theme;
    draw_loop(buf, area, window, app);
    for address in window.base..window.base + window.count {
        let x = area.x + window.center(address).unwrap();
        let active = address == app.interpreter.current_ptr();
        for y in area.top()..area.bottom() {
            let mut guide = theme.guide;
            if active {
                let depth = f32::from(y + 1 - area.top()) / f32::from(area.height);
                guide = glow::blend(guide, theme.active, 0.15 + 0.4 * depth);
                for col in x - 1..=x + 1 {
                    let weight = if col == x { 0.12 } else { 0.06 };
                    let cell = &mut buf[(col, y)];
                    cell.set_bg(glow::blend(cell.bg, theme.active, weight * depth));
                }
            }
            buf[(x, y)].set_char('┊').set_fg(guide);
        }
    }

    let capacity = (usize::from(area.height) * 4).min(RECENT_LIMIT);
    let events: Vec<_> = app.recent().take(capacity).collect();

    draw_paths(buf, area, window, &events, capacity, theme);
    draw_trail(buf, area, window, app);
    draw_marks(buf, area, window, &events, capacity, theme);
    if let Some((event, t)) = app.motion.rewind()
        && !app.monochrome
    {
        // Sweep toward the tape over the restored path. Leave every Braille
        // dot and label at its actual history position, even on rapid undo.
        let depth = events.len().div_ceil(4).min(6);
        let head = depth as f32 * (1. - t) - 0.5;
        let color = theme.change(event.change);
        for row in 0..depth {
            let light = (1. - (head - row as f32).abs() / 1.5).max(0.) * (1. - t);
            let y = area.bottom() - 1 - row as u16;
            for x in area.left()..area.right() {
                let cell = &mut buf[(x, y)];
                if matches!(cell.symbol().chars().next(), Some('\u{2800}'..='\u{28ff}')) {
                    cell.set_bg(glow::blend(cell.bg, color, light * 0.52));
                    cell.set_fg(glow::blend(cell.fg, theme.flash, light));
                }
            }
        }
    }
}

// Clip a move crossing the viewport, but never draw a segment entirely outside it.
fn segment(area: Rect, window: TapeWindow, event: &StepEvent) -> Option<(u16, u16)> {
    let from = window.center(event.ptr_before);
    let to = window.center(event.ptr_after);
    if from.is_none() && to.is_none() {
        return None;
    }
    let edge = if event.ptr_before.min(event.ptr_after) < window.base {
        area.left()
    } else {
        area.right() - 1
    };
    let project = |x: Option<u16>| x.map_or(edge, |col| area.x + col);
    Some((project(from), project(to)))
}

fn draw_loop(buf: &mut Buffer, area: Rect, window: TapeWindow, app: &App) {
    if app.monochrome {
        return;
    }
    let theme = &app.theme;
    let close = app.motion.iter().find_map(|pulse| {
        let Change::Branch { taken, matching_pc } = pulse.event.change else {
            return None;
        };
        (matching_pc < pulse.event.pc_before).then_some((pulse, taken))
    });
    let exit = close.filter(|(_, taken)| !taken);
    let fade = exit.map_or(1., |(pulse, _)| 1. - pulse.progress());
    let capacity = usize::from(area.height) * 4;
    // Use only background color for the echo. Braille always represents real steps.
    if let Some(echo) = app.loop_echo(exit.map(|(pulse, _)| pulse.steps_ago)) {
        for (age, event) in echo.take_while(|(age, _)| *age < capacity) {
            let Some((a, b)) = segment(area, window, event) else {
                continue;
            };
            let y = area.bottom() - 1 - (age / 4) as u16;
            let strength = fade * (1. - 0.6 * age as f32 / capacity as f32);
            let pad = if a == b { 2 } else { 0 };
            let left = a.min(b).saturating_sub(pad).max(area.left());
            let right = a.max(b).saturating_add(pad).min(area.right() - 1);
            for x in left..=right {
                let weight = if a == b && x.abs_diff(a) == 2 {
                    0.09
                } else {
                    0.19
                };
                buf[(x, y)].set_bg(glow::blend(
                    theme.background,
                    theme.branch,
                    weight * strength,
                ));
            }
        }
    }

    // The wave travels along the row containing ']', even as that row scrolls.
    if let Some((pulse, true)) = close
        && pulse.steps_ago < capacity
        && let Some(col) = window.center(pulse.event.ptr_after)
    {
        let t = pulse.progress();
        let y = area.bottom() - 1 - (pulse.steps_ago / 4) as u16;
        let reach = col.max(area.width - 1 - col) as f32;
        let radius = (6. + reach * 0.08).min(16.);
        let front = (reach + radius) * t;
        for x in 0..area.width {
            let distance = (x.abs_diff(col) as f32 - front).abs();
            if distance < radius {
                let light = (1. - distance / radius) * (1. - t) * 0.48;
                let cell = &mut buf[(area.x + x, y)];
                cell.set_bg(glow::blend(cell.bg, theme.branch, light));
            }
        }
    }
}

fn draw_paths(
    buf: &mut Buffer,
    area: Rect,
    window: TapeWindow,
    events: &[&StepEvent],
    capacity: usize,
    theme: &ColorTheme,
) {
    for (age, event) in events.iter().enumerate().rev() {
        let y = area.bottom() - 1 - (age / 4) as u16;
        let row = 3 - age % 4;
        let Some((a, b)) = segment(area, window, event) else {
            continue;
        };
        let color = shade(theme, theme.movement, age, capacity);
        for x in a.min(b)..=a.max(b) {
            dot(buf, x, y, row, x != a.max(b), color);
        }
    }
}

// Follow the same four instructions per row as the Braille path. Draw the
// light before labels so a passing head cannot obscure writes or I/O.
fn draw_trail(buf: &mut Buffer, area: Rect, window: TapeWindow, app: &App) {
    if app.monochrome {
        return;
    }
    let theme = &app.theme;
    for (pulse, fade) in app.motion.trail() {
        let row = (pulse.steps_ago / 4) as u16;
        if row >= area.height {
            continue;
        }
        let (Some(from), Some(to)) = (
            window.center(pulse.event.ptr_before),
            window.center(pulse.event.ptr_after),
        ) else {
            continue;
        };
        let y = area.bottom() - 1 - row;
        let head = from as f32 + (to as f32 - from as f32) * pulse.travel();
        for col in from.min(to)..=from.max(to) {
            let delta = (head - col as f32) * (to as f32 - from as f32).signum();
            let core = (1. - delta.abs() / 3.).max(0.) * (1. - pulse.progress());
            let tail = if delta >= 0. { fade } else { 0. };
            let cell = &mut buf[(area.x + col, y)];
            cell.set_bg(glow::blend(
                cell.bg,
                theme.movement,
                0.18 * tail + 0.28 * core,
            ));
            cell.set_fg(glow::blend(cell.fg, theme.flash, 0.25 * tail + 0.7 * core));
        }
    }
}

fn draw_marks(
    buf: &mut Buffer,
    area: Rect,
    window: TapeWindow,
    events: &[&StepEvent],
    capacity: usize,
    theme: &ColorTheme,
) {
    let mut marks = Vec::new();
    let mut run = 0;
    // Keep writes brighter than paths sharing the same Braille cell.
    for (age, event) in events.iter().enumerate().rev() {
        let Some(x) = window.center(event.ptr_after).map(|x| area.x + x) else {
            continue;
        };
        let y = area.bottom() - 1 - (age / 4) as u16;
        let tint = theme.change(event.change);
        let color = shade(theme, tint, age, capacity);
        let (priority, symbol) = match event.change {
            Change::Move => {
                let right = event.ptr_after > event.ptr_before;
                let same_direction = |e: &StepEvent| {
                    e.change == Change::Move && (e.ptr_after > e.ptr_before) == right
                };
                if age > 0 && same_direction(events[age - 1]) {
                    continue;
                }
                // Count visible history even when the run began off the tape window.
                let count = events[age..]
                    .iter()
                    .take_while(|e| same_direction(e))
                    .count();
                if count < 2 {
                    continue;
                }
                let arrow = if right { '→' } else { '←' };
                (Layer::Move, format!("{arrow}{count}"))
            }
            Change::Write { before, after } => {
                let delta = after.wrapping_sub(before);
                let sign = if delta == 1 { '+' } else { '-' };
                for col in x.saturating_sub(1).max(area.left())..=(x + 1).min(area.right() - 1) {
                    dot(buf, col, y, 3 - age % 4, true, color);
                    let weight = if col == x { 0.22 } else { 0.11 };
                    buf[(col, y)].set_bg(glow::blend(theme.background, color, weight));
                }
                run += 1;
                if age > 0
                    && matches!(events[age - 1].change, Change::Write { before, after } if after.wrapping_sub(before) == delta)
                {
                    continue;
                }
                let label = if run > 1 {
                    format!("{sign}{run}")
                } else {
                    sign.to_string()
                };
                run = 0;
                (Layer::Write, label)
            }
            Change::Branch { taken: false, .. } => continue,
            Change::Branch { matching_pc, .. } => {
                for col in (x + 1..area.right()).step_by(2) {
                    if matches!(buf[(col, y)].symbol(), " " | "┊" | "╴") {
                        buf[(col, y)].set_char('╴').set_fg(color);
                    }
                }
                (
                    Layer::Branch,
                    if matching_pc < event.pc_before {
                        '↶'
                    } else {
                        '↷'
                    }
                    .to_string(),
                )
            }
            Change::Input {
                consumed: false, ..
            } => (Layer::Io, "∅".into()),
            Change::Input { after, .. } => (Layer::Io, byte_mark(after).to_string()),
            Change::Output { byte } => (Layer::Io, byte_mark(byte).to_string()),
        };
        marks.push((priority, age, x, y, symbol, color));
    }

    // Place I/O first, then jumps and signs. Within each group the newest wins.
    marks.sort_by_key(|&(priority, age, ..)| (std::cmp::Reverse(priority), age));
    let mut used = Vec::new();
    for (priority, age, x, y, symbol, color) in marks {
        let len = symbol.chars().count() as u16;
        let left = -1 - len as i16;
        let offsets: &[i16] = match priority {
            Layer::Move if events[age].ptr_after > events[age].ptr_before => &[2],
            Layer::Move => &[left],
            Layer::Write => &[2, left],
            Layer::Io | Layer::Branch => &[0, 1, -1, 2, -2, 3, -3],
        };
        for &offset in offsets {
            let Some(col) = x.checked_add_signed(offset) else {
                continue;
            };
            if col < area.left()
                || area.right().saturating_sub(col) < len
                || (col..col + len).any(|c| used.contains(&(c, y)))
                || (priority == Layer::Move
                    && (col..col + len).any(|c| buf[(c, y)].symbol() != " "))
            {
                continue;
            }
            let mut style = Style::new().fg(color).bg(theme.background);
            if age == 0 {
                style = style.bold();
            }
            buf.set_string(col, y, &symbol, style);
            used.extend((col..col + len).map(|c| (c, y)));
            break;
        }
    }
}

fn byte_mark(byte: u8) -> char {
    match byte {
        b' ' => '␣',
        b'!'..=b'~' => char::from(byte),
        _ => '•',
    }
}
