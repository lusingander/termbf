use ratatui::{buffer::Buffer, layout::Rect, style::Color};

use crate::{
    app::{App, RECENT_LIMIT},
    interpreter::{Change, StepEvent},
    widget::memory::TapeWindow,
};

const GUIDE: Color = Color::Rgb(43, 59, 73);
const ADD: (u8, u8, u8) = (80, 230, 195);
const SUB: (u8, u8, u8) = (255, 137, 105);
const JUMP: (u8, u8, u8) = (192, 154, 255);
const OUT: (u8, u8, u8) = (255, 220, 113);
const RAIL: (u8, u8, u8) = (86, 186, 202);

fn shade((r, g, b): (u8, u8, u8), age: usize, capacity: usize) -> Color {
    let fade = |v: u8| (usize::from(v) * (5 * capacity - 4 * age) / (5 * capacity)) as u8;
    Color::Rgb(fade(r), fade(g), fade(b))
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
    Write,
    Branch,
    Io,
}

pub(super) fn render(buf: &mut Buffer, area: Rect, window: TapeWindow, app: &App) {
    if area.is_empty() {
        return;
    }
    for address in window.base..window.base + window.count {
        let x = area.x + window.center(address).unwrap();
        for y in area.top()..area.bottom() {
            buf[(x, y)].set_char('┊').set_fg(GUIDE);
        }
    }

    let capacity = (usize::from(area.height) * 4).min(RECENT_LIMIT);
    let events: Vec<_> = app.recent().take(capacity).collect();

    draw_paths(buf, area, window, &events, capacity);
    draw_marks(buf, area, window, &events, capacity);
}

fn draw_paths(
    buf: &mut Buffer,
    area: Rect,
    window: TapeWindow,
    events: &[&StepEvent],
    capacity: usize,
) {
    let project = |addr| window.center(addr).map(|x| area.x + x);
    for (age, event) in events.iter().enumerate().rev() {
        let y = area.bottom() - 1 - (age / 4) as u16;
        let row = 3 - age % 4;
        let from = project(event.ptr_before);
        let to = project(event.ptr_after);
        if from.is_none() && to.is_none() {
            continue;
        }
        // A move across the visible boundary ends at the edge of the viewport.
        let clip = |addr| {
            if addr < window.base {
                area.left()
            } else {
                area.right() - 1
            }
        };
        let a = from.unwrap_or_else(|| clip(event.ptr_before));
        let b = to.unwrap_or_else(|| clip(event.ptr_after));
        let color = shade(RAIL, age, capacity);
        for x in a.min(b)..=a.max(b) {
            dot(buf, x, y, row, x != a.max(b), color);
        }
    }
}

fn draw_marks(
    buf: &mut Buffer,
    area: Rect,
    window: TapeWindow,
    events: &[&StepEvent],
    capacity: usize,
) {
    let mut marks = Vec::new();
    let mut run = 0;
    // Keep writes brighter than paths sharing the same Braille cell.
    for (age, event) in events.iter().enumerate().rev() {
        let Some(x) = window.center(event.ptr_after).map(|x| area.x + x) else {
            continue;
        };
        let y = area.bottom() - 1 - (age / 4) as u16;
        let (priority, symbol, tint) = match event.change {
            Change::Move => continue,
            Change::Write { before, after } => {
                let delta = after.wrapping_sub(before);
                let (sign, tint) = if delta == 1 { ('+', ADD) } else { ('-', SUB) };
                for col in x.saturating_sub(1).max(area.left())..=(x + 1).min(area.right() - 1) {
                    dot(buf, col, y, 3 - age % 4, true, shade(tint, age, capacity));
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
                (Layer::Write, label, tint)
            }
            Change::Branch { taken: false, .. } => continue,
            Change::Branch { matching_pc, .. } => {
                for col in (x + 1..area.right()).step_by(2) {
                    if matches!(buf[(col, y)].symbol(), " " | "┊" | "╴") {
                        buf[(col, y)]
                            .set_char('╴')
                            .set_fg(shade(JUMP, age, capacity));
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
                    JUMP,
                )
            }
            Change::Input {
                consumed: false, ..
            } => (Layer::Io, "∅".into(), RAIL),
            Change::Input { after, .. } => (Layer::Io, byte_mark(after).to_string(), RAIL),
            Change::Output { byte } => (Layer::Io, byte_mark(byte).to_string(), OUT),
        };
        marks.push((priority, age, x, y, symbol, shade(tint, age, capacity)));
    }

    // Place I/O first, then jumps and signs. Within each group the newest wins.
    marks.sort_by_key(|&(priority, age, ..)| (std::cmp::Reverse(priority), age));
    let mut used = Vec::new();
    for (priority, _, x, y, symbol, color) in marks {
        let len = symbol.chars().count() as u16;
        let offsets: &[i16] = if priority == Layer::Write {
            &[2, -1 - len as i16]
        } else {
            &[0, 1, -1, 2, -2, 3, -3]
        };
        for &offset in offsets {
            let Some(col) = x.checked_add_signed(offset) else {
                continue;
            };
            if col < area.left()
                || area.right().saturating_sub(col) < len
                || (col..col + len).any(|c| used.contains(&(c, y)))
            {
                continue;
            }
            buf.set_string(col, y, &symbol, color);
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
