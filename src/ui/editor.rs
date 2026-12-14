use std::collections::HashSet;

use super::*;
use crate::app::editor::{Editor, Target, display};

#[derive(Default)]
struct Brackets {
    unmatched: HashSet<usize>,
    pair: Option<(usize, usize)>,
}

impl Brackets {
    fn scan(text: &str, cursor: usize) -> Self {
        let mut brackets = Self::default();
        let mut stack = Vec::new();
        for (i, byte) in text.bytes().enumerate() {
            match byte {
                b'[' => stack.push(i),
                b']' => match stack.pop() {
                    Some(open) if cursor == open || cursor == i => brackets.pair = Some((open, i)),
                    None => {
                        brackets.unmatched.insert(i);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        brackets.unmatched.extend(stack);
        brackets
    }

    fn style(&self, index: usize, glyph: &str) -> Style {
        if self.unmatched.contains(&index) {
            return Style::new().white().on_red().bold();
        }
        if self.pair.is_some_and(|(a, b)| index == a || index == b) {
            return Style::new().black().on_yellow().bold();
        }
        let color = match glyph.as_bytes()[0] {
            b'+' | b'-' => MINT,
            b'>' | b'<' => Color::Cyan,
            b'[' | b']' => Color::Yellow,
            b'.' | b',' => Color::Magenta,
            _ => MUTED,
        };
        Style::new().fg(color)
    }
}

pub(super) fn render(f: &mut Frame, app: &App, draft: &Editor) {
    let area = f.area();
    let row = |y| Rect::new(0, y, area.width, 1);
    let source = draft.target == Target::Source;
    let title = if source { "EDIT SOURCE" } else { "EDIT INPUT" };
    let cursor = draft.cursor();
    let text = &draft.text;
    let line = text[..cursor].bytes().filter(|b| *b == b'\n').count();
    let prefix = text[..cursor].rsplit('\n').next().unwrap();
    let col: usize = prefix.graphemes(true).map(|g| display(g).width()).sum();
    let location = if area.width >= 40 {
        format!("{}:{}", line + 1, prefix.chars().count() + 1)
    } else {
        String::new()
    };
    let mut heading = format!("{title}   draft");
    if source && app.dirty() {
        heading.push_str(" *");
    }
    if source
        && heading.width() + app.document.name.width() + location.width() + 6
            <= usize::from(area.width)
    {
        heading.push_str("   ");
        heading.push_str(&app.document.name);
    }
    band(f, row(0), &heading, &location);

    let divider = area.height - (area.height / 3).clamp(3, 8);
    let height = usize::from(divider - 1);
    let count = text.bytes().filter(|b| *b == b'\n').count() + 1;
    let top = line
        .saturating_sub(height / 2)
        .min(count.saturating_sub(height));
    let gutter = count.to_string().len().max(2);
    let width = area.width as usize - gutter - 2;
    let scroll = (col + 2).saturating_sub(width);
    let brackets = source.then(|| Brackets::scan(text, cursor));
    let selection = draft.selected();
    let mut offset = 0;
    for (i, raw) in text.split('\n').enumerate().take(top + height) {
        let start = offset;
        offset += raw.len() + 1;
        if i < top {
            continue;
        }
        let y = (1 + i - top) as u16;
        let label = format!(" {:>gutter$} ", i + 1);
        let mut spans = vec![Span::styled(label, if i == line { MINT } else { MUTED })];
        let mut x = 0;
        let mut skipped = 0;
        let body = if i + 1 < count {
            raw.strip_suffix('\r').unwrap_or(raw)
        } else {
            raw
        };
        for (byte, glyph) in body.grapheme_indices(true) {
            let glyph = display(glyph);
            let left = x;
            x += glyph.width();
            if left < scroll {
                skipped = x;
                continue;
            }
            if x - skipped > width {
                break;
            }
            let index = start + byte;
            let mut style = brackets
                .as_ref()
                .map_or(Style::new(), |b| b.style(index, glyph));
            if selection.contains(&index) {
                style = style.on_blue();
            }
            spans.push(Span::styled(glyph, style));
        }
        if selection.contains(&(start + body.len())) {
            spans.push(Span::raw(" ").on_blue());
        }
        if i == line && !draft.confirm && app.dialog.is_none() {
            f.set_cursor_position(((gutter + 2 + col - skipped) as u16, y));
        }
        f.render_widget(Line::from(spans), row(y));
    }

    let bottom = area.height - 1;
    if draft.initial {
        band(f, row(divider), "NO PREVIOUS RUN", "");
        f.render_widget(
            Line::from(" Discard quits termbf").fg(MUTED),
            row(divider + 1),
        );
    } else {
        previous_run(f, app, divider, bottom);
    }

    let footer = if draft.confirm {
        let choices = if area.width < 34 {
            [("a", "Apply"), ("d", "Drop"), ("c", "Edit")]
        } else {
            [("a", "Apply"), ("d", "Discard"), ("c", "Continue")]
        };
        keys::bar(area.width, &[], &choices)
    } else if let Some(error) = &draft.error {
        Line::from(error.as_str()).red().bg(PANEL)
    } else {
        let mut actions = vec![("Esc", "Menu"), ("Ctrl+Enter", "Apply")];
        if source {
            actions.extend([("Ctrl+S", "Save"), ("Ctrl+R", "Reload")]);
        } else {
            actions.extend([
                ("Shift+←→", "Select"),
                ("Ctrl+C", "Copy"),
                ("Ctrl+V", "Paste"),
            ]);
        }
        actions.extend([("Ctrl+Z", "Undo"), ("Ctrl+Y", "Redo")]);
        keys::bar(area.width, &actions, &[])
    };
    f.render_widget(footer, row(bottom));
}

fn previous_run(f: &mut Frame, app: &App, divider: u16, bottom: u16) {
    let area = f.area();
    let row = |y| Rect::new(0, y, area.width, 1);
    let vm = &app.interpreter;
    let summary = if area.width >= 40 {
        format!(
            "{}   {}",
            status(app.state),
            step_count(vm.total_step_count())
        )
    } else {
        String::new()
    };
    band(f, row(divider), "PREVIOUS RUN", &summary);

    let mut y = divider + 1;
    if bottom - y >= 4 {
        f.render_widget(
            Memory {
                window: app.tape_window(area.width),
                bytes: vm.memory(),
                format: app.value_format,
                ptr: vm.current_ptr(),
            },
            Rect::new(0, y, area.width, 2),
        );
        y += 2;
    }
    f.render_widget(
        Line::from(format!(" OUTPUT   {} B", vm.output().len())).fg(MUTED),
        row(y),
    );
    let rows = bottom - y - 1;
    for (n, value) in app.output.lines(vm.output(), rows).into_iter().enumerate() {
        f.render_widget(Line::from(value).fg(MINT), row(y + 1 + n as u16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::Interpreter, program::Program};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn source_marks_nested_pairs_and_unmatched_brackets_across_lines() {
        let vm = Interpreter::new(Program::parse(String::new()).unwrap(), b"", 1, false).unwrap();
        let mut app = App::new(vm, false);
        let mut draft = Editor::new(Target::Source, "あ[+[\n-]]][".into());
        draft.seek("あ".len());
        app.editor = Some(draft);
        let mut terminal = Terminal::new(TestBackend::new(24, 8)).unwrap();
        terminal.draw(|f| crate::ui::render(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        assert_eq!(buf[(6, 1)].bg, Color::Yellow);
        assert_eq!(buf[(7, 1)].fg, MINT);
        assert_eq!(buf[(8, 1)].fg, Color::Yellow);
        assert_eq!(buf[(6, 2)].bg, Color::Yellow);
        assert_eq!(buf[(7, 2)].bg, Color::Red);
        assert_eq!(buf[(8, 2)].bg, Color::Red);
    }
}
