mod banner;
mod bars;
mod bits;
mod editor;
mod files;
mod glow;
mod header;
mod heatmap;
pub(crate) mod help;
mod keys;
mod output;
mod source;
mod tape;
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
    theme::ColorTheme,
    widget::memory::{Memory, TapeWindow, ascii},
};
use source::source_text;

pub fn too_small(size: Size) -> bool {
    size.width < 24 || size.height < 8
}

struct Layout {
    window: TapeWindow,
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
        let mut window = app.tape_window(width);
        if app.view == View::Tape {
            // Keep each address in the same column as the pointer changes rows.
            // Other views still use the sliding window tracked by the app.
            let ptr = app.interpreter.current_ptr();
            window.base = ptr - ptr % window.count;
        }
        let normal = width >= 60 && height >= 18;
        let debug = u16::from(app.debug && height >= 12);
        let input = u16::from(
            app.interpreter.program().reads_input() || !app.interpreter.input().is_empty(),
        );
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
            window,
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
    if app.monochrome {
        monochrome(f.buffer_mut(), &app.theme);
    }
}

// Strip colors before the backend diffs the frame. Otherwise an empty SGR
// color change under NO_COLOR also resets bold, underline and reverse video.
fn monochrome(buf: &mut ratatui::buffer::Buffer, theme: &ColorTheme) {
    for cell in &mut buf.content {
        // The active instruction and tape column use contrasting ink even during pulses.
        if cell.fg == theme.ink || cell.bg == theme.selection || cell.bg == theme.error {
            cell.modifier.insert(Modifier::REVERSED);
        }
        if cell.bg == theme.error {
            cell.modifier.insert(Modifier::UNDERLINED);
        }
        cell.set_fg(Color::Reset).set_bg(Color::Reset);
    }
}

fn render_content(f: &mut Frame, app: &App) {
    let theme = &app.theme;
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
    f.buffer_mut()
        .set_style(area, Style::new().bg(theme.background).fg(theme.text));
    if let Some(selected) = app.startup {
        if app.dialog.is_none() {
            files::startup(f, selected, theme);
        }
        return;
    }
    if let Some(draft) = &app.editor {
        return editor::render(f, app, draft);
    }
    if let Some(offset) = app.help_scroll {
        return help::render(f, app, offset);
    }
    let mut parts = Layout::new(area.as_size(), app);
    if !parts.header.is_empty() {
        header::render(f, parts.header, app);
    }
    f.render_widget(Paragraph::new(source_text(app, parts.source)), parts.source);
    let vm = &app.interpreter;
    let memory = Memory {
        theme,
        window: parts.window,
        bytes: vm.memory(),
        format: app.value_format,
        ptr: vm.current_ptr(),
    };
    match app.view {
        View::Trace => {
            band(
                f,
                theme,
                parts.trace_title,
                "TRACE",
                Line::from(vec![
                    "+".fg(theme.add),
                    " add  ".into(),
                    "-".fg(theme.subtract),
                    " sub  ".into(),
                    "↶".fg(theme.branch),
                    " loop  ".into(),
                    ".".fg(theme.io),
                    " out".into(),
                ]),
            );
            trace::render(f.buffer_mut(), parts.trace, memory.window, app);
        }
        View::Bits => {
            band(f, theme, parts.trace_title, "BITS", "MSB ↑  ↓ LSB");
            bits::render(f.buffer_mut(), parts.trace, memory.window, app);
        }
        View::Tape => {
            band(
                f,
                theme,
                parts.trace_title,
                "TAPE",
                format!("Cells per row  {}", memory.window.count),
            );
            memory.render_neighbors(f.buffer_mut(), parts.trace, &mut parts.tape);
        }
        View::Heatmap => heatmap::render(f, &parts, app),
        View::Bars => {
            band(f, theme, parts.trace_title, "BARS", "0 - 255");
            bars::render(f.buffer_mut(), parts.trace, memory.window, app);
        }
    }
    f.render_widget(memory, parts.tape);
    glow::tape(f.buffer_mut(), &parts, app);
    if app.view == View::Tape && !app.monochrome {
        tape::render(f.buffer_mut(), &parts, app);
    }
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
    let title = format!("{marker}{label}{scroll}");
    let mut count = format!("{} B", vm.output().len());
    let format = app.value_format.name();
    if parts.detail.is_empty()
        && title.width() + format.len() + count.len() + 6 <= usize::from(area.width)
    {
        count = format!("{format}  {count}");
    }
    let gap = title.width() as u16 + 2..area.width.saturating_sub(count.len() as u16 + 2);
    band(f, theme, parts.output_title, &title, count);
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
        f.render_widget(Line::from(text).fg(theme.output), row);
    }
    if vm.output().is_empty() && !app.focus {
        f.render_widget(
            Line::from(" Waiting for output…").fg(theme.muted),
            parts.output,
        );
    }
    glow::transfers(f.buffer_mut(), &parts, app, tail, gap);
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

fn band<'a>(
    f: &mut Frame,
    theme: &ColorTheme,
    area: Rect,
    label: &str,
    value: impl Into<Line<'a>>,
) {
    if area.height == 0 {
        return;
    }
    f.render_widget(
        Line::from(format!(" {label}")).style(Style::new().fg(theme.muted).bg(theme.panel).bold()),
        area,
    );
    let mut value = value.into();
    value.push_span(" ");
    f.render_widget(value.right_aligned(), area);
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

fn name_tail(name: &str, room: usize) -> String {
    if room == 0 {
        return String::new();
    }
    if name.width() <= room {
        return name.to_owned();
    }
    let mut start = name.len();
    let mut used = 1;
    for (index, glyph) in name.grapheme_indices(true).rev() {
        used += glyph.width();
        if used > room {
            break;
        }
        start = index;
    }
    format!("…{}", &name[start..])
}

fn render_detail(f: &mut Frame, area: Rect, app: &App) {
    if area.height == 0 {
        return;
    }
    let theme = &app.theme;
    let ptr = app.interpreter.current_ptr();
    let value = app.interpreter.memory()[ptr];
    let detail = format!(
        " {:5}  @{ptr:02}  0x{value:02X} · {value:3} · {}",
        app.value_format.name(),
        ascii(value)
    );
    f.render_widget(detail.as_str().fg(theme.muted), area);
    let rewind = app.motion.rewind();
    if let Some(event) = rewind
        .map(|(e, _)| e)
        .or_else(|| app.recent().next().copied())
    {
        let undo = rewind.is_some();
        let action = match event.change {
            Change::Move => {
                let from = if undo {
                    event.ptr_after
                } else {
                    event.ptr_before
                };
                format!("@{from:02} → @{ptr:02}")
            }
            Change::Write { before, after } => {
                let from = if undo { after } else { before };
                format!("{from:02X} → {value:02X}")
            }
            Change::Branch { taken, matching_pc } => match (taken, matching_pc < event.pc_before) {
                (true, true) => "↶ LOOP",
                (true, false) => "SKIP",
                (false, true) => "LOOP END",
                (false, false) => "LOOP IN",
            }
            .into(),
            Change::Input {
                after, consumed, ..
            } if undo => {
                let op = if consumed { "IN" } else { "EOF" };
                format!("{op} {after:02X} → {value:02X}")
            }
            Change::Input {
                consumed: false, ..
            } => "EOF → 00".into(),
            Change::Input { after, .. } => format!("IN {after:02X}"),
            Change::Output { .. } if undo => "OUT".into(),
            Change::Output { byte } => format!("OUT {}", ascii(byte)),
        };
        let action = if undo {
            format!("UNDO {action}")
        } else {
            action
        };
        if detail.width() + action.width() + 2 <= usize::from(area.width) {
            if let Some(number) = app.iteration() {
                let pass = format!("Loop {number}");
                let left = detail.width() + 3;
                let right = usize::from(area.width) - action.width() - 1;
                if left + pass.len() + 3 <= right {
                    f.buffer_mut()
                        .set_string(area.x + left as u16, area.y, pass, theme.branch);
                }
            }
            f.render_widget(
                Line::from(format!("{action} ").fg(theme.change(event.change)).bold())
                    .right_aligned(),
                area,
            );
        }
    }
}

fn render_input(f: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let label = " INPUT ";
    let mut spans = vec![Span::styled(label, theme.muted)];
    let width = usize::from(area.width) - label.width() - 1;
    let unread = app.interpreter.unread_input();
    let consumed = app.interpreter.input_pos();
    let prefix = format!("{consumed} read  ");
    let room = width.saturating_sub(prefix.width());
    spans.push(Span::styled(prefix, theme.muted));
    if let Some(byte) = unread.first() {
        spans.push(Span::styled(format!("{byte:02X} "), theme.io));
        spans.push(Span::raw(output::input_preview(
            unread,
            room.saturating_sub(3),
        )));
    } else {
        spans.push(Span::styled("EOF → 00", theme.io));
    }
    f.render_widget(Line::from(spans), area);
}

fn hints(app: &App, output: Rect) -> Line<'static> {
    let theme = &app.theme;
    if let Some(reason) = app.rewind_notice {
        return Line::from(format!(" {reason}"))
            .bg(theme.panel)
            .fg(theme.accent);
    }
    // Keep display order independent of which hints survive on narrow screens.
    let mut actions = Vec::new();
    if !app.output.following() {
        actions.push(("End", "Tail", 0));
    }
    let has_steps = app.interpreter.total_step_count() > 0;
    let empty = app.state == State::Done && !has_steps;
    let error = matches!(app.state, State::Error(_));
    if error {
        actions.push(("r", "Reset", 0));
    } else if empty {
        actions.push(("e", "Edit", 0));
    } else {
        actions.push(("Space", help::playback_label(app), 0));
    }
    if has_steps {
        actions.push(("h", "Back", 1));
    }
    if !matches!(app.state, State::Done | State::Error(_)) {
        actions.push(("l", "Step", 1));
    }
    actions.push(("j/k", "Speed", 2));
    if !error && has_steps {
        actions.push(("r", "Reset", 3));
    }
    actions.push(("m", "View", 2));
    if !empty {
        actions.push(("e", "Edit", 4));
    }
    actions.extend([("i", "Input", 4), ("f", "Focus", 3), ("v", "Value", 5)]);
    if app.output.can_scroll(output.height) {
        actions.push(("PgUp/Dn", "Scroll", 5));
    }
    actions.push(("q", "Quit", 0));
    keys::playback_bar(theme, output.width, actions)
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::{interpreter::Interpreter, program::Program};

    pub(super) fn example(source: &str, input: &[u8]) -> App {
        let program = Program::parse(source.into()).unwrap();
        App::new(Interpreter::new(program, input, 8, false).unwrap(), false)
    }

    pub(super) fn step(app: &mut App, rate: u64) {
        let event = app.interpreter.step().unwrap().unwrap();
        app.motion.start(event, false, rate);
    }

    #[test]
    fn monochrome_preserves_the_instruction_tape_and_editor_selection() {
        use crate::app::editor::{Editor, Target};
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        for (width, height) in [(24, 8), (40, 10), (60, 18), (80, 24), (120, 40)] {
            let program = Program::parse("++".into()).unwrap();
            let vm = Interpreter::new(program, b"", 1, false).unwrap();
            let mut app = App::new(vm, false);
            app.monochrome = true;
            let draw = |app: &App| {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal.draw(|f| render(f, app)).unwrap();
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
            assert!(buf[(1, height - 1)].modifier.contains(Modifier::BOLD));
            assert!(!buf[(7, height - 1)].modifier.contains(Modifier::BOLD));
            let tape = Layout::new(Size::new(width, height), &app).tape;
            assert!(
                buf[(width / 2, tape.bottom() - 1)]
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
            let divider = height - (height / 3).clamp(3, 8);
            assert!(buf[(1, divider + 1)].modifier.contains(Modifier::DIM));
        }
    }

    #[test]
    fn highlights_instruction_after_wide_character() {
        let program = Program::parse("説明\r\nあ+後".into()).unwrap();
        let vm = Interpreter::new(program, b"", 1, false).unwrap();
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
        assert_eq!(buffer[(6, 1)].bg, app.theme.active);
        assert_eq!(buffer[(7, 1)].symbol(), "後");
        assert_eq!(buffer[(7, 1)].fg, app.theme.comment);
    }
}
