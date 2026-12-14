mod banner;
mod bars;
mod bits;
mod editor;
mod files;
mod glow;
mod heatmap;
pub(crate) mod help;
mod keys;
mod output;
mod source;
mod trace;
pub use output::OutputView;

use ratatui::{
    Frame,
    layout::{Rect, Size},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Scene, State, View},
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
        let input = u16::from(app.reads_input || !app.interpreter.input().is_empty());
        let title = u16::from(normal && !app.focus);
        let header = u16::from(!app.focus || matches!(app.state, State::Error(_)));
        let footer = u16::from(!app.focus || app.rewind_notice.is_some());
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
    render_content(f, app);
    if !too_small(f.area().as_size()) {
        files::render(f, app);
    }
}

// Strip colors before the backend diffs the frame. Otherwise an empty SGR
// color change under NO_COLOR also resets bold, underline and reverse video.
pub fn monochrome(buf: &mut ratatui::buffer::Buffer) {
    for cell in &mut buf.content {
        // The active instruction and tape column use black ink even during pulses.
        if cell.fg == Color::Black || matches!(cell.bg, Color::Blue | Color::Red) {
            cell.modifier.insert(Modifier::REVERSED);
        }
        if cell.bg == Color::Red {
            cell.modifier.insert(Modifier::UNDERLINED);
        }
        cell.set_fg(Color::Reset).set_bg(Color::Reset);
    }
}

fn render_content(f: &mut Frame, app: &App) {
    let area = f.area();
    if too_small(area.as_size()) {
        f.render_widget(
            Paragraph::new(if app.editor.is_some() || app.dialog.is_some() {
                "resize to 24×8"
            } else {
                "q Quit  ·  need 24×8"
            }),
            area,
        );
        return;
    }
    f.buffer_mut().set_style(
        area,
        Style::new().bg(Color::Rgb(13, 19, 27)).fg(Color::White),
    );
    if let Some(selected) = app.startup {
        return files::startup(f, selected);
    }
    if let Some(draft) = &app.editor {
        return editor::render(f, app, draft);
    }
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
    let marker = if parts.header.is_empty() && app.dirty() {
        "* "
    } else {
        ""
    };
    let scroll = if app.output.following() { "" } else { " ↑" };
    band(
        f,
        parts.output_title,
        &format!("{marker}{label}{scroll}"),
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
        f.render_widget(hints(app, parts.output), parts.footer);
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

fn step_count(n: usize) -> String {
    if n == 1 {
        "1 step".into()
    } else {
        format!("{n} steps")
    }
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    if let State::Error(error) = app.state {
        f.render_widget(
            Line::from(format!(
                "{} ERROR {error}   {}/s",
                if app.dirty() { "*" } else { "" },
                app.speed.rate()
            ))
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
        format!("{status}   {}   {speed}/s ", step_count(steps))
    } else {
        format!("{status} {steps} {speed}/s ")
    };
    let right = if app.dirty() {
        format!("* {right}")
    } else {
        right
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
        let filename = if app.document.name.width() + 13 <= usize::from(left) {
            app.document.name.as_str()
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
    let label = " INPUT ";
    let mut spans = vec![Span::styled(label, MINT)];
    let width = usize::from(area.width) - label.width() - 1;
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
    f.render_widget(Line::from(spans), area);
}

fn hints(app: &App, output: Rect) -> Line<'static> {
    if let Some(reason) = app.rewind_notice {
        return Line::from(format!(" {reason}")).bg(PANEL).fg(MINT);
    }
    let width = output.width;
    let mut actions = Vec::new();
    if !app.output.following() {
        actions.push(("End", "Tail"));
    }
    let has_steps = app.interpreter.total_step_count() > 0;
    match app.state {
        State::Running => actions.push(("Space", "Pause")),
        State::Ready | State::Paused => actions.push(("Space", "Play")),
        State::Done if has_steps => actions.push(("Space", "Replay")),
        State::Error(_) => actions.push(("r", "Reset")),
        State::Done => actions.push(("e", "Edit")),
    }
    let error = matches!(app.state, State::Error(_));
    let can_step = !matches!(app.state, State::Done | State::Error(_));
    if width >= 40 || error {
        if has_steps || can_step {
            actions.push(("←", "Back"));
        }
        if can_step {
            actions.push(("→", "Step"));
        }
    }
    if width < 60 {
        let help = if error && width < 30 { "" } else { "Help" };
        let tail = [("?", help), ("q", "")];
        if !app.output.following() {
            if error && width < 30 {
                return keys::bar(width, &[("End", "Tail"), ("r", "Reset")], &[]);
            }
            return keys::bar(width, &actions, &tail);
        }
        actions.extend(tail);
        return keys::bar(width, &[], &actions);
    }

    actions.push(("↑↓", "Speed"));
    if width >= 80 && !error {
        actions.push(("r", "Reset"));
    }
    actions.push(("m", "View"));
    if width < 100 {
        if width >= 80 {
            actions.push(("f", "Focus"));
        }
        return keys::bar(width, &actions, &[("?", "Help")]);
    }
    if app.state != State::Done || has_steps {
        actions.push(("e", "Edit"));
    }
    actions.extend([
        ("i", "Input"),
        (
            "a",
            if app.motion.enabled() {
                "FX:on"
            } else {
                "FX:off"
            },
        ),
        ("f", "Focus"),
        ("v", "Value"),
    ]);
    if app.output.can_scroll(output.height) {
        actions.push(("PgUp/Dn", "Scroll"));
    }
    keys::bar(width, &actions, &[("?", "Help"), ("q", "Quit")])
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::program::Program;

    #[test]
    fn monochrome_preserves_the_instruction_tape_and_editor_selection() {
        use crate::app::editor::{Editor, Target};
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let program = Program::parse("++".into()).unwrap();
        let vm = crate::interpreter::Interpreter::new(program, b"", 1, false).unwrap();
        let mut app = App::new(vm, false);
        let draw = |app: &App| {
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| {
                    render(f, app);
                    monochrome(f.buffer_mut());
                })
                .unwrap();
            terminal.backend().buffer().clone()
        };
        let buf = draw(&app);
        assert!(
            buf.content()
                .iter()
                .all(|c| c.fg == Color::Reset && c.bg == Color::Reset)
        );
        assert!(buf[(4, 1)].modifier.contains(Modifier::REVERSED));
        assert!(!buf[(5, 1)].modifier.contains(Modifier::REVERSED));
        assert!(buf[(1, 23)].modifier.contains(Modifier::BOLD));
        assert!(!buf[(7, 23)].modifier.contains(Modifier::BOLD));
        let tape = Layout::new(Size::new(80, 24), &app).tape;
        assert!(
            buf[(40, tape.bottom() - 1)]
                .modifier
                .contains(Modifier::REVERSED)
        );

        let mut draft = Editor::new(Target::Source, "+]".into());
        draft.key(
            KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT),
            &mut String::new(),
        );
        app.editor = Some(draft);
        let buf = draw(&app);
        assert!(buf[(4, 1)].modifier.contains(Modifier::REVERSED));
        assert!(buf[(5, 1)].modifier.contains(Modifier::UNDERLINED));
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
