use super::*;
use crate::app::files::Dialog;
use ratatui::widgets::Clear;

pub(super) fn render(f: &mut Frame, app: &App) {
    let area = f.area();
    if let Some(dialog) = &app.dialog {
        let (title, value, keys) = match dialog {
            Dialog::Path(_, path) => ("Save as", path.clone(), "Enter save  Esc cancel"),
            Dialog::Overwrite(_, path) => (
                "Overwrite file?",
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
        let mut tail = value.as_str();
        let mut used = 0;
        for (index, glyph) in value.grapheme_indices(true).rev() {
            if used + glyph.width() >= usize::from(row(2).width) {
                tail = &value[index + glyph.len()..];
                break;
            }
            used += glyph.width();
        }
        f.render_widget(Line::from(tail).white(), row(2));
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
