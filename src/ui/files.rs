use super::*;
use crate::app::{
    files::{Action, Dialog},
    startup::SAMPLES,
};
use ratatui::widgets::Clear;

pub(super) fn render(f: &mut Frame, app: &App) {
    let theme = &app.theme;
    let area = f.area();
    if let Some(dialog) = &app.dialog {
        let (title, value, choices): (_, _, &[keys::Hint]) = match dialog {
            Dialog::Path(Action::Open, path) => (
                "Open file",
                path.clone(),
                &[("Enter", "Open"), ("Esc", "Cancel")],
            ),
            Dialog::Path(Action::SaveAndQuit, path) => (
                "Save as and quit",
                path.clone(),
                &[("Enter", "Save"), ("Esc", "Cancel")],
            ),
            Dialog::Path(Action::Save, path) => (
                "Save as",
                path.clone(),
                &[("Enter", "Save"), ("Esc", "Cancel")],
            ),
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
                &[("y", "Overwrite"), ("Esc", "Cancel")],
            ),
            Dialog::Reload => (
                "Discard and reload?",
                app.document.name.clone(),
                &[("d", "Reload"), ("Esc", "Cancel")],
            ),
            Dialog::Quit => (
                "Unsaved source",
                app.document.name.clone(),
                if area.width >= 40 {
                    &[("s", "Save"), ("d", "Discard"), ("Esc", "Cancel")]
                } else {
                    &[("s", "Save"), ("d", "Drop"), ("Esc", "Back")]
                },
            ),
        };
        // Keep the surrounding run visible without leaving half a line on either side.
        f.buffer_mut().set_style(
            area,
            Style::reset().bg(theme.background).fg(theme.muted).dim(),
        );
        let width = area.width.min(64);
        let panel = Rect::new((area.width - width) / 2, (area.height - 7) / 2, width, 7);
        let strip = Rect::new(0, panel.y, area.width, panel.height);
        f.render_widget(Clear, strip);
        f.buffer_mut()
            .set_style(strip, Style::new().bg(theme.background));
        f.buffer_mut()
            .set_style(panel, Style::new().bg(theme.panel));
        let row = |n| Rect::new(panel.x + 1, panel.y + 1 + n, panel.width - 2, 1);
        f.render_widget(
            Line::from(title.to_uppercase()).fg(theme.accent).bold(),
            row(0),
        );
        let editing = matches!(dialog, Dialog::Path(..));
        let room = usize::from(row(2).width) - usize::from(editing);
        let tail = name_tail(&value, room);
        let used = tail.width();
        f.render_widget(Line::from(tail).fg(theme.text), row(2));
        if editing {
            f.set_cursor_position((row(2).x + used as u16, row(2).y));
        }
        f.render_widget(
            keys::bar(theme, width, &[], choices),
            Rect::new(panel.x, row(4).y, width, 1),
        );
    }
    if let Some(message) = &app.message {
        let row = Rect::new(0, area.bottom() - 1, area.width, 1);
        f.render_widget(Clear, row);
        f.render_widget(
            Line::from(message.as_str())
                .fg(theme.notice)
                .bg(theme.panel),
            row,
        );
    }
}

pub(super) fn startup(f: &mut Frame, selected: usize, theme: &ColorTheme) {
    let area = f.area();
    let spacious = area.height >= 13;
    let files = u16::from(area.height >= 10);
    let samples = u16::from(area.height >= 9);
    let gap = u16::from(spacious);
    let height = 8 + files + samples + 3 * gap;
    let width = area.width.min(52);
    let top = (area.height - height) / 2;
    let row = |n| Rect::new((area.width - width) / 2, top + n, width, 1);
    band(
        f,
        theme,
        row(0),
        "▟▛ termbf",
        if width >= 36 {
            "Brainf*ck visualizer"
        } else {
            ""
        },
    );
    let first_file = 1 + gap + files;
    let first_sample = first_file + 2 + gap + samples;
    if files > 0 {
        f.render_widget(
            Line::from(" FILES").fg(theme.muted).bold(),
            row(first_file - 1),
        );
    }
    if samples > 0 {
        f.render_widget(
            Line::from(" SAMPLES").fg(theme.muted).bold(),
            row(first_sample - 1),
        );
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
        let offset = if i < 2 { first_file } else { first_sample - 2 };
        let indent = if i >= 2 && samples == 0 { "   " } else { " " };
        let active = selected == i;
        let style = if active {
            Style::new().bg(theme.panel).fg(theme.accent).bold()
        } else {
            Style::new().fg(theme.text)
        };
        let marker = if active { "›" } else { " " };
        f.render_widget(
            Line::from(vec![
                format!("{indent}{marker}  ").into(),
                keys::key(theme, key),
                format!(" {label}").into(),
            ])
            .style(style),
            row(i as u16 + offset),
        );
    }
    let choices = [
        ("jk", if width >= 32 { "Select" } else { "" }),
        ("Enter", "Open"),
        ("q", "Quit"),
    ];
    f.render_widget(keys::bar(theme, width, &[], &choices), row(height - 1));
}
