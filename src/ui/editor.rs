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

    fn style(&self, theme: &ColorTheme, index: usize, glyph: &str) -> Style {
        if self.unmatched.contains(&index) {
            return Style::new().fg(theme.ink).bg(theme.error).bold();
        }
        if self.pair.is_some_and(|(a, b)| index == a || index == b) {
            return Style::new().fg(theme.ink).bg(theme.active).bold();
        }
        Style::new().fg(theme.instruction(glyph.as_bytes()[0]))
    }
}

// Reserve space for clipped ends and for the cursor just past the last glyph.
// Keep the other end of a selection or bracket pair in view when it fits.
fn window(body: &str, width: usize, cursor: usize, other: usize) -> (usize, usize) {
    let mut left = cursor;
    let mut right = cursor;
    let mut remaining = width - usize::from(cursor == body.len());
    // Include the cursor glyph and any selected text to its right first.
    // Then fill leftwards and use spare space for the remaining suffix.
    for limit in [other.max(cursor + 1), body.len()] {
        for glyph in body[right..].graphemes(true) {
            let size = display(glyph).width();
            let markers = usize::from(left > 0) + usize::from(right + glyph.len() < body.len());
            if right >= limit || size + markers > remaining {
                break;
            }
            right += glyph.len();
            remaining -= size;
        }
        for (index, glyph) in body[..left].grapheme_indices(true).rev() {
            let size = display(glyph).width();
            let markers = usize::from(index > 0) + usize::from(right < body.len());
            if size + markers > remaining {
                break;
            }
            left = index;
            remaining -= size;
        }
    }
    (left, right)
}

pub(super) fn render(f: &mut Frame, app: &App, draft: &Editor) {
    let theme = &app.theme;
    let area = f.area();
    let row = |y| Rect::new(0, y, area.width, 1);
    let source = draft.target == Target::Source;
    let cursor = draft.cursor();
    let text = &draft.text;
    let line = text[..cursor].bytes().filter(|b| *b == b'\n').count();
    let prefix = text[..cursor].rsplit('\n').next().unwrap();
    let width = usize::from(area.width);
    let title = match (source, width < 32) {
        (true, true) => "EDIT SRC",
        (false, true) => "EDIT IN",
        (true, false) => "EDIT SOURCE",
        (false, false) => "EDIT INPUT",
    };
    let marker = if source && app.dirty() { "*" } else { "" };
    let room = width - title.len() - marker.len() - 4;
    let location = format!("{}:{}", line + 1, prefix.chars().count() + 1);
    let stats = if location.len() + 7 <= room {
        format!("draft  {location}")
    } else {
        name_tail(&location, room)
    };
    let name = name_tail(&app.document.name, room.saturating_sub(stats.width() + 2));
    let heading = if name.is_empty() {
        format!("{title}{marker}")
    } else {
        format!("{title}  {name}{marker}")
    };
    band(f, theme, row(0), &heading, stats);

    let divider = area.height - (area.height / 3).clamp(3, 8);
    let height = usize::from(divider - 1);
    let count = text.bytes().filter(|b| *b == b'\n').count() + 1;
    let top = line
        .saturating_sub(height / 2)
        .min(count.saturating_sub(height));
    let gutter = count.to_string().len();
    let width = area.width as usize - gutter - 3;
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
        let label = format!(" {:>gutter$}  ", i + 1);
        let mut spans = vec![Span::styled(
            label,
            if i == line { theme.active } else { theme.muted },
        )];
        let body = if i + 1 < count {
            raw.strip_suffix('\r').unwrap_or(raw)
        } else {
            raw
        };
        let end = start + body.len();
        let pair = brackets
            .as_ref()
            .and_then(|b| b.pair)
            .map(|(a, b)| if cursor == a { b } else { a })
            .filter(|p| (start..end).contains(p));
        let anchor = if i == line {
            cursor.min(end)
        } else {
            pair.unwrap_or_else(|| {
                if !selection.is_empty() && (start..end).contains(&selection.start) {
                    selection.start
                } else {
                    start
                }
            })
        };
        let other = pair.map_or(selection.end.clamp(start, end), |p| p + 1);
        let (left, right) = window(body, width, anchor - start, other - start);
        if left > 0 {
            spans.push(Span::styled("…", theme.muted));
        }
        let mut x = gutter + 3 + usize::from(left > 0);
        for (byte, glyph) in body[left..right].grapheme_indices(true) {
            let glyph = display(glyph);
            let index = start + left + byte;
            if index < cursor {
                x += glyph.width();
            }
            let mut style = brackets
                .as_ref()
                .map_or(Style::new(), |b| b.style(theme, index, glyph));
            if selection.contains(&index) {
                style = style.fg(theme.text).bg(theme.selection);
            }
            spans.push(Span::styled(glyph, style));
        }
        if right < body.len() {
            spans.push(Span::styled("…", theme.muted));
        } else if selection.contains(&end) {
            spans.push(Span::raw(" ").bg(theme.selection));
        }
        if i == line && !draft.confirm && app.dialog.is_none() {
            f.set_cursor_position((x as u16, y));
        }
        f.render_widget(Line::from(spans), row(y));
    }

    let bottom = area.height - 1;
    if draft.initial {
        band(f, theme, row(divider), "NO PREVIOUS RUN", "");
        f.render_widget(
            Line::from(" Discard quits termbf").fg(theme.muted),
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
        keys::bar(theme, area.width, &[], &choices)
    } else if let Some(error) = &draft.error {
        Line::from(error.as_str()).fg(theme.error).bg(theme.panel)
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
        keys::bar(theme, area.width, &actions, &[])
    };
    f.render_widget(footer, row(bottom));
}

fn previous_run(f: &mut Frame, app: &App, divider: u16, bottom: u16) {
    let theme = &app.theme;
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
    band(f, theme, row(divider), "PREVIOUS RUN", summary);

    let mut y = divider + 1;
    if bottom - y >= 4 {
        f.render_widget(
            Memory {
                theme,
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
        Line::from(format!(" OUTPUT   {} B", vm.output().len())).fg(theme.muted),
        row(y),
    );
    let rows = bottom - y - 1;
    for (n, value) in app.output.lines(vm.output(), rows).into_iter().enumerate() {
        f.render_widget(Line::from(value).fg(theme.muted), row(y + 1 + n as u16));
    }
    f.buffer_mut().set_style(
        Rect::new(0, divider + 1, area.width, bottom - divider - 1),
        Style::new().dim().not_bold(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::Interpreter, program::Program};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn clipping_keeps_the_cursor_pair_and_selected_graphemes_visible() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let vm = Interpreter::new(Program::parse(String::new()).unwrap(), b"", 1, false).unwrap();
        let mut app = App::new(vm, false);
        let prefix = "あ".repeat(20);
        let text = format!("{prefix}[👩‍💻é+++++]{prefix}");
        let mut draft = Editor::new(Target::Source, text.clone());
        draft.seek(prefix.len());
        app.editor = Some(draft);
        let mut terminal = Terminal::new(TestBackend::new(24, 8)).unwrap();
        let mut draw = |app: &App| {
            terminal.draw(|f| crate::ui::render(f, app)).unwrap();
            let backend = terminal.backend();
            (backend.buffer().clone(), backend.cursor_position())
        };
        let (buf, cursor) = draw(&app);
        assert_eq!(buf[cursor].symbol(), "[");
        assert_eq!(buf[cursor].bg, app.theme.active);
        assert!(
            buf.content()
                .iter()
                .any(|c| c.symbol() == "]" && c.bg == app.theme.active)
        );
        assert_eq!((4..24).filter(|&x| buf[(x, 1)].symbol() == "…").count(), 2);
        let draft = app.editor.as_mut().unwrap();
        draft.seek(prefix.len() + 1);
        for _ in 0..2 {
            draft.key(
                KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT),
                &mut String::new(),
            );
        }
        let (buf, cursor) = draw(&app);
        assert_eq!(buf[cursor].symbol(), "+");
        for glyph in ["👩‍💻", "é"] {
            assert!(
                buf.content()
                    .iter()
                    .any(|c| c.symbol() == glyph && c.bg == app.theme.selection)
            );
        }
        app.editor.as_mut().unwrap().seek(text.len());
        let (buf, cursor) = draw(&app);
        assert_eq!(buf[cursor].symbol(), " ");
        assert_eq!(buf[(4, 1)].symbol(), "…");
        assert!(cursor.x < 24);
    }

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
        assert_eq!(buf[(6, 1)].bg, app.theme.active);
        assert_eq!(buf[(7, 1)].fg, app.theme.add);
        assert_eq!(buf[(8, 1)].fg, app.theme.branch);
        assert_eq!(buf[(6, 2)].bg, app.theme.active);
        assert_eq!(buf[(7, 2)].bg, app.theme.error);
        assert_eq!(buf[(8, 2)].bg, app.theme.error);
    }
}
