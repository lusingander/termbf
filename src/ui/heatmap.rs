use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

use super::{App, Layout, band, glow};
use crate::app::RECENT_LIMIT;

#[derive(Clone, Copy, Default)]
struct Bin {
    hits: u8,
    light: f32,
}

struct Heatmap {
    cells: usize,
    bins: Vec<Bin>,
}

impl Heatmap {
    fn new(cells: usize, slots: usize, visits: impl Iterator<Item = usize>) -> Self {
        let mut map = Self {
            cells,
            bins: vec![Bin::default(); cells.min(slots)],
        };
        for addr in visits {
            let bin = map.bin(addr);
            map.bins[bin].hits += 1;
        }
        map
    }

    fn bin(&self, addr: usize) -> usize {
        (addr as u64 * self.bins.len() as u64 / self.cells as u64) as usize
    }

    // Invert the floor division in bin(). Uneven bins can differ by one cell.
    fn bounds(&self, bin: usize) -> (usize, usize) {
        let start =
            |i: usize| (i as u64 * self.cells as u64).div_ceil(self.bins.len() as u64) as usize;
        (start(bin), start(bin + 1) - 1)
    }

    // Project motion onto the current grid each frame. Only history sets hit counts.
    fn illuminate(&mut self, app: &App, current: usize) {
        if app.monochrome {
            return;
        }
        if let Some((event, t)) = app.motion.rewind() {
            // History and the marker are already restored. Pass the light
            // between the two bins, even across a row break.
            let from = self.bin(event.ptr_after);
            let arrival = 1. - (2. * t - 1.).abs();
            if from != current {
                self.bins[from].light = 0.65 * (1. - t * 2.).max(0.);
                self.bins[current].light = arrival;
            } else {
                self.bins[current].light = 0.65 * arrival;
            }
            return;
        }

        for (pulse, fade) in app.motion.trail() {
            let from = self.bin(pulse.event.ptr_before);
            if from != current && from != self.bin(pulse.event.ptr_after) {
                // Crossing a boundary repeatedly must not accumulate brightness.
                self.bins[from].light = self.bins[from].light.max(0.45 * fade);
            }
        }

        // Older pulses may outlive the latest instruction. Never relight the
        // current bin from one of those pulses after a short move ends.
        if let Some(pulse) = app.motion.iter().next_back().filter(|p| p.steps_ago == 0) {
            let revisiting =
                self.bin(pulse.event.ptr_before) == current && self.bins[current].hits > 1;
            let peak = if pulse.is_fast() {
                0.4
            } else if revisiting {
                0.65
            } else {
                1.
            };
            let t = pulse.progress().max(pulse.age.as_secs_f32() / 0.14);
            self.bins[current].light = peak * (1. - t).max(0.).powi(2);
        }
    }

    fn unit(&self) -> String {
        let min = self.cells / self.bins.len();
        let max = self.cells.div_ceil(self.bins.len());
        if max == 1 {
            "1 cell/bin".into()
        } else if min == max {
            format!("{min} cells/bin")
        } else {
            format!("{min}-{max} cells/bin")
        }
    }
}

fn render_title(f: &mut Frame, title: Rect, app: &App, map: &Heatmap, current: usize) {
    let theme = &app.theme;
    let hits = map.bins[current].hits;
    let last = map.cells - 1;
    let range = format!("{} 0-{last}", super::step_count(app.recent().count()));
    let unit = map.unit();

    // Reserve room for the largest address and count so the label stays
    // visible as the pointer moves. Single-cell bins need no extra label.
    let fixed = if title.height == 2 {
        unit.len()
    } else {
        format!(" HEATMAP  {RECENT_LIMIT} steps 0-{last} {unit} ◆{RECENT_LIMIT} hits ")
            .chars()
            .count()
    };
    let required = fixed + "  Bin -".len() + 2 * last.to_string().len();
    let bin = if map.bins.len() < map.cells && required <= usize::from(title.width) {
        let (lo, hi) = map.bounds(current);
        if lo == hi {
            format!("  Bin {lo}")
        } else {
            format!("  Bin {lo}-{hi}")
        }
    } else {
        String::new()
    };

    if title.height == 2 {
        for (row, text) in title
            .rows()
            .zip([format!("{range} ◆{hits}"), format!("{unit}{bin}")])
        {
            f.render_widget(Line::from(text).fg(theme.muted).bg(theme.panel), row);
        }
    } else {
        let noun = if hits == 1 { "hit" } else { "hits" };
        band(
            f,
            theme,
            title,
            &format!("HEATMAP{bin}"),
            format!("{range} {unit} ◆{hits} {noun}"),
        );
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
    let mut map = Heatmap::new(
        cells,
        cols * rows,
        app.recent().map(|event| event.ptr_after),
    );
    let current = map.bin(app.interpreter.current_ptr());
    map.illuminate(app, current);
    render_title(f, title, app, &map, current);

    // Stretch small tapes over the available area without duplicating visits.
    let buf = f.buffer_mut();
    let width = usize::from(grid.width);
    let height = usize::from(grid.height);
    for (bin, &Bin { hits, light }) in map.bins.iter().enumerate() {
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
        let center = ((left + right) / 2, (top + bottom) / 2);
        for y in top..bottom {
            for x in left..right {
                let cell = &mut buf[(grid.x + x as u16, grid.y + y as u16)];
                let marker = bin == current && (x, y) == center;
                if marker {
                    cell.set_char('◆')
                        .set_fg(glow::blend(theme.active, theme.flash, light));
                } else {
                    cell.set_char(symbol).set_fg(color);
                }
                if light > 0. {
                    // Keep large bins from flashing across the whole screen.
                    let distance = x.abs_diff(center.0) + 2 * y.abs_diff(center.1);
                    let strength = light / (1. + distance as f32 * 0.2);
                    cell.set_bg(glow::blend(
                        theme.background,
                        theme.movement,
                        strength * 0.5,
                    ));
                    if !marker && symbol == '█' {
                        // A solid block covers the background completely.
                        cell.set_fg(glow::blend(color, theme.flash, strength * 0.35));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_bounds_include_exactly_the_addresses_mapped_to_each_bin() {
        for (cells, slots) in [(10, 3), (10, 9), (2, 100), (30_000, 640), (1 << 24, 640)] {
            let map = Heatmap::new(cells, slots, std::iter::empty());
            let mut next = 0;
            for bin in 0..map.bins.len() {
                let (first, last) = map.bounds(bin);
                assert_eq!(first, next);
                assert_eq!(map.bin(first), bin);
                assert_eq!(map.bin(last), bin);
                next = last + 1;
            }
            assert_eq!(next, cells);
        }
    }

    #[test]
    fn bins_cover_uneven_tapes_and_both_edges() {
        let map = Heatmap::new(10, 3, 0..10);
        assert!(map.bins.iter().map(|b| b.hits).eq([4, 3, 3]));
        assert_eq!(map.unit(), "3-4 cells/bin");
        let map = Heatmap::new(2, 100, [0, 1, 1].into_iter());
        assert!(map.bins.iter().map(|b| b.hits).eq([1, 2]));
        assert_eq!(map.unit(), "1 cell/bin");
        let map = Heatmap::new(1 << 24, 640, [0, (1 << 24) - 1].into_iter());
        assert_eq!(map.bins[0].hits, 1);
        assert_eq!(map.bins[639].hits, 1);
    }
}
