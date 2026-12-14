use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

use unicode_width::UnicodeWidthStr;

use super::{App, State, View, keys};

pub(super) fn playback_label(app: &App) -> &'static str {
    match app.state {
        State::Ready => "Play",
        State::Running => "Pause",
        State::Paused => "Resume",
        State::Done if app.interpreter.total_step_count() == 0 => "Empty program",
        State::Done => "Replay",
        State::Error(_) => "Unavailable",
    }
}

fn shortcuts(app: &App) -> [keys::Hint; 16] {
    let reset = if matches!(app.state, State::Done | State::Error(_)) {
        "r/Enter"
    } else {
        "r"
    };
    let view = match app.view.next() {
        View::Trace => "Show trace",
        View::Bits => "Show bits",
        View::Bars => "Show bars",
        View::Heatmap => "Show heatmap",
        View::Tape => "Show tape",
    };
    [
        ("Space", playback_label(app)),
        ("h / l", "Back / step"),
        ("j / k", "Slower/faster"),
        (reset, "Reset"),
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
    let theme = &app.theme;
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
            .fg(theme.accent)
            .bg(theme.panel)
            .bold(),
        row(0),
    );
    // Leave at least one column between the longest key and its action.
    let key_width = rows.iter().map(|(key, _)| key.width()).max().unwrap() as u16;
    let action_width = rows.iter().map(|(_, action)| action.width()).max().unwrap() as u16;
    let action_x = width
        .saturating_sub(action_width + 1)
        .clamp(key_width + 2, key_width + 5);
    for (i, (key, action)) in rows
        .into_iter()
        .skip(offset)
        .take(usize::from(height - 2))
        .enumerate()
    {
        let y = y + i as u16 + 1;
        f.render_widget(keys::key(theme, key), Rect::new(x + 1, y, action_x - 2, 1));
        f.render_widget(
            action.fg(theme.text),
            Rect::new(x + action_x, y, width - action_x - 1, 1),
        );
    }
    let scroll: &[keys::Hint] = if max_scroll(app, height) > 0 {
        &[("jk", "Scroll")]
    } else {
        &[]
    };
    f.render_widget(
        keys::bar(theme, width, scroll, &[("Esc", "Close")]),
        row(height - 1),
    );
}
