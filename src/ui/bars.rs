use ratatui::{buffer::Buffer, layout::Rect};

use super::App;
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
        let center = window.center(addr).unwrap();
        let color = if addr == app.interpreter.current_ptr() {
            theme.active
        } else {
            theme.accent
        };
        let mut remaining = height(app.interpreter.memory()[addr], area.height);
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
