use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

use super::{App, Layout, band, glow};

struct Heatmap {
    cells: usize,
    hits: Vec<u8>,
}

impl Heatmap {
    fn new(cells: usize, slots: usize, visits: impl Iterator<Item = usize>) -> Self {
        let mut map = Self {
            cells,
            hits: vec![0; cells.min(slots)],
        };
        for addr in visits {
            let bin = map.bin(addr);
            map.hits[bin] += 1;
        }
        map
    }

    fn bin(&self, addr: usize) -> usize {
        (addr as u64 * self.hits.len() as u64 / self.cells as u64) as usize
    }

    fn unit(&self) -> String {
        let min = self.cells / self.hits.len();
        let max = self.cells.div_ceil(self.hits.len());
        if max == 1 {
            "1 cell/bin".into()
        } else if min == max {
            format!("{min} cells/bin")
        } else {
            format!("{min}-{max} cells/bin")
        }
    }
}

pub(super) fn render(f: &mut Frame, parts: &Layout, app: &App) {
    let theme = &app.theme;
    let mut grid = parts.trace;
    let compact = parts.trace_title.is_empty();
    let lines = if grid.width < 60 { 2 } else { 1 };
    let title = if compact {
        if grid.height <= lines {
            return;
        }
        let title = Rect::new(grid.x, grid.y, grid.width, lines);
        grid.y += lines;
        grid.height -= lines;
        title
    } else {
        parts.trace_title
    };
    let cells = app.interpreter.memory().len();
    let cols = cells.min(usize::from(grid.width));
    let rows = cells.div_ceil(cols).min(usize::from(grid.height));
    let map = Heatmap::new(
        cells,
        cols * rows,
        app.recent().map(|event| event.ptr_after),
    );
    let current = map.bin(app.interpreter.current_ptr());
    let range = format!(
        "{} 0-{}",
        super::step_count(app.recent().count()),
        cells - 1
    );
    let marker = format!("◆{}", map.hits[current]);
    if title.height == 2 {
        for (row, text) in title.rows().zip([format!("{range} {marker}"), map.unit()]) {
            f.render_widget(Line::from(text).fg(theme.muted).bg(theme.panel), row);
        }
    } else {
        let unit = if map.hits[current] == 1 {
            "hit"
        } else {
            "hits"
        };
        band(
            f,
            theme,
            title,
            "HEATMAP",
            format!("{range} {} {marker} {unit}", map.unit()),
        );
    }

    // Stretch small tapes over the available area without duplicating visits.
    let buf = f.buffer_mut();
    let width = usize::from(grid.width);
    let height = usize::from(grid.height);
    for (bin, &hits) in map.hits.iter().enumerate() {
        let row = bin / cols;
        let col = bin % cols;
        let left = col * width / cols;
        let right = (col + 1) * width / cols;
        let top = row * height / rows;
        let bottom = (row + 1) * height / rows;
        let (symbol, intensity) = match hits {
            0 => ('·', 0.12),
            1 => ('░', 0.4),
            2..=4 => ('▒', 0.6),
            5..=15 => ('▓', 0.8),
            _ => ('█', 1.0),
        };
        let color = glow::blend(theme.panel, theme.accent, intensity);
        for y in top..bottom {
            for x in left..right {
                let cell = &mut buf[(grid.x + x as u16, grid.y + y as u16)];
                if bin == current && x == (left + right) / 2 && y == (top + bottom) / 2 {
                    cell.set_char('◆').set_fg(theme.active);
                } else {
                    cell.set_char(symbol).set_fg(color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bins_cover_uneven_tapes_and_both_edges() {
        let map = Heatmap::new(10, 3, 0..10);
        assert_eq!(map.hits, [4, 3, 3]);
        assert_eq!(map.unit(), "3-4 cells/bin");
        let map = Heatmap::new(2, 100, [0, 1, 1].into_iter());
        assert_eq!(map.hits, [1, 2]);
        assert_eq!(map.unit(), "1 cell/bin");
        let map = Heatmap::new(1 << 24, 640, [0, (1 << 24) - 1].into_iter());
        assert_eq!(map.hits[0], 1);
        assert_eq!(map.hits[639], 1);
    }
}
