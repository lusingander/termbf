use ratatui::{buffer::Buffer, layout::Rect, style::Color};

use crate::{
    app::{App, RECENT_LIMIT},
    widget::memory::TapeWindow,
};

const GUIDE: Color = Color::Rgb(43, 59, 73);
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
