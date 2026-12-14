use ratatui::{buffer::Buffer, layout::Rect};

use super::{ColorTheme, glow};

pub(super) fn render(
    buf: &mut Buffer,
    area: Rect,
    bytes: &[u8],
    theme: &ColorTheme,
    progress: f32,
) -> Option<u16> {
    if area.height < 4 {
        return None;
    }
    let count = usize::from(area.width) / 6;
    // A bounded suffix suffices even when the output is several MiB long.
    let tail = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(count * 4)..]);
    let chars: Vec<_> = tail.chars().rev().take(count).collect();
    let last = chars.len().checked_sub(1)?;
    for (i, ch) in chars.into_iter().rev().enumerate() {
        let rows = glyph(ch);
        for col in 0u16..5 {
            let mask = 16 >> col;
            for (line, pair) in rows.chunks(2).enumerate() {
                // Each half-block is a separate dot. Start at the landing point
                // above the center, then spread down and out to the edges.
                let mut color = theme.output;
                let mut visible = |half: usize| {
                    if !pair.get(half).is_some_and(|bits| bits & mask != 0) {
                        return false;
                    }
                    if i == last && progress < 1. {
                        let distance = (line * 2 + half) as f32 + f32::from(col.abs_diff(2));
                        let age = progress * 10. - distance;
                        if age <= 0. {
                            return false;
                        }
                        color = glow::blend(theme.io, theme.output, (age / 2.).min(1.));
                    }
                    true
                };
                let symbol = match (visible(0), visible(1)) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    _ => continue,
                };
                let x = area.x + 1 + i as u16 * 6 + col;
                buf[(x, area.y + line as u16)]
                    .set_char(symbol)
                    .set_fg(color);
            }
        }
    }
    Some(area.x + 1 + last as u16 * 6)
}

// Five bits per row, most significant pixel on the left.
fn glyph(ch: char) -> [u8; 7] {
    match ch {
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '*' => [0, 21, 14, 31, 14, 21, 0],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'a' => [0, 0, 14, 1, 15, 17, 15],
        'b' => [16, 16, 22, 25, 17, 17, 30],
        'c' => [0, 0, 15, 16, 16, 16, 15],
        'e' => [0, 0, 14, 17, 31, 16, 14],
        'f' => [6, 9, 8, 28, 8, 8, 8],
        'i' => [4, 0, 12, 4, 4, 4, 14],
        'k' => [16, 16, 18, 20, 24, 20, 18],
        'l' => [12, 4, 4, 4, 4, 4, 14],
        'm' => [0, 0, 26, 21, 21, 17, 17],
        'n' => [0, 0, 22, 25, 17, 17, 17],
        'r' => [0, 0, 22, 25, 16, 16, 16],
        's' => [0, 0, 15, 16, 14, 1, 30],
        't' => [8, 8, 30, 8, 8, 9, 6],
        'u' => [0, 0, 17, 17, 17, 19, 13],
        'v' => [0, 0, 17, 17, 17, 10, 4],
        'z' => [0, 0, 31, 2, 4, 8, 31],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'C' => [15, 16, 16, 16, 16, 16, 15],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [15, 16, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        'd' => [1, 1, 13, 19, 17, 17, 15],
        'g' => [0, 15, 17, 17, 15, 1, 14],
        'h' => [16, 16, 22, 25, 17, 17, 17],
        'j' => [2, 0, 6, 2, 2, 18, 12],
        'o' => [0, 0, 14, 17, 17, 17, 14],
        'p' => [0, 30, 17, 17, 30, 16, 16],
        'q' => [0, 15, 17, 17, 15, 1, 1],
        'w' => [0, 0, 17, 17, 21, 21, 10],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        'y' => [0, 17, 17, 17, 15, 1, 14],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '.' => [0, 0, 0, 0, 0, 0, 4],
        ',' => [0, 0, 0, 0, 0, 4, 8],
        '\n' => [0, 1, 5, 9, 31, 8, 4],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_seven_rows_and_keeps_only_the_suffix() {
        let area = Rect::new(3, 2, 12, 4);
        let mut buf = Buffer::empty(area);
        let theme = ColorTheme::default();
        render(&mut buf, area, b"discarded t", &theme, 1.);
        let lines: Vec<String> = area
            .rows()
            .map(|row| {
                (row.x..row.right())
                    .map(|x| buf[(x, row.y)].symbol())
                    .collect()
            })
            .collect();
        assert_eq!(
            lines,
            [
                "        █   ",
                "       ▀█▀▀ ",
                "        █  ▄",
                "         ▀▀ "
            ]
        );
        render(&mut buf, area, b"\xff\n", &theme, 1.);
    }
}
