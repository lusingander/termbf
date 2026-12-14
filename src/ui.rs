mod banner;
mod bars;
mod bits;
mod glow;
mod heatmap;
pub(crate) mod help;
mod output;
mod source;
mod trace;
pub use output::OutputView;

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
    app::{App, EditState, Scene, State, View},
    interpreter::Change,
    widget::memory::{Memory, ascii},
};
use source::source_text;

const PANEL: Color = Color::Rgb(21, 34, 46);
const MINT: Color = Color::Rgb(81, 224, 197);
const MUTED: Color = Color::Rgb(146, 168, 189);

pub fn too_small(size: Size) -> bool {
    size.width < 24 || size.height < 8
}

struct Layout {
    header: Rect,
    footer: Rect,
    source: Rect,
    trace_title: Rect,
    trace: Rect,
    tape: Rect,
    detail: Rect,
    input: Rect,
    output_title: Rect,
    banner: Rect,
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
        let title = u16::from(normal && !app.focus);
        let header = u16::from(!app.focus || matches!(app.state, State::Error(_)));
        let footer = u16::from(
            !app.focus || app.rewind_notice.is_some() || app.edit_state == EditState::EditInput,
        );
        let tape = if normal && height >= 30 { 3 } else { 2 };
        let detail = u16::from(height >= 10 && width >= 36);
        let body = height - header - footer - 1 - title - tape - detail - input - debug;
        let (source, output) = if normal {
            match height {
                30.. => (5, 4),
                22.. => (3, 2),
                _ => (2, 2),
            }
        } else {
            let source = (body / 2).clamp(1, 3);
            (source, (body - source).min(2))
        };
        let source = if app.focus { source.min(3) } else { source };
        let banner_height = if app.focus { 20 } else { 24 };
        let banner = if normal && height >= banner_height + input {
            4
        } else {
            0
        };
        let mut y = header;
        let mut rows = |n| {
            let area = Rect::new(0, y, width, n);
            y += n;
            area
        };
        Self {
            header: Rect::new(0, 0, width, header),
            footer: Rect::new(0, height - footer, width, footer),
            source: rows(source),
            trace_title: rows(title),
            trace: rows(body - source - output - banner),
            tape: rows(tape),
            detail: rows(detail),
            input: rows(input),
            output_title: rows(1),
            banner: rows(banner),
            output: rows(output),
            debug: rows(debug),
        }
    }
}

pub fn output_height(size: Size, app: &App) -> u16 {
    Layout::new(size, app).output.height
}

pub fn render(f: &mut Frame, app: &App) {
    let area = f.area();
    if too_small(area.as_size()) {
        f.render_widget(Paragraph::new("q quit  ·  need 24×8"), area);
        return;
    }
    f.buffer_mut().set_style(
        area,
        Style::new().bg(Color::Rgb(13, 19, 27)).fg(Color::White),
    );
    if let Some(offset) = app.help_scroll {
        return help::render(f, app, offset);
    }
    let mut parts = Layout::new(area.as_size(), app);
    if !parts.header.is_empty() {
        render_header(f, parts.header, app);
    }
    f.render_widget(Paragraph::new(source_text(app, parts.source)), parts.source);
    let vm = &app.interpreter;
    let memory = Memory {
        window: app.tape_window(area.width),
        bytes: vm.memory(),
        format: app.value_format,
        ptr: vm.current_ptr(),
    };
    match app.view {
        View::Trace => {
            band(f, parts.trace_title, "TRACE", "+ add  - sub  ↶ loop  . out");
            trace::render(f.buffer_mut(), parts.trace, memory.window, app);
        }
        View::Bits => {
            band(f, parts.trace_title, "BITS", "MSB ↑  ↓ LSB");
            bits::render(f.buffer_mut(), parts.trace, memory.window, app);
        }
        View::Tape => {
            band(
                f,
                parts.trace_title,
                "TAPE",
                &format!("Cells per row  {}", memory.window.count),
            );
            memory.render_neighbors(f.buffer_mut(), parts.trace, &mut parts.tape);
        }
        View::Heatmap => heatmap::render(f, &parts, app),
        View::Bars => {
            band(f, parts.trace_title, "BARS", "0 - 255");
            bars::render(f.buffer_mut(), parts.trace, memory.window, app);
        }
    }
    f.render_widget(memory, parts.tape);
    glow::tape(f.buffer_mut(), &parts, app);
    render_detail(f, parts.detail, app);
    if parts.input.height > 0 {
        render_input(f, parts.input, app);
    }
    let label = if parts.header.is_empty() {
        status(app.state)
    } else {
        "OUTPUT"
    };
    let scroll = if app.output.following() { "" } else { " ↑" };
    band(
        f,
        parts.output_title,
        &format!("{label}{scroll}"),
        &format!("{} B", vm.output().len()),
    );
    let glyph = banner::render(f.buffer_mut(), parts.banner, vm.output());
    let mut tail = None;
    for (row, text) in parts
        .output
        .rows()
        .zip(app.output.lines(vm.output(), parts.output.height))
    {
        if app.output.following() {
            let end = text.width().min(usize::from(row.width)) as u16;
            let width = text
                .graphemes(true)
                .next_back()
                .map_or(0, |g| g.width() as u16);
            tail = (end > 1 && width > 0).then(|| (end.saturating_sub(width), row.y));
        }
        f.render_widget(Line::from(text).fg(MINT), row);
    }
    glow::transfers(f.buffer_mut(), &parts, app, glyph, tail);
    glow::transition(f.buffer_mut(), &parts, app);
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
    if !parts.footer.is_empty() {
        f.render_widget(
            Line::from(hints(app, parts.output)).style(Style::new().bg(PANEL).fg(MINT)),
            parts.footer,
        );
    }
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

fn status(state: State) -> &'static str {
    match state {
        State::Ready => "READY",
        State::Running => "RUNNING",
        State::Paused => "PAUSED",
        State::Done => "DONE",
        State::Error(_) => "ERROR",
    }
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    if let State::Error(error) = app.state {
        f.render_widget(
            Line::from(format!(" ERROR {error}   {}/s", app.speed.rate()))
                .red()
                .bold(),
            area,
        );
        return;
    }
    let status = status(app.state);
    let steps = app.interpreter.total_step_count();
    let speed = app.speed.rate();
    let status_color = match app.motion.scene() {
        Some((Scene::Pause, t)) => glow::blend(glow::GOLD, MINT, t),
        _ => MINT,
    };
    let right = if area.width >= 40 {
        format!("{status}   {steps} steps   {speed}/s ")
    } else {
        format!("{status} {steps} {speed}/s ")
    };
    let left = area.width.saturating_sub(right.width() as u16);
    f.render_widget(
        Line::from(right)
            .right_aligned()
            .style(Style::new().bg(PANEL).fg(status_color).bold()),
        area,
    );
    if left >= 11 {
        if let Some((Scene::Intro, t)) = app.motion.scene()
            && t < 0.8
        {
            let reach = (left - 2).min(25);
            for (i, c) in "><+-.,[]".chars().enumerate() {
                let dx = (f32::from(reach) * (i + 1) as f32 / 8. * (1. - t / 0.8).powi(2)) as u16;
                f.buffer_mut()[(1 + dx, area.y)].set_char(c).set_fg(MINT);
            }
            return;
        }
        let filename = if app.filename.width() + 13 <= usize::from(left) {
            app.filename.as_str()
        } else {
            ""
        };
        f.render_widget(
            Line::from(vec![
                Span::styled(" ▟▛ ", MINT),
                Span::raw("termbf  ").bold(),
                Span::styled(filename, MUTED),
            ]),
            Rect {
                width: left,
                ..area
            },
        );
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
            spans.push(Span::raw(output::input_preview(
                unread,
                room.saturating_sub(3),
            )));
        } else {
            spans.push(Span::styled("EOF → 00", Color::Yellow));
        }
    }
    f.render_widget(Line::from(spans), area);
}

fn hints(app: &App, output: Rect) -> String {
    let width = output.width;
    if app.edit_state == EditState::EditInput {
        return " Esc apply   Ctrl+C quit".into();
    }
    if let Some(reason) = app.rewind_notice {
        return format!(" {reason}");
    }
    let mut hints = match app.state {
        State::Running => vec!["Space pause", "←→ step"],
        State::Ready | State::Paused => vec!["Space play", "←→ step"],
        State::Done if app.interpreter.total_step_count() > 0 => vec!["Space replay", "← back"],
        State::Error(_) if app.interpreter.total_step_count() > 0 => vec!["← back"],
        State::Done | State::Error(_) => vec![],
    };
    hints.extend(["↑↓ speed", "r reset"]);
    if app.state == State::Ready {
        hints.push("i input");
    }
    hints.push(if app.motion.enabled() {
        "a FX:on"
    } else {
        "a FX:off"
    });
    hints.extend(["m view", "v value", "f focus"]);
    if !app.output.following() {
        hints.insert(0, "End tail");
    }
    if app.output.can_scroll(output.height) {
        hints.push("PgUp/Dn");
    }
    let mut text = String::from(" ");
    for hint in hints {
        if text.width() + hint.width() + 16 <= usize::from(width) {
            text.push_str(hint);
            text.push_str("  ");
        }
    }
    text.push_str("? help  q quit");
    text
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::program::Program;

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
