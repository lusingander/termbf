mod source;

use ratatui::{
    Frame,
    layout::{Rect, Size},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, EditState, State},
    interpreter::Change,
    widget::memory::Memory,
};
use source::source_text;

const PANEL: Color = Color::Rgb(21, 34, 46);
const MINT: Color = Color::Rgb(81, 224, 197);
const MUTED: Color = Color::Rgb(146, 168, 189);

pub fn too_small(size: Size) -> bool {
    size.width < 24 || size.height < 8
}

struct Layout {
    source: Rect,
    tape_title: Rect,
    tape: Rect,
    detail: Rect,
    input: Rect,
    output_title: Rect,
    output: Rect,
    debug: Rect,
}

impl Layout {
    fn new(size: Size, app: &App) -> Self {
        let Size { width, height } = size;
        let normal = width >= 60 && height >= 18;
        let debug = u16::from(app.debug && height >= 12);
        let input = u16::from(
            app.reads_input
                || !app.input_input.value().is_empty()
                || app.edit_state != EditState::None,
        );
        let title = u16::from(normal);
        let tape = if normal && height >= 22 { 3 } else { 2 };
        let detail = u16::from(height >= 10 && width >= 36);
        // Header, output title and footer always occupy one row each.
        let body = height - 3 - title - tape - detail - input - debug;
        let source = if normal {
            (body / 2).min(12)
        } else {
            (body / 2).clamp(1, 3)
        };
        let mut y = 1;
        let mut rows = |n| {
            let area = Rect::new(0, y, width, n);
            y += n;
            area
        };
        Self {
            source: rows(source),
            tape_title: rows(title),
            tape: rows(tape),
            detail: rows(detail),
            input: rows(input),
            output_title: rows(1),
            output: rows(body - source),
            debug: rows(debug),
        }
    }
}

pub fn render(f: &mut Frame, app: &App) {
    let area = f.area();
    if too_small(area.as_size()) {
        f.render_widget(Paragraph::new("q quit  ·  need 24×8"), area);
        return;
    }
    let parts = Layout::new(area.as_size(), app);
    let header = Rect::new(0, 0, area.width, 1);
    let footer = Rect::new(0, area.height - 1, area.width, 1);
    render_header(f, header, app);
    f.render_widget(Paragraph::new(source_text(app, parts.source)), parts.source);
    let vm = &app.interpreter;
    let memory = Memory {
        window: app.tape_window(area.width),
        bytes: vm.memory(),
        ptr: vm.current_ptr(),
    };
    let range = memory.window;
    let last = range.base + range.count - 1;
    band(
        f,
        parts.tape_title,
        "TAPE",
        &format!("{:02}–{last:02}   {} cells", range.base, memory.bytes.len()),
    );
    f.render_widget(memory, parts.tape);
    render_detail(f, parts.detail, app);
    if parts.input.height > 0 {
        render_input(f, parts.input, app);
    }
    band(
        f,
        parts.output_title,
        "OUTPUT",
        &format!("{} B", vm.output().len()),
    );
    let text = byte_text(vm.output(), usize::from(area.width - 2), true);
    f.render_widget(Line::from(format!(" {text}")), parts.output);
    if parts.debug.height > 0 {
        f.render_widget(
            Line::from(format!(
                " next {:?}   ptr {}",
                vm.current_position(),
                vm.current_ptr()
            )),
            parts.debug,
        );
    }
    f.render_widget(
        Line::from(help(app, area.width)).style(Style::new().bg(PANEL).fg(MINT)),
        footer,
    );
}

fn band(f: &mut Frame, area: Rect, label: &str, value: &str) {
    if area.height == 0 {
        return;
    }
    f.render_widget(
        Line::from(format!(" {label}")).style(Style::new().fg(MUTED).bg(PANEL).bold()),
        area,
    );
    f.render_widget(
        Line::from(format!("{value} ")).right_aligned().fg(MUTED),
        area,
    );
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    let status = match app.state {
        State::Ready => "READY",
        State::Running => "RUNNING",
        State::Paused => "PAUSED",
        State::Done => "DONE",
        State::Error(error) => {
            f.render_widget(
                Line::from(format!(" ERROR {error}   {}/s", app.speed.rate()))
                    .red()
                    .bold(),
                area,
            );
            return;
        }
    };
    let steps = app.interpreter.total_step_count();
    let speed = app.speed.rate();
    let right = if area.width >= 40 {
        format!("{status}   {steps} steps   {speed}/s ")
    } else {
        format!("{status} {steps} {speed}/s ")
    };
    let left = area.width.saturating_sub(right.width() as u16);
    f.render_widget(
        Line::from(right)
            .right_aligned()
            .style(Style::new().bg(PANEL).fg(MINT).bold()),
        area,
    );
    if left >= 10 {
        f.render_widget(
            Line::from(vec![
                Span::styled(" ▟▛ ", MINT),
                Span::raw("termbf  ").bold(),
                Span::styled(&app.filename, MUTED),
            ]),
            Rect {
                width: left,
                ..area
            },
        );
    }
}

fn ascii(byte: u8) -> String {
    match byte {
        b' ' => "SP".into(),
        b'!'..=b'~' => char::from(byte).to_string(),
        _ => ".".into(),
    }
}

fn render_detail(f: &mut Frame, area: Rect, app: &App) {
    if area.height == 0 {
        return;
    }
    let ptr = app.interpreter.current_ptr();
    let value = app.interpreter.memory()[ptr];
    let detail = format!(" @{ptr:02}  0x{value:02X} · {value} · {}", ascii(value));
    f.render_widget(Line::from(detail.clone()).fg(MUTED), area);
    if let Some(event) = app.recent().next() {
        let action = match event.change {
            Change::Move => format!("@{:02} → @{ptr:02}", event.ptr_before),
            Change::Write { before, after } => format!("{before:02X} → {after:02X}"),
            Change::Branch { taken, matching_pc } => match (taken, matching_pc < event.pc_before) {
                (true, true) => "↶ LOOP",
                (true, false) => "SKIP",
                (false, true) => "LOOP END",
                (false, false) => "LOOP IN",
            }
            .into(),
            Change::Input {
                consumed: false, ..
            } => "EOF → 00".into(),
            Change::Input { after, .. } => format!("IN {after:02X}"),
            Change::Output { byte } => format!("OUT {}", ascii(byte)),
        };
        if detail.width() + action.width() + 2 <= usize::from(area.width) {
            f.render_widget(
                Line::from(format!("{action} "))
                    .right_aligned()
                    .yellow()
                    .bold(),
                area,
            );
        }
    }
}

fn render_input(f: &mut Frame, area: Rect, app: &App) {
    let editing = app.edit_state == EditState::EditInput;
    let label = match app.edit_state {
        EditState::EditInput => " EDIT  ",
        EditState::InputFocused => "›INPUT ",
        EditState::None => " INPUT ",
    };
    let mut spans = vec![Span::styled(label, MINT)];
    let width = usize::from(area.width) - label.width() - 1;
    if editing {
        let input = &app.input_input;
        let cursor = input.visual_cursor();
        let mut skipped = 0;
        let mut value = input.value();
        for glyph in value.graphemes(true) {
            if cursor.saturating_sub(skipped) < width {
                break;
            }
            skipped += glyph.width();
            value = &value[glyph.len()..];
        }
        f.set_cursor_position((
            area.x + (label.width() + cursor.saturating_sub(skipped)) as u16,
            area.y,
        ));
        spans.push(Span::raw(value));
    } else {
        let unread = app.interpreter.unread_input();
        let consumed = app.interpreter.input_pos();
        let prefix = format!("{consumed} read  ");
        let room = width.saturating_sub(prefix.width());
        spans.push(Span::styled(prefix, MUTED));
        if let Some(byte) = unread.first() {
            spans.push(Span::styled(format!("{byte:02X} "), Color::Yellow));
            spans.push(Span::raw(byte_text(unread, room.saturating_sub(3), false)));
        } else {
            spans.push(Span::styled("EOF → 00", Color::Yellow));
        }
    }
    f.render_widget(Line::from(spans), area);
}

fn help(app: &App, width: u16) -> String {
    if app.edit_state == EditState::EditInput {
        return " Esc apply   Ctrl+C quit".into();
    }
    let mut hints = match app.state {
        State::Running => vec!["Space pause", "→ step"],
        State::Ready | State::Paused => vec!["Space play", "→ step"],
        State::Done if app.interpreter.total_step_count() > 0 => vec!["Space replay"],
        State::Done | State::Error(_) => vec![],
    };
    hints.extend(["↑↓ speed", "r reset"]);
    if app.state == State::Ready {
        hints.push("i input");
    }
    let mut text = String::from(" ");
    for hint in hints {
        if text.width() + hint.width() + 8 <= usize::from(width) {
            text.push_str(hint);
            text.push_str("  ");
        }
    }
    text.push_str("q quit");
    text
}

// Keep escapes and graphemes whole when clipping the unread head or output tail.
fn byte_text(bytes: &[u8], width: usize, tail: bool) -> String {
    use std::fmt::Write;

    // Bound work per frame even for a long-running output loop.
    // Leave room for multi-scalar clusters such as joined emoji near the edge.
    let budget = width * 4 + 64;
    let bytes = if tail {
        &bytes[bytes.len().saturating_sub(budget)..]
    } else {
        &bytes[..bytes.len().min(budget)]
    };
    let mut text = String::new();
    let mut spans = Vec::new();
    for chunk in bytes.utf8_chunks() {
        for grapheme in chunk.valid().graphemes(true) {
            let start = text.len();
            let columns = if grapheme.chars().any(char::is_control) {
                for byte in grapheme.bytes() {
                    write!(text, "\\x{byte:02X}").unwrap();
                }
                text.len() - start
            } else {
                text.push_str(grapheme);
                grapheme.width()
            };
            spans.push((start, columns));
        }
        for byte in chunk.invalid() {
            spans.push((text.len(), 4));
            write!(text, "\\x{byte:02X}").unwrap();
        }
    }
    let mut remaining = width;
    if tail {
        let mut start = text.len();
        for (offset, columns) in spans.into_iter().rev() {
            if columns > remaining {
                break;
            }
            remaining -= columns;
            start = offset;
        }
        text.drain(..start);
    } else {
        for (offset, columns) in spans {
            if columns > remaining {
                text.truncate(offset);
                break;
            }
            remaining -= columns;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::program::Program;

    #[test]
    fn byte_views_keep_controls_and_incomplete_utf8_visible() {
        assert_eq!(byte_text(b"\x00\x1b\xff", 12, true), r"\x00\x1B\xFF");
        assert_eq!(byte_text(&[0xe3, 0x81], 8, true), r"\xE3\x81");
        assert_eq!(byte_text(&[0x81, 0x82], 8, false), r"\x81\x82");
        assert_eq!(byte_text("aあ".as_bytes(), 2, true), "あ");
        assert_eq!(byte_text("あb".as_bytes(), 2, false), "あ");
        assert_eq!(byte_text("ae\u{301}".as_bytes(), 1, true), "e\u{301}");
        assert_eq!(byte_text(b"abc", 0, true), "");
        for tail in [true, false] {
            assert_eq!(byte_text("👩‍💻".as_bytes(), 2, tail), "👩‍💻");
        }
    }

    #[test]
    fn highlights_instruction_after_wide_character() {
        let program = Program::parse("説明\r\nあ+後".into()).unwrap();
        let vm = crate::interpreter::Interpreter::new(program, b"", 1, false).unwrap();
        let app = App::new(vm, false);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(
                    Paragraph::new(source_text(&app, frame.area())),
                    frame.area(),
                )
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(6, 1)].symbol(), "+");
        assert_eq!(buffer[(6, 1)].bg, Color::Yellow);
        assert_eq!(buffer[(7, 1)].symbol(), "後");
        assert_eq!(buffer[(7, 1)].fg, Color::DarkGray);
    }
}
