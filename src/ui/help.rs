use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

use super::{App, MINT, PANEL, State, View, keys};

fn shortcuts(app: &App) -> [(&'static str, &'static str); 17] {
    let play = match app.state {
        State::Done if app.interpreter.total_step_count() == 0 => "Empty program",
        State::Done => "Replay",
        State::Error(_) => "Unavailable",
        State::Paused => "Resume",
        _ => "Play",
    };
    let view = match app.view.next() {
        View::Trace => "Show trace",
        View::Bits => "Show bits",
        View::Bars => "Show bars",
        View::Heatmap => "Show heatmap",
        View::Tape => "Show tape",
    };
    [
        ("Space", play),
        ("← / →", "Back / step"),
        ("↑ / ↓", "Change speed"),
        ("r", "Reset"),
        ("m", view),
        ("v", "HEX DEC ASCII"),
        (
            "f",
            if app.focus {
                "Exit focus"
            } else {
                "Focus mode"
            },
        ),
        (
            "a",
            if app.motion.enabled() {
                "Disable FX"
            } else {
                "Enable FX"
            },
        ),
        ("PgUp/Dn", "Scroll output"),
        ("End", "Follow output"),
        ("e", "Edit source"),
        ("i", "Edit input"),
        ("Ctrl+S", "Save source"),
        ("Ctrl+R", "Reload file"),
        ("Esc", if app.focus { "Exit focus" } else { "Pause" }),
        ("?", "Show help"),
        ("q/Ctrl+C", "Quit"),
    ]
}

pub(crate) fn max_scroll(app: &App, height: u16) -> usize {
    shortcuts(app)
        .len()
        .saturating_sub(usize::from(height.saturating_sub(2)))
}

pub(super) fn render(f: &mut Frame, app: &App, offset: usize) {
    let area = f.area();
    let width = area.width.min(40);
    let rows = shortcuts(app);
    let height = area.height.min(rows.len() as u16 + 2);
    let x = (area.width - width) / 2;
    let y = (area.height - height) / 2;
    let row = |i| Rect::new(x, y + i, width, 1);
    let offset = offset.min(max_scroll(app, height));
    f.render_widget(
        Line::from(format!(" HELP   {}", super::status(app.state)))
            .fg(MINT)
            .bg(PANEL)
            .bold(),
        row(0),
    );
    for (i, (key, action)) in rows
        .into_iter()
        .skip(offset)
        .take(usize::from(height - 2))
        .enumerate()
    {
        let label = Line::from(vec![
            " ".into(),
            keys::key(format!("{key:<9}")),
            action.white(),
        ]);
        f.render_widget(label, row(i as u16 + 1));
    }
    let scroll: &[keys::Hint] = if max_scroll(app, height) > 0 {
        &[("↑↓", "Scroll")]
    } else {
        &[]
    };
    f.render_widget(
        keys::bar(width, scroll, &[("Esc", "Close")]),
        row(height - 1),
    );
}
