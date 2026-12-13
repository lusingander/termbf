use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Padding, Paragraph, Wrap},
};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, EditState, SelectItem, Speed, State},
    widget::memory::Memory,
};

const APP_COLOR: Color = Color::Yellow;
const DEFAULT_COLOR: Color = Color::Reset;
const DISABLED_COLOR: Color = Color::DarkGray;

pub fn render(f: &mut Frame, app: &App) {
    use Constraint::*;
    let debug_area_length = if app.debug { 1 } else { 0 };
    let constraints = vec![
        Length(1),
        Min(0),
        Length(3),
        Length(2),
        Length(debug_area_length),
    ];
    let chunks = Layout::vertical(constraints).split(f.area());

    if let Some(error) = &app.error {
        f.render_widget(
            Paragraph::new(format!("ERROR {error}")).style(Style::new().fg(Color::Red)),
            chunks[0],
        );
    } else {
        render_header(f, chunks[0]);
    }
    render_outputs(f, chunks[1], app);
    render_controls(f, chunks[2], app);
    render_help(f, chunks[3], app);
    render_debug_info(f, chunks[4], app);
}

fn render_header(f: &mut Frame, area: Rect) {
    let header = build_header("termbf");
    f.render_widget(header, area);
}

fn render_outputs(f: &mut Frame, area: Rect, app: &App) {
    use Constraint::*;
    let constraints = vec![Min(3), Length(3), Length(3), Length(3)];
    let chunks = Layout::vertical(constraints).split(area);

    let source = source_text(app);
    let source_area = build_textarea(app, "Source", source, SelectItem::Source);
    f.render_widget(source_area, chunks[0]);

    render_input(f, app, chunks[1]);

    let mem = app.interpreter.memory();
    let memory = build_memory(app, mem, SelectItem::Memory);
    f.render_widget(memory, chunks[2]);

    let bytes = app.interpreter.output();
    let label = format!("Output ({} B)", bytes.len());
    let output = byte_text(bytes, content_width(chunks[3]), true);
    let output_area = build_textarea(app, &label, output, SelectItem::Output);
    f.render_widget(output_area, chunks[3]);
}

fn render_controls(f: &mut Frame, area: Rect, app: &App) {
    use Constraint::*;
    let (reset_area, start_area, pause_area, step_area, speed_area) = match app.state {
        State::Default => {
            let constraints = vec![Min(0), Length(9), Length(8), Length(18), Min(0)];
            let cs = Layout::horizontal(constraints).split(area);
            (None, Some(cs[1]), None, Some(cs[2]), Some(cs[3]))
        }
        State::Stop => {
            let constraints = vec![Min(0), Length(9), Min(0)];
            let cs = Layout::horizontal(constraints).split(area);
            (Some(cs[1]), None, None, None, None)
        }
        State::Play => {
            let constraints = vec![Min(0), Length(9), Length(9), Length(8), Length(18), Min(0)];
            let cs = Layout::horizontal(constraints).split(area);
            (Some(cs[1]), Some(cs[2]), None, Some(cs[3]), Some(cs[4]))
        }
        State::AutoPlay => {
            let constraints = vec![Min(0), Length(9), Length(9), Length(8), Length(18), Min(0)];
            let cs = Layout::horizontal(constraints).split(area);
            (Some(cs[1]), None, Some(cs[2]), Some(cs[3]), Some(cs[4]))
        }
    };

    if let Some(area) = reset_area {
        let reset_button = build_button(app, "Reset", SelectItem::Reset);
        f.render_widget(reset_button, area);
    }

    if let Some(area) = start_area {
        let start_button = build_button(app, "Start", SelectItem::Start);
        f.render_widget(start_button, area);
    }

    if let Some(area) = pause_area {
        let pause_button = build_button(app, "Pause", SelectItem::Pause);
        f.render_widget(pause_button, area);
    }

    if let Some(area) = step_area {
        let step_button = build_button(app, "Step", SelectItem::Step);
        f.render_widget(step_button, area);
    }

    if let Some(area) = speed_area {
        let speed_select = build_speed_select(app, SelectItem::Speed);
        f.render_widget(speed_select, area);
    }
}

fn render_help(f: &mut Frame, area: Rect, app: &App) {
    let help = build_help(app);
    f.render_widget(help, area);
}

fn render_debug_info(f: &mut Frame, area: Rect, app: &App) {
    if app.debug {
        let debug_info = build_debug_info(app);
        f.render_widget(debug_info, area);
    }
}

fn source_text(app: &App) -> Text<'_> {
    let base_style = if app.selected == SelectItem::Source {
        Style::default().fg(DEFAULT_COLOR)
    } else {
        Style::default().fg(DISABLED_COLOR)
    };
    let program = app.interpreter.program();
    let current = app
        .interpreter
        .current_position()
        .filter(|_| app.state != State::Default);
    let cur_style = Style::default().fg(APP_COLOR).add_modifier(Modifier::BOLD);
    let lines: Vec<Line> = program
        .lines()
        .enumerate()
        .skip(app.source_scroll_offset)
        .map(|(i, (start, line))| {
            let Some(pos) = current.filter(|pos| pos.line == i) else {
                return Line::styled(line, base_style);
            };
            let bytes = pos.bytes();
            let range = bytes.start - start..bytes.end - start;
            Line::from(vec![
                Span::styled(&line[..range.start], base_style),
                Span::styled(&line[range.clone()], cur_style),
                Span::styled(&line[range.end..], base_style),
            ])
        })
        .collect();
    Text::from(lines)
}

fn content_width(area: Rect) -> usize {
    usize::from(area.width.saturating_sub(4)) // Border and padding.
}

fn render_input(f: &mut Frame, app: &App, area: Rect) {
    let width = content_width(area);
    let editing = app.edit_state == EditState::EditInput;
    let bytes = if editing {
        app.input_input.value().as_bytes()
    } else {
        app.interpreter.unread_input()
    };
    let label = format!("Input ({} B)", bytes.len());
    let text = if editing && width > 0 {
        let scroll = app.input_input.visual_scroll(width - 1);
        let cursor = app.input_input.visual_cursor().saturating_sub(scroll);
        if area.height >= 3 {
            f.set_cursor_position((area.x + 2 + cursor.min(width - 1) as u16, area.y + 1));
        }
        let mut value = app.input_input.value();
        let mut skipped = 0;
        for grapheme in value.graphemes(true) {
            if skipped >= scroll {
                break;
            }
            skipped += grapheme.width();
            value = &value[grapheme.len()..];
        }
        value.to_owned()
    } else {
        byte_text(bytes, width, false)
    };
    f.render_widget(build_textarea(app, &label, text, SelectItem::Input), area);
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

fn build_header(label: &str) -> Paragraph<'_> {
    Paragraph::new(label).centered().block(
        Block::default()
            .borders(Borders::NONE)
            .style(Style::default().fg(APP_COLOR).add_modifier(Modifier::BOLD)),
    )
}

fn build_textarea<'a, T>(
    app: &'a App,
    label: &'a str,
    content: T,
    item: SelectItem,
) -> Paragraph<'a>
where
    T: Into<Text<'a>>,
{
    Paragraph::new(content)
        .style(get_style_base(app, item, DEFAULT_COLOR, DISABLED_COLOR))
        .wrap(Wrap { trim: false })
        .block(
            Block::bordered()
                .title(label)
                .padding(Padding::horizontal(1))
                .style(get_style_base(app, item, APP_COLOR, DEFAULT_COLOR)),
        )
}

fn build_memory<'a>(app: &'a App, mem: &'a [u8], item: SelectItem) -> Memory<'a> {
    let cur_ptr = app.interpreter.current_ptr();
    let label = format!("Memory @{cur_ptr} ({} cells)", mem.len());
    Memory::new(mem, cur_ptr)
        .style(get_style_base(app, item, DEFAULT_COLOR, DISABLED_COLOR))
        .ptr_style(
            Style::default()
                .fg(APP_COLOR)
                .add_modifier(Modifier::UNDERLINED),
        )
        .block(
            Block::bordered()
                .title(label)
                .padding(Padding::horizontal(1))
                .style(get_style_base(app, item, APP_COLOR, DEFAULT_COLOR)),
        )
}

fn build_button<'a>(app: &'a App, label: &'a str, item: SelectItem) -> Paragraph<'a> {
    Paragraph::new(label)
        .style(get_style_base(app, item, APP_COLOR, DEFAULT_COLOR))
        .block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .padding(Padding::horizontal(1))
                .style(get_style_base(app, item, APP_COLOR, DEFAULT_COLOR)),
        )
}

fn build_speed_select(app: &App, item: SelectItem) -> Paragraph<'_> {
    let label = {
        let s = app.speed.read().unwrap();
        match *s {
            Speed::VerySlow => "Speed: Very Slow",
            Speed::Slow => "Speed: Slow",
            Speed::Normal => "Speed: Normal",
            Speed::Fast => "Speed: Fast",
            Speed::VeryFast => "Speed: Very Fast",
        }
    };
    Paragraph::new(label)
        .style(get_style_base(app, item, APP_COLOR, DEFAULT_COLOR))
        .block(
            Block::default()
                .borders(Borders::NONE)
                .padding(Padding::symmetric(1, 1))
                .style(get_style_base(app, item, APP_COLOR, DEFAULT_COLOR)),
        )
}

fn get_style_base(
    app: &App,
    item: SelectItem,
    selected_color: Color,
    not_selected_color: Color,
) -> Style {
    match app.state {
        State::Default | State::Stop => {
            if app.selected == item {
                Style::default().fg(selected_color)
            } else {
                Style::default().fg(not_selected_color)
            }
        }
        State::Play | State::AutoPlay => {
            if app.selected == item {
                Style::default().fg(selected_color)
            } else {
                Style::default().fg(not_selected_color)
            }
        }
    }
}

fn build_help(app: &App) -> Paragraph<'_> {
    let help = help_msg_str(app);
    Paragraph::new(help)
        .style(Style::default().fg(DISABLED_COLOR))
        .block(
            Block::default()
                .borders(Borders::TOP)
                .padding(Padding::horizontal(1)),
        )
}

fn help_msg_str(app: &App) -> String {
    let mut helps = vec!["<Esc> quit app", "<C-n/C-p> next/prev"];

    match app.selected {
        SelectItem::Source => {
            helps.push("<j/k> scroll");
        }
        SelectItem::Input => {
            if app.edit_state == EditState::EditInput {
                helps.clear();
                helps.push("<Esc> exit editing");
            } else if app.state == State::Default {
                helps.push("<e> enter editing");
            }
        }
        SelectItem::Memory => {}
        SelectItem::Output => {}
        SelectItem::Reset => {
            if let State::Stop | State::Play | State::AutoPlay = app.state {
                helps.push("<Enter> reset");
            }
        }
        SelectItem::Start => {
            if let State::Default | State::Play = app.state {
                helps.push("<Enter> start");
            }
        }
        SelectItem::Pause => {
            if let State::AutoPlay = app.state {
                helps.push("<Enter> pause");
            }
        }
        SelectItem::Step => {
            if let State::Default | State::Play | State::AutoPlay = app.state {
                helps.push("<Enter> step");
            }
        }
        SelectItem::Speed => {
            helps.push("<j/k> select");
        }
    };

    match app.state {
        State::Default | State::Play if app.edit_state == EditState::None => {
            helps.push("<Space> start");
        }
        State::AutoPlay => {
            helps.push("<Space> pause");
        }
        _ => {}
    }

    helps.join(", ")
}

fn build_debug_info(app: &App) -> Paragraph<'_> {
    let i = &app.interpreter;
    let debug = format!(
        "pos = {:?}, ptr = {:?}, total_step = {:?}, state = {:?}",
        i.current_position(),
        i.current_ptr(),
        i.total_step_count(),
        app.state,
    );
    Paragraph::new(debug)
        .style(Style::default().fg(DISABLED_COLOR))
        .block(Block::default().padding(Padding::horizontal(1)))
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use std::sync::{Arc, RwLock};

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
        let program = Program::parse("+\r\nあ+後".into()).unwrap();
        let vm = crate::interpreter::Interpreter::new(program, b"", 1, false).unwrap();
        let mut app = App::new(vm, Arc::new(RwLock::new(Speed::Normal)), false);
        app.interpreter.step().unwrap();
        app.state = State::Play;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| frame.render_widget(Paragraph::new(source_text(&app)), frame.area()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(2, 1)].symbol(), "+");
        assert_eq!(buffer[(2, 1)].fg, APP_COLOR);
        assert_eq!(buffer[(3, 1)].symbol(), "後");
        assert_eq!(buffer[(3, 1)].fg, DEFAULT_COLOR);
    }
}
