use super::*;
use crate::app::{
    files::{Action, Dialog},
    startup::SAMPLES,
};
use ratatui::widgets::Clear;

pub(super) fn render(f: &mut Frame, app: &App) {
    let area = f.area();
    if let Some(dialog) = &app.dialog {
        let (title, value, keys) = match dialog {
            Dialog::Path(Action::Open, path) => {
                ("Open file", path.clone(), "Enter open  Esc cancel")
            }
            Dialog::Path(Action::SaveAndQuit, path) => {
                ("Save as and quit", path.clone(), "Enter save  Esc cancel")
            }
            Dialog::Path(Action::Save, path) => ("Save as", path.clone(), "Enter save  Esc cancel"),
            Dialog::Overwrite(action, path) => (
                if matches!(action, Action::SaveAndQuit) {
                    "Overwrite and quit?"
                } else {
                    "Overwrite file?"
                },
                path.to_string_lossy()
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect(),
                "y overwrite Esc cancel",
            ),
            Dialog::Reload => (
                "Discard and reload?",
                app.document.name.clone(),
                "d reload  Esc cancel",
            ),
            Dialog::Quit => (
                "Unsaved source",
                app.document.name.clone(),
                if area.width >= 40 {
                    "s save   d discard   Esc cancel"
                } else {
                    "s save d drop Esc back"
                },
            ),
        };
        let width = area.width.min(80);
        let panel = Rect::new((area.width - width) / 2, (area.height - 5) / 2, width, 5);
        f.render_widget(Clear, panel);
        f.buffer_mut().set_style(panel, Style::new().bg(PANEL));
        let row = |n| Rect::new(panel.x + 1, panel.y + n, panel.width - 2, 1);
        f.render_widget(Line::from(title).fg(MINT).bold(), row(0));
        let room = usize::from(row(2).width) - 1;
        let mut used = value.width();
        let mut tail = value.as_str();
        if used > room {
            used = 1;
            for (index, glyph) in value.grapheme_indices(true).rev() {
                if used + glyph.width() > room {
                    tail = &value[index + glyph.len()..];
                    break;
                }
                used += glyph.width();
            }
        }
        let prefix = if tail.len() == value.len() { "" } else { "…" };
        f.render_widget(Line::from(format!("{prefix}{tail}")).white(), row(2));
        if matches!(dialog, Dialog::Path(..)) {
            f.set_cursor_position((row(2).x + used as u16, row(2).y));
        }
        f.render_widget(Line::from(keys).fg(MINT), row(4));
    }
    if let Some(message) = &app.message {
        let row = Rect::new(0, area.bottom() - 1, area.width, 1);
        f.render_widget(Clear, row);
        f.render_widget(Line::from(message.as_str()).yellow().bg(PANEL), row);
    }
}

pub(super) fn startup(f: &mut Frame, selected: usize) {
    let area = f.area();
    let wide = area.width >= 50 && area.height >= 14;
    let width = area.width.min(52);
    let top = (area.height - if wide { 12 } else { 8 }) / 2;
    let row = |n| Rect::new((area.width - width) / 2, top + n, width, 1);
    band(
        f,
        row(0),
        "▟▛ termbf",
        if wide { "Brainf*ck visualizer" } else { "" },
    );
    if wide {
        f.render_widget(Line::from(" SAMPLES").fg(MUTED), row(5));
    }
    let entries = [("n", "New source"), ("o", "Open file")]
        .into_iter()
        .map(|(key, label)| (key.to_owned(), label))
        .chain(
            SAMPLES
                .iter()
                .enumerate()
                .map(|(i, (name, _))| ((i + 1).to_string(), *name)),
        );
    for (i, (key, label)) in entries.enumerate() {
        let offset = if !wide {
            1
        } else if i < 2 {
            2
        } else {
            4
        };
        let active = selected == i;
        let style = if active {
            Style::new().bg(PANEL).fg(MINT).bold()
        } else {
            Style::new().white()
        };
        let marker = if active { "›" } else { " " };
        f.render_widget(
            Line::from(format!(" {marker}  {key}   {label}")).style(style),
            row(i as u16 + offset),
        );
    }
    let keys = if wide {
        " ↑↓ select   Enter open   q quit"
    } else {
        " ↑↓  Enter open  q quit"
    };
    f.render_widget(Line::from(keys).fg(MUTED), row(if wide { 11 } else { 7 }));
}
