mod event_loop;
mod files;

use super::*;

use crate::{interpreter::DEFAULT_CELLS, program::Program};
use ratatui::backend::TestBackend;

fn playback_frame(app: &App) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| ui::render(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ui::render(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

fn test_app(source: &str) -> App {
    let program = Program::parse(source.into()).unwrap();
    let vm = Interpreter::new(program, b"", 1, false).unwrap();
    App::new(vm, false)
}

fn press(app: &mut App, key: KeyCode) {
    app.handle_key_event(KeyEvent::from(key));
}

fn header(app: &App, width: u16) -> String {
    screen(app, width, 8).chars().take(width.into()).collect()
}

#[test]
fn header_columns_survive_speed_state_and_digit_changes() {
    for width in [24, 40, 60, 80, 120] {
        let mut app = test_app("++++++++++");
        let ready = header(&app, width);
        let state = ready.find("READY").unwrap();
        let count = ready.find('0').unwrap();
        let rate = ready.find("/s").unwrap();
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(header(&app, width).find("RUNNING"), Some(state));
        for step in 1..=10 {
            press(&mut app, KeyCode::Right);
            press(&mut app, if step < 5 { KeyCode::Down } else { KeyCode::Up });
            let line = header(&app, width);
            assert_eq!(
                line.find(if step == 10 { "DONE" } else { "PAUSED" }),
                Some(state)
            );
            assert_eq!(line.find("/s"), Some(rate));
            assert!(line[..=count].ends_with(&step.to_string()), "{line}");
            if width >= 40 {
                assert_eq!(
                    &line[count + 1..count + 7],
                    if step == 1 { " step " } else { " steps" }
                );
            }
        }
    }
}

#[test]
fn long_names_keep_the_suffix_and_dirty_marker() {
    let mut app = test_app("+");
    app.document.name = format!("{}example.bf", "あ👩‍💻é".repeat(12));
    app.document.saved.clear();
    let line = header(&app, 60);
    assert!(line.contains("termbf  …"));
    assert!(line.contains("example.bf*"));
    assert!(header(&app, 24).contains("* READY"));
}

fn footer(app: &App, width: u16, height: u16) -> String {
    screen(app, width, height)
        .chars()
        .skip(usize::from(height - 1) * usize::from(width))
        .collect()
}

#[test]
fn playback_shortcuts_follow_width_and_state() {
    let mut app = test_app("+");
    for (w, h, expected) in [
        (24, 8, "Space Play ? Help"),
        (40, 10, "Space Play l Step q Quit ? Help"),
        (60, 18, "Space Play l Step j/k Speed m View q Quit ? Help"),
        (
            80,
            24,
            "Space Play l Step j/k Speed m View e Edit f Focus q Quit ? Help",
        ),
        (
            100,
            24,
            "Space Play l Step j/k Speed m View e Edit i Input f Focus v Value q Quit ? Help",
        ),
    ] {
        assert_eq!(
            footer(&app, w, h)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            expected
        );
    }
    press(&mut app, KeyCode::Char(' '));
    assert!(footer(&app, 24, 8).contains("Space Pause"));
    press(&mut app, KeyCode::Right);
    assert!(footer(&app, 24, 8).contains("Space Replay"));
    let mut app = test_app(&".".repeat(20));
    app.resize(Size::new(24, 8));
    for _ in 0..20 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::PageUp);
    assert!(footer(&app, 24, 8).contains("End Tail"));
    press(&mut app, KeyCode::End);
    assert!(footer(&app, 24, 8).contains("Space Replay"));
}

#[test]
fn right_pauses_and_steps_once_then_space_replays_from_done() {
    let mut app = test_app("+.");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.state, State::Paused);
    assert_eq!(app.interpreter.total_step_count(), 1);
    assert!(header(&app, 80).contains("1 step "));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.state, State::Done);
    assert_eq!(app.interpreter.output(), &[1]);
    assert!(header(&app, 80).contains("2 steps "));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.history.recent().count(), 2);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.state, State::Running);
    assert!(app.interpreter.output().is_empty());
    assert_eq!(app.history.recent().count(), 0);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.state, State::Paused);
    assert!(!app.quit);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.state, State::Ready);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);
}

#[test]
fn empty_program_stays_done() {
    let mut app = test_app("コメント");
    assert_eq!(app.state, State::Done);
    for key in [KeyCode::Char(' '), KeyCode::Right, KeyCode::Char('r')] {
        press(&mut app, key);
        assert_eq!(app.state, State::Done);
        assert_eq!(app.interpreter.total_step_count(), 0);
    }
}

#[test]
fn editing_does_not_trigger_playback_shortcuts() {
    let mut app = test_app(",.");
    for key in [
        KeyCode::Char('i'),
        KeyCode::Char('q'),
        KeyCode::Char(' '),
        KeyCode::Char('r'),
        KeyCode::Left,
        KeyCode::Char('x'),
        KeyCode::Right,
        KeyCode::Esc,
        KeyCode::Char('a'),
    ] {
        press(&mut app, key);
    }
    assert_eq!(app.interpreter.unread_input(), b"q xr");
    assert_eq!(app.state, State::Ready);
    assert!(!app.quit);
}

#[test]
fn history_stops_at_the_boundary_and_only_replays_removed_steps() {
    let mut app = test_app("+++.");
    app.history = History::new(2);
    for _ in 0..4 {
        app.advance(State::Paused);
    }
    assert_eq!(app.state, State::Done);
    app.advance(State::Paused);
    let output = app.step_back().unwrap();
    assert!(app.interpreter.output().is_empty());
    assert_eq!(app.state, State::Paused);
    let write = app.step_back().unwrap();
    assert_eq!(app.step_back(), Err("History limit reached"));
    assert_eq!(app.interpreter.total_step_count(), 2);
    assert_eq!(app.interpreter.memory(), &[2]);
    assert_eq!(app.history.recent().count(), 2);
    for event in [write, output] {
        app.advance(State::Paused);
        assert_eq!(app.history.recent().next(), Some(&event));
    }
    assert_eq!(app.history.recent().count(), 4);
    assert_eq!(app.interpreter.output(), &[3]);
    app.handle_key_event(KeyEvent::from(KeyCode::Enter));
    assert_eq!(app.step_back(), Err("At start of program"));
    assert_eq!(app.history.recent().next(), None);
}

#[test]
fn undo_after_an_error_only_reverts_the_last_success() {
    let mut app = test_app("+>");
    app.advance(State::Running);
    app.advance(State::Running);
    assert!(matches!(app.state, State::Error(_)));
    assert_eq!(app.history.recent().count(), 1);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.history.recent().count(), 0);
    assert_eq!(app.state, State::Ready);
    assert_eq!(app.interpreter.memory(), &[0]);
    assert_eq!(app.step_back(), Err("At start of program"));

    let mut app = test_app("<");
    app.advance(State::Paused);
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 24, 8).contains("At start of program"));
    assert!(matches!(app.state, State::Error(_)));
}

#[test]
fn default_history_keeps_ten_thousand_undos_and_recent_events() {
    let mut app = test_app("+[]");
    for _ in 0..10_100 {
        app.advance(State::Running);
    }
    for _ in 0..10_000 {
        press(&mut app, KeyCode::Left);
    }
    assert_eq!(app.state, State::Paused);
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 24, 8).contains("History limit reached"));
    assert_eq!(app.interpreter.total_step_count(), 100);
    assert_eq!(app.history.recent().count(), 64);
    assert_eq!(app.interpreter.memory(), &[1]);
}

#[test]
fn first_output_disappears_and_returns_once_on_replay() {
    let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
    let vm = Interpreter::new(program, b"", 8, false).unwrap();
    let mut app = App::new(vm, false);
    for _ in 0..714 {
        app.advance(State::Paused);
    }
    let recent = app.history.recent().copied().collect::<Vec<_>>();
    let before = screen(&app, 80, 24);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.interpreter.output(), b"t");
    let event = *app.recent().next().unwrap();
    press(&mut app, KeyCode::Left);
    assert_eq!(app.interpreter.total_step_count(), 714);
    assert_eq!(app.interpreter.current_ptr(), 6);
    assert!(app.interpreter.output().is_empty());
    assert!(app.history.recent().eq(&recent));
    let differences = |app: &App| {
        before
            .chars()
            .zip(screen(app, 80, 24).chars())
            .enumerate()
            .filter(|(i, (a, b))| i / 80 != 15 && a != b)
            .collect::<Vec<_>>()
    };
    assert!(screen(&app, 80, 24).contains("UNDO OUT"));
    // Outside the action line only the title may still show the removed letter.
    assert_eq!(differences(&app), [(16 * 80 + 10, (' ', 't'))]);
    app.motion.elapse(Duration::from_millis(100));
    let target = app.tape_window(80).center(6).unwrap() as usize;
    let col = 10 + (target - 10) * 3 / 4;
    assert_eq!(differences(&app), [(16 * 80 + col, (' ', 't'))]);
    app.motion.elapse(Duration::from_millis(100));
    assert!(!app.motion.active());
    assert_eq!(screen(&app, 80, 24), before);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.history.recent().next(), Some(&event));
    assert_eq!(app.interpreter.output(), b"t");
}

#[test]
fn bundled_demo_matches_the_recording_at_loop_and_output_boundaries() {
    let empty = Program::parse(String::new()).unwrap();
    let mut app = App::new(Interpreter::new(empty, b"", 8, false).unwrap(), false);
    app.startup = Some(0);
    press(&mut app, KeyCode::Char('1'));
    let exit = [0, 0x1e, 0x2d, 0x3c, 0x5a, 0x69, 0x78, 0];
    let first = [0, 0x1e, 0x2d, 0x3c, 0x5a, 0x69, 0x74, 0];
    let word = [0, 0x1e, 0x2d, 0x3c, 0x5a, 0x66, 0x6d, 0];
    for (steps, line, col, ptr, memory, bytes) in [
        (575, 2, 4, 1, [3, 0x1a, 0x24, 0x30, 0x48, 0x54, 0x60, 0], 0),
        (579, 2, 8, 2, [3, 0x1a, 0x27, 0x30, 0x48, 0x54, 0x60, 0], 0),
        (616, 2, 45, 0, [2, 0x1a, 0x27, 0x34, 0x4e, 0x5b, 0x68, 0], 0),
        (704, 2, 45, 0, exit, 0),
        (714, 4, 10, 6, first, 0),
        (715, 4, 11, 6, first, 1),
        (741, 4, 37, 5, word, 6),
        (742, 4, 38, 4, word, 6),
        (
            959,
            7,
            82,
            6,
            [0, 0x20, 0x2a, 0x42, 0x54, 0x65, 0x72, 0],
            38,
        ),
    ] {
        for _ in app.interpreter.total_step_count()..steps {
            press(&mut app, KeyCode::Right);
        }
        let vm = &app.interpreter;
        let last = app.recent().next().unwrap();
        let pos = vm.program().instructions[last.pc_before].position;
        assert_eq!((pos.line + 1, pos.column + 1), (line, col), "step {steps}");
        assert_eq!(vm.current_ptr(), ptr, "step {steps}");
        assert_eq!(vm.memory(), memory, "step {steps}");
        assert_eq!(
            vm.output(),
            &b"termbf - Terminal Brainf*ck visualizer"[..bytes]
        );
    }
    assert_eq!(app.state, State::Done);
}

#[test]
fn sample_displays_current_address_and_output_byte_count() {
    let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
    let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
    let mut app = App::new(vm, false);
    for (step, ptr, output) in [
        (715, 6, "t"),
        (741, 5, "termbf"),
        (959, 6, "termbf - Terminal Brainf*ck visualizer"),
    ] {
        for _ in app.interpreter.total_step_count()..step {
            app.advance(State::Paused);
        }
        for (width, height) in [(80, 24), (120, 40)] {
            let view = screen(&app, width, height);
            assert_eq!(app.interpreter.current_ptr(), ptr);
            assert!(view.contains(&format!("@{ptr:02}  0x")));
            assert!(view.contains("OUTPUT"));
            assert!(view.contains(&format!("{} B", output.len())));
            assert!(view.contains(&format!(" {output} ")));
        }
    }
    assert_eq!(app.state, State::Done);
}

#[test]
fn edited_utf8_input_survives_reset_and_replay() {
    let program = Program::parse(",.,.,.".into()).unwrap();
    let vm = Interpreter::new(program, b"", 1, true).unwrap();
    let mut app = App::new(vm, false);
    for key in [
        KeyCode::Char('i'),
        KeyCode::Char('あ'),
        KeyCode::Esc,
        KeyCode::Char('a'),
    ] {
        app.handle_key_event(KeyEvent::from(key));
    }
    for _ in 0..2 {
        app.handle_key_event(KeyEvent::from(KeyCode::Char(' ')));
        app.advance(State::Running);
        app.advance(State::Running);
        let view = screen(&app, 80, 24);
        assert!(view.contains(r"\x81\x82"));
        assert!(view.contains(r"\xE3"));
        for _ in 0..4 {
            app.advance(State::Running);
        }
        assert_eq!(app.interpreter.output(), "あ".as_bytes());
        assert_eq!(app.history.recent().count(), 6);
        app.step_back().unwrap();
        assert_eq!(app.interpreter.output(), &[0xe3, 0x81]);
        app.step_back().unwrap();
        assert_eq!(app.interpreter.unread_input(), &[0x82]);
        app.advance(State::Paused);
        app.advance(State::Paused);
        assert_eq!(app.interpreter.output(), "あ".as_bytes());
        assert_eq!(app.state, State::Done);
        app.handle_key_event(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.history.recent().next(), None);
        assert_eq!(app.interpreter.unread_input(), "あ".as_bytes());
        assert!(app.interpreter.output().is_empty());
    }
}

#[test]
fn compact_errors_keep_the_position_cause_and_recovery_keys() {
    for (source, expected) in [
        ("<", "ERROR 1:1  Left bound"),
        ("+>", "ERROR 1:2  Right bound"),
        ("           >", "! 1:12 Right bound"),
    ] {
        let mut app = test_app(source);
        for _ in 0..2 {
            press(&mut app, KeyCode::Right);
        }
        assert_eq!(header(&app, 24).trim(), expected);
        let keys = footer(&app, 24, 8);
        assert!(keys.contains("r Reset"));
        assert!(keys.ends_with("  ? Help "));
        assert_eq!(footer(&app, 40, 8).contains("h Back"), source == "+>");
        assert!(!keys.contains("Space"));
        press(&mut app, KeyCode::Char('r'));
        assert!(header(&app, 24).contains("READY"));
    }
    let mut app = test_app("<");
    app.document.saved.clear();
    press(&mut app, KeyCode::Right);
    assert!(header(&app, 24).contains("*ERROR 1:1  Left bound"));
    assert_eq!(header(&app, 34).trim(), "*ERROR 1:1: past left end of tape");
}

#[test]
fn manual_and_auto_errors_stop_at_the_same_instruction_until_reset() {
    for auto in [false, true] {
        let program = Program::parse("+\nあ>".into()).unwrap();
        let vm = Interpreter::new(program, b"", 1, false).unwrap();
        let mut app = App::new(vm, false);
        let enter = KeyEvent::from(KeyCode::Enter);
        if auto {
            app.handle_key_event(KeyEvent::from(KeyCode::Char(' ')));
            app.advance(State::Running);
            app.advance(State::Running);
        } else {
            press(&mut app, KeyCode::Right);
            press(&mut app, KeyCode::Right);
        }
        assert!(matches!(app.state, State::Error(_)));
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Up);
        assert_eq!(app.interpreter.total_step_count(), 1);
        assert_eq!(app.interpreter.memory(), &[1]);
        assert!(screen(&app, 80, 24).contains("ERROR 2:2: past right end of tape   48/s"));
        app.handle_key_event(enter);
        assert_eq!(app.state, State::Ready);
        assert_eq!(app.interpreter.memory(), &[0]);
        assert_eq!(app.interpreter.total_step_count(), 0);
    }
}

#[test]
fn follows_executed_instructions_and_prioritizes_the_error_on_long_lines() {
    let source = format!(
        "{}{}+>{}",
        "説明\n".repeat(80),
        "あ\te\u{301}👩‍💻".repeat(100),
        "文".repeat(100)
    );
    for (width, height) in [(80, 24), (120, 40)] {
        let mut app = test_app(&source);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        for (symbol, color) in [
            ("+", app.theme.active),
            ("+", app.theme.active),
            (">", app.theme.error),
        ] {
            terminal.draw(|frame| ui::render(frame, &app)).unwrap();
            let cells = terminal.backend().buffer().content();
            let row = cells
                .chunks(usize::from(width))
                .find(|row| row.iter().any(|c| c.symbol() == symbol && c.bg == color))
                .expect("highlighted instruction");
            assert_eq!(row.iter().filter(|c| c.symbol() == "…").count(), 2);
            press(&mut app, KeyCode::Right);
        }
    }
}

#[test]
fn paging_pins_old_output_until_end_or_reset() {
    let mut app = test_app(&",.".repeat(20));
    app.interpreter.set_input(b"1\n2\n3\n4\n5\n6\n7\n8\n9\n");
    app.resize(Size::new(40, 10));
    for _ in 0..24 {
        press(&mut app, KeyCode::Right);
    }
    let rows = |app: &App| app.output.lines(app.interpreter.output(), 2);
    assert_eq!(rows(&app), [" 6", " "]);
    press(&mut app, KeyCode::PageUp);
    assert_eq!(rows(&app), [" 4", " 5"]);
    for _ in 0..8 {
        press(&mut app, KeyCode::Right);
    }
    assert_eq!(rows(&app), [" 4", " 5"]);
    app.resize(Size::new(48, 10));
    assert_eq!(rows(&app), [" 4", " 5"]);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(rows(&app), [" 6", " 7"]);
    press(&mut app, KeyCode::End);
    assert_eq!(rows(&app), [" 8", " "]);
    press(&mut app, KeyCode::PageUp);
    press(&mut app, KeyCode::Char('r'));
    assert!(app.output.following());
    assert_eq!(rows(&app), [" "]);
}

#[test]
fn source_shortcuts_drop_redo_before_clipping_it() {
    let mut app = test_app("+");
    press(&mut app, KeyCode::Char('e'));
    let narrow = screen(&app, 60, 18);
    assert!(narrow.contains("^Z Undo"));
    assert!(!narrow.contains("^Y"));
    assert!(screen(&app, 80, 24).contains("Ctrl+S Save"));
    assert!(screen(&app, 120, 40).contains("Ctrl+Y Redo"));
}

#[test]
fn tiny_and_compact_layouts_fit_even_while_editing() {
    let mut app = test_app(",.");
    press(&mut app, KeyCode::Char('i'));
    let text = "あ👩‍💻e\u{301}".repeat(40);
    app.editor.as_mut().unwrap().insert(&text);
    for (width, height) in [
        (0, 0),
        (0, 8),
        (1, 1),
        (3, 10),
        (23, 8),
        (24, 7),
        (24, 8),
        (40, 10),
        (60, 18),
        (80, 24),
        (120, 40),
    ] {
        app.resize(Size::new(width, height));
        let view = screen(&app, width, height);
        if width >= 24 && height >= 8 {
            assert!(view.contains("EDIT"));
            assert!(view.contains("OUTPUT"));
            assert!(view.contains("Esc Menu"));
            if width == 60 {
                assert!(view.contains("^V Paste"));
                assert!(!view.contains("^Y"));
            } else if width >= 80 {
                assert!(view.contains("Ctrl+V Paste"));
            }
        } else if width > 0 && height > 0 {
            assert!(view.starts_with('r'));
        }
    }
    press(&mut app, KeyCode::Esc);
    assert!(screen(&app, 24, 8).contains("a Apply d Drop c Edit"));
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.interpreter.unread_input(), text.as_bytes());
}

#[test]
fn jump_marks_the_executed_bracket_and_underlines_its_destination() {
    use ratatui::style::Modifier;
    let mut app = test_app("[+++]>");
    press(&mut app, KeyCode::Right);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| ui::render(frame, &app)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(4, 1)].bg, app.theme.active);
    assert_eq!(buf[(9, 1)].symbol(), ">");
    assert!(buf[(9, 1)].modifier.contains(Modifier::UNDERLINED));
    assert!(screen(&app, 80, 24).contains("SKIP"));
}

#[test]
fn compact_header_preserves_status_and_the_tape_follows_the_last_cell() {
    let program = Program::parse(">".repeat(255) + "+").unwrap();
    let vm = Interpreter::new(program, b"", 256, false).unwrap();
    let mut app = App::new(vm, false);
    app.document.name = "長い名前.bf".into();
    for _ in 0..256 {
        press(&mut app, KeyCode::Right);
    }
    for (width, height) in [(40, 10), (60, 18), (80, 24), (120, 40)] {
        app.resize(Size::new(width, height));
        let view = screen(&app, width, height);
        assert!(view.contains("DONE") && view.contains("256 steps"));
        assert!(view.contains("@255  0x01"));
        assert_eq!(
            view.replace(' ', "").contains(&app.document.name),
            width >= 60
        );
    }
}

#[test]
fn trace_projects_recent_moves_above_the_resized_tape() {
    let program = Program::parse(">>>>>>>>".into()).unwrap();
    let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
    let mut app = App::new(vm, false);
    for _ in 0..8 {
        press(&mut app, KeyCode::Right);
    }
    for (width, height) in [(60, 18), (80, 24), (120, 40)] {
        app.resize(Size::new(width, height));
        let window = app.tape_window(width);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::render(frame, &app)).unwrap();
        let buf = terminal.backend().buffer();
        let x = window.center(8).unwrap();
        let address = (0..height)
            .find(|&y| buf[(x, y)].symbol() == "8" && buf[(x, y)].bg == app.theme.active)
            .unwrap();
        let bottom = address - if height >= 30 { 2 } else { 1 };
        assert_eq!(buf[(x, bottom)].symbol(), "⡀");
        assert_eq!(buf[(x - 1, bottom)].symbol(), "⣀");
        assert_eq!(buf[(x, bottom - 2)].symbol(), "┊");
        let edge = if window.base == 3 { "⠤" } else { "⠒" };
        assert_eq!(buf[(0, bottom - 1)].symbol(), edge);
    }
}

#[test]
fn nested_iteration_counts_survive_skips_exits_and_rewind() {
    let program = Program::parse("++[>++[-][]<-]".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 2, false).unwrap(), false);
    // Each outer pass starts a fresh inner loop. The empty loop is skipped.
    let mut expected = vec![None, None, None, Some(1)];
    for outer in 1..=2 {
        expected.extend([Some(outer); 3]);
        expected.extend([Some(1), Some(1), Some(2), Some(2)]);
        expected.extend([Some(outer); 4]);
        expected.push((outer == 1).then_some(2));
    }
    assert_eq!(app.iteration(), expected[0]);
    for &count in &expected[1..] {
        app.advance(State::Paused);
        assert_eq!(app.iteration(), count);
    }
    assert_eq!(app.state, State::Done);
    for count in expected.into_iter().rev().skip(1) {
        app.step_back().unwrap();
        assert_eq!(app.iteration(), count);
    }
}

#[test]
fn iteration_counter_outlives_evicted_history_and_resets_on_replay() {
    let mut app = test_app("+[]");
    app.history = History::new(2);
    app.motion.set_enabled(false);
    for _ in 0..101 {
        app.advance(State::Paused);
    }
    assert_eq!(app.iteration(), Some(100));
    assert!(screen(&app, 80, 24).contains("Loop 100"));
    assert!(!screen(&app, 36, 10).contains("Loop 100"));
    app.step_back().unwrap();
    app.step_back().unwrap();
    assert_eq!(app.iteration(), Some(98));
    app.advance(State::Paused);
    assert_eq!(app.iteration(), Some(99));
    app.reset();
    assert_eq!(app.iteration(), None);
}

#[test]
fn loop_echo_tracks_back_edges_and_fades_after_the_last_pass() {
    let program = Program::parse("++[>+<-]++++".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 8, false).unwrap(), false);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut draw = |app: &App| {
        terminal.draw(|f| ui::render(f, app)).unwrap();
        terminal.backend().buffer().clone()
    };
    let advance = |app: &mut App| {
        app.motion.elapse(Duration::from_secs(1));
        app.advance(State::Paused);
    };
    for _ in 0..7 {
        advance(&mut app);
    }
    assert!(app.loop_echo(None).is_none());
    advance(&mut app);
    assert_eq!(app.iteration(), Some(2));
    let jump = draw(&app);
    assert_eq!(jump[(5, 12)].symbol(), "↶");
    assert_eq!(jump[(48, 12)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(165));
    let wave = draw(&app);
    assert_ne!(wave[(48, 12)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(165));
    let settled = draw(&app);
    assert_eq!(settled[(48, 12)].bg, app.theme.background);
    assert_ne!(settled[(10, 12)].bg, app.theme.background);

    for _ in 0..5 {
        advance(&mut app);
    }
    assert_eq!(app.iteration(), None);
    let exit = draw(&app);
    assert_ne!(exit[(10, 12)].bg, app.theme.background);
    assert_ne!(exit[(5, 12)].symbol(), "↶");
    app.motion.elapse(Duration::from_millis(165));
    let fading = draw(&app);
    assert_ne!(fading[(10, 12)].bg, exit[(10, 12)].bg);
    for _ in 0..4 {
        app.advance(State::Paused);
    }
    let shifted = draw(&app);
    assert_ne!(shifted[(10, 11)].bg, app.theme.background);
    assert_eq!(shifted[(10, 11)].symbol(), fading[(10, 12)].symbol());
    assert_eq!(shifted[(10, 12)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(165));
    let done = draw(&app);
    assert_eq!(done[(10, 11)].bg, app.theme.background);
    assert_eq!(done[(10, 11)].symbol(), shifted[(10, 11)].symbol());
    for _ in 0..9 {
        app.step_back().unwrap();
    }
    assert_eq!(draw(&app), settled);
}

#[test]
fn sample_trace_shows_the_staircase_loop_exit_and_output() {
    let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
    let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
    let mut app = App::new(vm, false);
    for step in [579, 616, 704, 715, 741] {
        for _ in app.interpreter.total_step_count()..step {
            app.advance(State::Paused);
        }
        for (width, height) in [(60, 18), (80, 24), (120, 40)] {
            app.resize(Size::new(width, height));
            let view = screen(&app, width, height);
            let cells: Vec<_> = view.chars().collect();
            let rows: Vec<_> = cells.chunks(width as usize).collect();
            let start = rows
                .iter()
                .position(|row| row.starts_with(&[' ', 'T', 'R']))
                .unwrap()
                + 1;
            let end = rows
                .iter()
                .position(|row| row.starts_with(&[' ', 'H', 'E', 'X']))
                .unwrap()
                - if height >= 30 { 3 } else { 2 };
            let trace = &rows[start..end];
            let x = app
                .tape_window(width)
                .center(app.interpreter.current_ptr())
                .unwrap() as usize;
            let last = trace.last().unwrap();
            match step {
                579 => {
                    assert_eq!(&last[x + 2..x + 4], &['+', '3']);
                    if width == 120 {
                        assert_eq!(trace.iter().filter(|row| row.contains(&'↶')).count(), 2);
                    }
                    if width >= 80 {
                        let mut previous = 0;
                        let skip = if width == 80 { 3 } else { 0 };
                        for (addr, count) in (2..=6).zip(['3', '4', '6', '7', '8']).skip(skip) {
                            let col = app.tape_window(width).center(addr).unwrap() as usize;
                            let row = trace
                                .iter()
                                .position(|line| line[col + 2..].starts_with(&['+', count]))
                                .unwrap();
                            assert!(row >= previous);
                            previous = row;
                        }
                    }
                }
                616 => assert_eq!(last[x], '↶'),
                704 => assert!(!last.contains(&'↶')),
                715 => assert_eq!(last[x], 't'),
                741 => assert_eq!(last[x], 'f'),
                _ => unreachable!(),
            }
            assert_eq!(screen(&app, width, height), view);
        }
    }
}

#[test]
fn trace_move_counts_follow_direction_and_yield_to_writes() {
    let program = Program::parse(">>>+<<<".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 8, false).unwrap(), false);
    app.motion.set_enabled(false);
    let bottom = |app: &App| {
        screen(app, 80, 24)
            .chars()
            .skip(12 * 80)
            .take(80)
            .collect::<String>()
    };
    app.advance(State::Paused);
    assert!(!bottom(&app).contains('→'));
    app.advance(State::Paused);
    assert!(bottom(&app).contains("→2"));
    app.advance(State::Paused);
    assert!(bottom(&app).contains("→3"));
    app.advance(State::Paused);
    let row = bottom(&app);
    assert!(row.contains('+') && !row.contains("→3"));
    for _ in 0..3 {
        app.advance(State::Paused);
    }
    app.monochrome = true;
    assert!(bottom(&app).contains("←3"));
    app.step_back().unwrap();
    assert!(bottom(&app).contains("←2"));
}

#[test]
fn trace_wake_rises_with_its_braille_row_and_preserves_the_settled_path() {
    let program = Program::parse(">++++".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 8, false).unwrap(), false);
    app.speed.faster();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut draw = |app: &App| {
        terminal.draw(|f| ui::render(f, app)).unwrap();
        terminal.backend().buffer().clone()
    };
    for _ in 0..4 {
        app.advance(State::Running);
    }
    let first = draw(&app);
    assert_ne!(first[(10, 12)].bg, app.theme.background);
    app.advance(State::Running);
    let next = draw(&app);
    assert_ne!(next[(10, 11)].bg, app.theme.background);
    assert_eq!(next[(10, 12)].bg, app.theme.background);
    assert_eq!(next[(17, 12)].symbol(), "+");
    assert_eq!(next[(17, 12)].fg, app.theme.add);
    app.motion.drawn();
    app.motion.elapse(Duration::from_millis(320));
    let settled = draw(&app);
    assert_eq!(settled[(10, 11)].bg, app.theme.background);
    assert_eq!(settled[(10, 11)].symbol(), next[(10, 11)].symbol());
    assert_eq!(settled[(10, 11)].symbol(), "⣀");
}

#[test]
fn trace_prioritizes_recent_bytes_and_restores_the_previous_frame() {
    let mut app = test_app("[],.,.");
    app.interpreter.set_input(b" \xff");
    let initial = playback_frame(&app);
    app.advance(State::Paused);
    let skipped = playback_frame(&app);
    assert_eq!(skipped[(40, 15)].symbol(), "↷");
    app.advance(State::Paused);
    app.advance(State::Paused);
    app.motion.elapse(Duration::from_secs(1));
    let output = playback_frame(&app);
    assert_eq!(output[(40, 15)].symbol(), "␣");
    assert_eq!(output[(41, 15)].symbol(), "␣");
    assert_eq!(output[(39, 15)].symbol(), "↷");
    app.advance(State::Paused);
    assert_eq!(playback_frame(&app)[(40, 15)].symbol(), "•");
    app.step_back().unwrap();
    assert_eq!(playback_frame(&app), output);
    app.reset();
    assert_eq!(playback_frame(&app), initial);
}

#[test]
fn trace_pulses_and_action_labels_share_the_instruction_color() {
    let program = Program::parse("[]-+>,.".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 2, false).unwrap(), false);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    // Use distinct colors even where the default theme shares a hue.
    app.theme.add = app.theme.text;
    app.theme.io = app.theme.secondary;
    for (op, expected) in [
        (b'[', app.theme.branch),
        (b'-', app.theme.subtract),
        (b'+', app.theme.add),
        (b'>', app.theme.movement),
        (b',', app.theme.io),
        (b'.', app.theme.io),
    ] {
        app.advance(State::Paused);
        if op == b'.' {
            // The initial white flash resolves to the I/O color.
            app.motion.elapse(Duration::from_millis(64));
        }
        terminal.draw(|f| ui::render(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        let x = app
            .tape_window(80)
            .center(app.interpreter.current_ptr())
            .unwrap();
        assert_eq!(app.theme.instruction(op), expected);
        // I/O and branch marks can displace other marks sharing the same row.
        assert!(
            (x - 3..=x + 3).any(|col| buf[(col, 15)].fg == expected),
            "Trace for {}",
            char::from(op)
        );
        assert_eq!(buf[(x, 17)].bg, expected, "tape for {}", char::from(op));
        assert_eq!(buf[(1, 18)].fg, app.theme.muted);
        assert_eq!(buf[(78, 18)].fg, expected, "detail for {}", char::from(op));
    }
}

#[test]
fn trace_fades_by_instruction_age_and_distinguishes_wrapping_writes() {
    let mut app = test_app("-+-+-+-+");
    for _ in 0..8 {
        app.advance(State::Paused);
    }
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| ui::render(frame, &app)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(42, 12)].symbol(), "+");
    assert_eq!(buf[(38, 12)].symbol(), "-");
    assert_eq!(buf[(40, 12)].fg, app.theme.add);
    assert_ne!(buf[(40, 11)].fg, buf[(40, 12)].fg);
}

#[test]
fn output_flashes_then_carries_the_byte_and_builds_the_latest_glyph() {
    let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
    let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
    let mut app = App::new(vm, false);
    for _ in 0..714 {
        app.advance(State::Paused);
    }
    assert_eq!(playback_frame(&app)[(2, 17)].symbol(), " ");
    app.advance(State::Paused);
    let lit = playback_frame(&app);
    let x = app.tape_window(80).center(6).unwrap();
    assert_eq!(lit[(x, 12)].symbol(), "t");
    assert_eq!(lit[(x, 14)].bg, app.theme.flash);
    assert_eq!(lit[(2, 17)].symbol(), " ");
    assert_eq!(lit[(1, 21)].symbol(), "t");
    assert_eq!(lit[(1, 21)].fg, app.theme.io);
    app.motion.elapse(Duration::from_millis(80));
    let flight = playback_frame(&app);
    assert!((10..x).any(|col| flight[(col, 16)].symbol() == "t"));
    assert_eq!(flight[(2, 17)].symbol(), " ");
    app.motion.elapse(Duration::from_millis(87));
    let first = playback_frame(&app);
    assert_eq!(first[(2, 17)].symbol(), "▀");
    assert_ne!(first[(2, 17)].fg, app.theme.output);
    app.motion.elapse(Duration::from_millis(63));
    let sweep = playback_frame(&app);
    assert_eq!(sweep[(2, 17)].symbol(), "█");
    assert_eq!(sweep[(2, 17)].fg, app.theme.output);
    assert_eq!(sweep[(5, 19)].symbol(), " ");
    app.motion.elapse(Duration::from_millis(90));
    let settled = playback_frame(&app);
    assert_eq!(settled[(5, 19)].symbol(), "▄");
    assert_eq!(settled[(4, 18)].fg, app.theme.output);
    assert_eq!(settled[(1, 21)].fg, app.theme.output);
    assert_eq!(app.interpreter.total_step_count(), 715);
    for _ in 715..741 {
        app.advance(State::Paused);
    }
    // Rapid output commits the previous glyphs without waiting for their pulses.
    let building = playback_frame(&app);
    assert_eq!(building[(32, 17)].symbol(), " ");
    assert_ne!(building[(25, 17)].symbol(), " ");
    app.monochrome = true;
    assert_eq!(playback_frame(&app)[(32, 17)].symbol(), "▄");
    app.monochrome = false;
    app.motion.elapse(Duration::from_millis(320));
    let word = playback_frame(&app);
    for i in 0..6 {
        assert!((1 + i * 6..6 + i * 6).any(|x| (17..21).any(|y| word[(x, y)].symbol() != " ")));
    }
    assert_eq!(app.interpreter.output(), b"termbf");
    app.motion.set_enabled(false);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Right);
    assert_eq!(playback_frame(&app), word);
}

#[test]
fn echo_transfers_leave_input_position_and_eof_intact() {
    let mut app = test_app(&std::fs::read_to_string("bf/echo.bf").unwrap());
    app.interpreter.set_input(b"Rust");
    app.advance(State::Paused);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| ui::render(frame, &app)).unwrap();
    assert_eq!(terminal.backend().buffer()[(7, 19)].fg, app.theme.io);
    assert_eq!(app.interpreter.input_pos(), 1);
    for _ in 1..13 {
        app.motion.elapse(Duration::from_millis(62));
        app.advance(State::Paused);
    }
    assert!(screen(&app, 80, 24).contains("EOF → 00"));
    assert_eq!(app.interpreter.input_pos(), 4);
    assert_eq!(app.interpreter.output(), b"Rust");
    app.advance(State::Paused);
    assert_eq!(app.state, State::Done);
    app.resize(Size::new(120, 40));
    assert_eq!(app.motion.iter().count(), 0);
    assert!(screen(&app, 120, 40).contains("Rust"));
}

#[test]
fn pointer_trail_moves_without_changing_the_committed_address() {
    let vm = Interpreter::new(
        Program::parse("><".into()).unwrap(),
        b"",
        DEFAULT_CELLS,
        false,
    )
    .unwrap();
    let mut app = App::new(vm, false);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    for (from, to) in [(0, 1), (1, 0)] {
        app.advance(State::Paused);
        let window = app.tape_window(80);
        let x = window.center(from).unwrap();
        terminal.draw(|f| ui::render(f, &app)).unwrap();
        let head = terminal.backend().buffer()[(x, 12)].bg;
        let middle = (x + window.center(to).unwrap()) / 2;
        assert_ne!(head, app.theme.background);
        assert_eq!(
            terminal.backend().buffer()[(middle, 12)].bg,
            app.theme.background
        );
        app.motion.elapse(Duration::from_millis(60));
        terminal.draw(|f| ui::render(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        assert_ne!(buf[(x, 12)].bg, head);
        assert_ne!(buf[(x, 12)].bg, app.theme.background);
        assert_ne!(buf[(middle, 12)].bg, app.theme.background);
        assert_eq!(app.interpreter.current_ptr(), to);
        assert_eq!(
            buf[(window.center(to).unwrap(), 13)].symbol(),
            to.to_string()
        );
        app.motion.elapse(Duration::from_millis(260));
        terminal.draw(|f| ui::render(f, &app)).unwrap();
        assert_eq!(
            terminal.backend().buffer()[(x, 12)].bg,
            app.theme.background
        );
    }
}

#[test]
fn pointer_wake_connects_moves_and_fades_without_changing_tape_values() {
    let program = Program::parse(">>>+".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 8, false).unwrap(), false);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut draw = |app: &App| {
        terminal.draw(|f| ui::render(f, app)).unwrap();
        terminal.backend().buffer().clone()
    };
    app.advance(State::Paused);
    assert_eq!(draw(&app)[(10, 13)].bg, app.theme.panel);
    app.motion.elapse(Duration::from_millis(60));
    assert_ne!(draw(&app)[(10, 13)].bg, app.theme.panel);
    app.advance(State::Paused);
    app.motion.elapse(Duration::from_millis(120));
    let wake = draw(&app);
    assert_ne!(wake[(10, 13)].bg, app.theme.panel);
    assert_ne!(wake[(20, 13)].bg, wake[(10, 13)].bg);
    assert_eq!(wake[(25, 14)].bg, app.theme.active);
    assert!(app.motion.active());
    app.motion.elapse(Duration::from_millis(200));
    assert!(!app.motion.active());
    let settled = draw(&app);
    assert_eq!(settled[(10, 13)].bg, app.theme.panel);
    assert_eq!(settled[(20, 13)].bg, app.theme.panel);
    assert!(
        wake.content()
            .iter()
            .zip(settled.content())
            .all(|(a, b)| a.symbol() == b.symbol())
    );

    app.advance(State::Paused);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.motion.trail().count(), 0);
    app.motion.elapse(Duration::from_millis(200));
    assert_eq!(draw(&app), settled);
}

#[test]
fn fast_pointer_wake_follows_addresses_when_the_tape_scrolls() {
    let program = Program::parse(">".repeat(20)).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    app.speed.faster();
    app.speed.faster();
    for _ in 0..20 {
        app.advance(State::Running);
    }
    assert_eq!(app.motion.trail().count(), 12);
    let window = app.tape_window(80);
    assert_eq!(window.center(20), Some(65));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let buf = terminal.backend().buffer();
    assert_ne!(buf[(10, 13)].bg, app.theme.panel);
    assert_ne!(buf[(10, 13)].bg, buf[(60, 13)].bg);
    assert_eq!(buf[(70, 13)].bg, app.theme.panel);
    app.motion.drawn();
    app.motion.elapse(Duration::from_millis(80));
    assert!(app.motion.active());
    app.resize(Size::new(24, 8));
    assert!(!app.motion.active());
}

#[test]
fn a_taken_branch_sweeps_the_scope_without_moving_the_source_cursor() {
    let mut app = test_app("[+++]+");
    app.advance(State::Paused);
    app.motion.elapse(Duration::from_millis(110));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(4, 1)].bg, app.theme.active);
    assert_ne!(buf[(5, 1)].bg, buf[(6, 1)].bg);
    assert_eq!(buf[(5, 1)].bg, buf[(7, 1)].bg);
    assert_eq!(app.interpreter.total_step_count(), 1);
}

#[test]
fn intro_and_reset_can_be_interrupted_without_replaying_old_effects() {
    let mut app = test_app("+.");
    app.motion.transition(Scene::Intro);
    assert!(!screen(&app, 80, 24).contains("termbf"));
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.motion.scene(), Some((Scene::Play, _))));
    assert!(screen(&app, 80, 24).contains("termbf"));
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.motion.scene(), Some((Scene::Pause, _))));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    assert!(matches!(app.motion.scene(), Some((Scene::Finish, _))));
    assert_eq!(app.interpreter.output(), &[1]);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.state, State::Ready);
    assert!(app.interpreter.output().is_empty());
    assert_eq!(app.recent().count(), 0);
    assert_eq!(screen(&app, 80, 24).chars().nth(12 * 80 + 40), Some('·'));
    app.resize(Size::new(120, 40));
    assert!(!app.motion.active());
    assert_eq!(screen(&app, 120, 40), screen(&test_app("+."), 120, 40));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Right);
    assert!(app.motion.scene().is_none());
    assert_eq!(app.interpreter.total_step_count(), 1);
}

#[test]
fn error_cell_stays_marked_after_fading_or_disabling_motion() {
    for enabled in [true, false] {
        let mut app = test_app(">");
        if !enabled {
            app.motion.set_enabled(false);
        }
        press(&mut app, KeyCode::Right);
        assert!(matches!(app.state, State::Error(_)));
        assert_eq!(app.motion.active(), enabled);
        app.motion.elapse(Duration::from_millis(260));
        assert!(!app.motion.active());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| ui::render(frame, &app)).unwrap();
        let buf = terminal.backend().buffer();
        assert_eq!(buf[(40, 14)].bg, app.theme.error);
        assert_eq!(buf[(4, 1)].bg, app.theme.error);
    }
}

#[test]
fn completion_sweeps_once_and_restores_the_output_color() {
    let mut app = test_app(",.");
    app.interpreter.set_input(b"A");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    app.motion.elapse(Duration::from_millis(330));
    terminal.draw(|frame| ui::render(frame, &app)).unwrap();
    let cell = &terminal.backend().buffer()[(1, 21)];
    assert_eq!(cell.symbol(), "A");
    let highlight = cell.fg;
    app.motion.elapse(Duration::from_millis(220));
    terminal.draw(|frame| ui::render(frame, &app)).unwrap();
    let cell = &terminal.backend().buffer()[(1, 21)];
    assert_eq!(cell.symbol(), "A");
    assert_ne!(cell.fg, highlight);
    assert_eq!(cell.fg, app.theme.output);
    assert!(!app.motion.active());
}

#[test]
fn left_retraces_echo_input_branches_and_output_from_done() {
    let mut app = test_app(include_str!("../../bf/echo.bf"));
    app.interpreter.set_input(b"Rust");
    let mut states = Vec::new();
    for _ in 0..14 {
        assert!(!matches!(app.state, State::Done | State::Error(_)));
        states.push((app.interpreter.input_pos(), screen(&app, 80, 24)));
        press(&mut app, KeyCode::Right);
    }
    assert_eq!(app.state, State::Done);
    assert_eq!(app.interpreter.output(), b"Rust");
    for (pos, view) in states.into_iter().rev() {
        press(&mut app, KeyCode::Left);
        assert_eq!(app.interpreter.input_pos(), pos);
        app.motion.elapse(Duration::from_secs(1));
        assert_eq!(screen(&app, 80, 24), view);
    }
    assert_eq!(app.state, State::Ready);
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 80, 24).contains("At start of program"));
    press(&mut app, KeyCode::Right);
    assert!(app.rewind_notice.is_none());
}

#[test]
fn rewind_follows_the_move_back_and_sweeps_down_the_restored_trace() {
    let program = Program::parse("++++++++++++>".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 8, false).unwrap(), false);
    for _ in 0..12 {
        press(&mut app, KeyCode::Right);
    }
    app.motion.clear();
    let settled = playback_frame(&app);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.interpreter.current_ptr(), 0);
    assert!(screen(&app, 80, 24).contains("UNDO @01 → @00"));
    let start = playback_frame(&app);
    assert_ne!(start[(15, 13)].bg, app.theme.panel);
    assert_eq!(start[(10, 13)].bg, app.theme.panel);
    assert_ne!(start[(5, 10)].bg, settled[(5, 10)].bg);
    assert_eq!(start[(5, 12)].bg, settled[(5, 12)].bg);
    app.motion.elapse(Duration::from_millis(75));
    let middle = playback_frame(&app);
    assert_eq!(middle[(15, 13)].bg, app.theme.panel);
    assert_ne!(middle[(10, 13)].bg, app.theme.panel);
    app.motion.elapse(Duration::from_millis(75));
    let end = playback_frame(&app);
    assert_eq!(end[(5, 14)].bg, app.theme.movement);
    assert_ne!(end[(5, 12)].bg, settled[(5, 12)].bg);
    assert_eq!(end[(5, 10)].bg, settled[(5, 10)].bg);
    app.motion.elapse(Duration::from_millis(50));
    assert_eq!(playback_frame(&app), settled);
}

#[test]
fn rewind_draws_wrapping_writes_inward_and_can_be_interrupted() {
    let mut app = test_app("-+");
    for _ in 0..2 {
        press(&mut app, KeyCode::Right);
    }
    for (action, value, color) in [
        ("UNDO 00 → FF", 255, app.theme.add),
        ("UNDO FF → 00", 0, app.theme.subtract),
    ] {
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.interpreter.memory(), &[value]);
        assert!(screen(&app, 80, 24).contains(action));
        let start = playback_frame(&app);
        assert_ne!(start[(47, 14)].bg, app.theme.panel);
        assert_eq!(start[(43, 14)].bg, app.theme.panel);
        app.motion.elapse(Duration::from_millis(85));
        let middle = playback_frame(&app);
        assert_eq!(middle[(47, 14)].bg, app.theme.panel);
        assert_ne!(middle[(43, 14)].bg, app.theme.panel);
        app.motion.elapse(Duration::from_millis(65));
        assert_eq!(playback_frame(&app)[(40, 14)].bg, color);
    }
    press(&mut app, KeyCode::Right);
    assert!(app.motion.rewind().is_none());
    assert!(screen(&app, 80, 24).contains("00 → FF"));
    app.motion.set_enabled(false);
    press(&mut app, KeyCode::Left);
    assert!(!app.motion.active());
    assert!(!screen(&app, 80, 24).contains("UNDO"));
}

#[test]
fn rewind_reverses_a_skipped_scope_and_distinguishes_eof_from_input() {
    let mut app = test_app("[+++],,");
    app.interpreter.set_input(b"A");
    for _ in 0..3 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 80, 24).contains("UNDO EOF 00 → 41"));
    assert_eq!(app.interpreter.input_pos(), 1);
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 80, 24).contains("UNDO IN 41 → 00"));
    assert_eq!(app.interpreter.unread_input(), b"A");
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 80, 24).contains("UNDO SKIP"));
    for x in [8, 7, 6, 5] {
        let buf = playback_frame(&app);
        assert_eq!(buf[(4, 1)].bg, app.theme.active);
        assert!(
            buf[(x, 1)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD)
        );
        assert!(
            !buf[(if x == 8 { 7 } else { 8 }, 1)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD)
        );
        app.motion.elapse(Duration::from_millis(50));
    }
    assert!(!app.motion.active());
}

#[test]
fn rewinding_a_back_edge_returns_the_light_to_the_closing_bracket() {
    let mut app = test_app("+[+++]");
    for _ in 0..6 {
        press(&mut app, KeyCode::Right);
    }
    assert_eq!(app.iteration(), Some(2));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.iteration(), Some(1));
    assert!(screen(&app, 80, 24).contains("UNDO ↶ LOOP"));
    for x in [5, 6, 7] {
        let buf = playback_frame(&app);
        assert!(
            buf[(x, 1)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD)
        );
        assert_eq!(buf[(8, 1)].bg, app.theme.active);
        app.motion.elapse(Duration::from_millis(50));
    }
}

#[test]
fn reverse_output_respects_motion_settings_resize_and_immediate_replay() {
    let mut app = test_app(",.");
    app.interpreter.set_input(b"A");
    press(&mut app, KeyCode::Right);
    for size in [Size::new(24, 8), Size::new(60, 18), Size::new(120, 40)] {
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Left);
        assert!(matches!(
            app.motion.scene(),
            Some((
                Scene::Rewind(StepEvent {
                    change: Change::Output { byte: b'A' },
                    ..
                }),
                _
            ))
        ));
        app.resize(size);
        assert!(!app.motion.active());
        let before = screen(&app, size.width, size.height);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Left);
        assert!(screen(&app, size.width, size.height).contains("OUTPUT   A"));
        press(&mut app, KeyCode::Right);
        assert!(matches!(app.motion.scene(), Some((Scene::Finish, _))));
        assert_eq!(app.interpreter.output(), b"A");
        app.motion.set_enabled(false);
        press(&mut app, KeyCode::Left);
        assert!(!app.motion.active());
        assert!(app.interpreter.output().is_empty());
        app.motion.set_enabled(true);
        assert_eq!(screen(&app, size.width, size.height), before);
    }
}

#[test]
fn focus_retains_status_errors_and_rewind_notices() {
    let mut app = test_app("+>");
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Left);
    let view = screen(&app, 24, 8);
    assert!(view.contains("At start of program"));
    assert!(view.contains("READY"));
    press(&mut app, KeyCode::Right);
    let view = screen(&app, 80, 24);
    assert!(view.contains("PAUSED"));
    for hidden in ["termbf", "TRACE", "q Quit"] {
        assert!(!view.contains(hidden));
    }
    press(&mut app, KeyCode::Right);
    assert!(screen(&app, 80, 24).contains("ERROR 1:2"));
    press(&mut app, KeyCode::Esc);
    assert!(!app.focus);
    assert!(matches!(app.state, State::Error(_)));
}

#[test]
fn help_pauses_captures_keys_and_closes_before_focus() {
    let mut app = test_app("+[]");
    app.resize(Size::new(24, 8));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.state, State::Paused);
    assert!(screen(&app, 24, 8).contains("Show bits"));
    for ch in " rmvfqa".chars() {
        press(&mut app, KeyCode::Char(ch));
    }
    for _ in 0..20 {
        press(&mut app, KeyCode::Down);
    }
    assert!(screen(&app, 24, 8).contains("Quit"));
    assert_eq!(app.speed.rate(), 16);
    assert_eq!(app.view, View::Trace);
    assert!(app.motion.enabled());
    assert!(!app.quit);
    press(&mut app, KeyCode::Esc);
    assert!(app.focus && app.help_scroll.is_none());
    press(&mut app, KeyCode::Esc);
    assert!(!app.focus);
    assert_eq!(app.state, State::Paused);
    assert_eq!(app.interpreter.total_step_count(), 1);
}

#[test]
fn view_shortcuts_are_literal_input_while_editing() {
    let mut app = test_app(",.");
    for ch in "imvf?hjkl".chars() {
        press(&mut app, KeyCode::Char(ch));
    }
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.interpreter.unread_input(), b"mvf?hjkl");
    assert_eq!(app.view, View::Trace);
    assert_eq!(app.value_format, ValueFormat::Hex);
    assert!(!app.focus && app.help_scroll.is_none());
}

#[test]
fn all_views_agree_at_step_579_across_terminal_sizes() {
    let program = Program::parse(include_str!("../../bf/termbf.bf").into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    for _ in 0..579 {
        press(&mut app, KeyCode::Right);
    }
    app.motion.elapse(Duration::from_secs(1));
    assert_eq!(app.interpreter.current_ptr(), 2);
    assert_eq!(app.interpreter.memory()[2], 0x27);
    let history = app.recent().copied().collect::<Vec<_>>();
    for (width, height, top, expected) in [
        (60, 18, 6, " ▀▄█"),
        (80, 24, 5, "  █  ███"),
        (120, 40, 13, "  █  ███"),
    ] {
        app.resize(Size::new(width, height));
        let trace = screen(&app, width, height);
        press(&mut app, KeyCode::Char('m'));
        let x = app.tape_window(width).center(2).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        for (format, label) in [("HEX", "27"), ("DEC", " 39"), ("ASCII", "'")] {
            terminal.draw(|f| ui::render(f, &app)).unwrap();
            let buf = terminal.backend().buffer();
            let tape = (0..height)
                .find(|&y| buf[(x, y)].bg == app.theme.active)
                .unwrap();
            let column: String = (top..top + expected.chars().count() as u16)
                .map(|y| buf[(x, y)].symbol())
                .collect();
            assert_eq!(column, expected);
            let left = x - label.len() as u16 / 2;
            let actual: String = (left..left + label.len() as u16)
                .map(|col| buf[(col, tape + 1)].symbol())
                .collect();
            assert_eq!(actual, label);
            let view = screen(&app, width, height);
            assert!(view.contains(&format!("{format:5}  @02  0x27 ·  39 · '")));
            assert!(screen(&app, 24, 8).contains(format));
            press(&mut app, KeyCode::Char('v'));
        }
        for (view, title) in [
            (View::Tape, "TAPE"),
            (View::Heatmap, "HEATMAP"),
            (View::Bars, "BARS"),
        ] {
            press(&mut app, KeyCode::Char('m'));
            assert_eq!(app.view, view);
            let text = screen(&app, width, height);
            assert!(text.contains(title));
            assert!(text.contains("@02  0x27"));
            terminal.draw(|f| ui::render(f, &app)).unwrap();
            let buf = terminal.backend().buffer();
            let tape = (0..height)
                .find(|&y| buf[(x, y)].bg == app.theme.active)
                .unwrap();
            assert_eq!(buf[(x - 1, tape + 1)].symbol(), "2");
            assert_eq!(buf[(x, tape + 1)].symbol(), "7");
            match view {
                View::Heatmap => {
                    assert!(text.contains("64 steps 0-29999"));
                    assert!(text.contains("cells/bin ◆64 hits"));
                    if width == 80 {
                        assert!(text.contains("46-47 cells/bin"));
                        assert_eq!(buf[(0, 5)].symbol(), "◆");
                    }
                }
                View::Bars => {
                    let bars: String = (0..tape)
                        .map(|y| buf[(x, y)].symbol())
                        .filter(|s| "▁▂▃▄▅▆▇█".contains(s))
                        .collect();
                    assert_eq!(
                        bars,
                        match width {
                            60 => "▁█",
                            80 => "▂█",
                            _ => "▇██",
                        }
                    );
                }
                _ => {}
            }
        }
        press(&mut app, KeyCode::Char('m'));
        assert_eq!(screen(&app, width, height), trace);
        assert!(app.recent().eq(&history));
    }
}

#[test]
fn decimal_highlights_cover_all_three_digits_on_writes_and_errors() {
    let mut app = test_app("->");
    press(&mut app, KeyCode::Char('v'));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    for _ in 0..2 {
        press(&mut app, KeyCode::Right);
        terminal.draw(|f| ui::render(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        let digits: String = (39..=41).map(|x| buf[(x, 14)].symbol()).collect();
        assert_eq!(digits, "255");
        assert_eq!(buf[(39, 14)].bg, buf[(41, 14)].bg);
        assert_ne!(buf[(41, 14)].bg, buf[(42, 14)].bg);
    }
}

#[test]
fn tape_keeps_columns_aligned_through_partial_rows_and_view_switches() {
    let program = Program::parse(">".repeat(16)).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 17, false).unwrap(), false);
    app.view = View::Tape;
    app.motion.set_enabled(false);
    for ptr in 0..=16 {
        let frame = playback_frame(&app);
        for addr in 0..17 {
            let x = 5 + (addr % 8) * 10;
            let y = 9 + (addr / 8) * 2;
            let label = format!("{}{}", frame[(x - 1, y)].symbol(), frame[(x, y)].symbol());
            assert_eq!(label, format!("{addr:02}"));
            assert_eq!(frame[(x, y)].bg == app.theme.active, addr == ptr);
        }
        assert_eq!(frame[(15, 13)].symbol(), " ");
        if ptr < 16 {
            press(&mut app, KeyCode::Right);
        }
    }
    app.view = View::Trace;
    assert_eq!(playback_frame(&app)[(75, 13)].bg, app.theme.active);
    app.view = View::Tape;
    assert_eq!(playback_frame(&app)[(5, 13)].bg, app.theme.active);
}

#[test]
fn tape_write_glow_tracks_values_across_rows_and_formats() {
    let program = Program::parse(">>>>>>>+>-".into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    app.view = View::Tape;
    for _ in 0..7 {
        press(&mut app, KeyCode::Right);
    }
    app.motion.clear();
    press(&mut app, KeyCode::Right);
    let write = playback_frame(&app);
    assert_eq!(write[(75, 5)].bg, app.theme.active);
    assert_eq!(write[(75, 6)].bg, app.theme.add);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    app.motion.elapse(Duration::from_millis(200));
    let after = playback_frame(&app);
    assert_eq!(after[(75, 6)].symbol(), "1");
    assert_ne!(after[(75, 6)].bg, app.theme.background);
    assert_eq!(after[(75, 5)].fg, app.theme.muted);
    assert_eq!(after[(5, 7)].bg, app.theme.active);
    assert_ne!(after[(5, 8)].bg, app.theme.active);
    press(&mut app, KeyCode::Char('v'));
    let dec = playback_frame(&app);
    assert_eq!(dec[(6, 8)].symbol(), "5");
    assert_eq!(dec[(4, 8)].bg, dec[(6, 8)].bg);
    assert_eq!(dec[(77, 6)].bg, dec[(75, 6)].bg);
    press(&mut app, KeyCode::Char('v'));
    let ascii = playback_frame(&app);
    assert_eq!(ascii[(5, 8)].symbol(), ".");
    assert_eq!(ascii[(4, 8)].bg, app.theme.active);
    assert_eq!(ascii[(77, 6)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(200));
    assert!(!app.motion.active());
    assert_eq!(playback_frame(&app)[(75, 6)].bg, app.theme.background);
}

#[test]
fn tape_refreshes_each_written_address_and_clears_stale_glows() {
    let program = Program::parse("+,>,,>,".into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"ABBC", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    app.view = View::Tape;
    for _ in 0..4 {
        press(&mut app, KeyCode::Right);
    }
    let changes: Vec<_> = app
        .motion
        .writes()
        .map(|(addr, change, _)| (addr, app.theme.change(change)))
        .collect();
    assert_eq!(changes, [(0, app.theme.io), (1, app.theme.io)]);
    // Reading the same byte leaves the value unchanged.
    press(&mut app, KeyCode::Right);
    assert_eq!(app.motion.writes().count(), 1);
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.motion.writes().count(), 0);
    app.view = View::Tape;
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.motion.writes().count(), 0);
    let restored = playback_frame(&app);
    assert_eq!(restored[(25, 6)].bg, app.theme.active);
    assert_eq!(restored[(25, 7)].bg, app.theme.io);
    app.motion.set_enabled(false);
    press(&mut app, KeyCode::Right);
    assert!(!app.motion.active());
}

#[test]
fn tape_crosses_row_margins_in_order_and_retraces_them_on_undo() {
    let program = Program::parse(">>>>>>>>".into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    app.view = View::Tape;
    for _ in 0..7 {
        press(&mut app, KeyCode::Right);
    }
    app.motion.clear();
    press(&mut app, KeyCode::Right);
    let leaving = playback_frame(&app);
    assert_ne!(leaving[(75, 5)].bg, app.theme.background);
    assert_eq!(leaving[(5, 7)].bg, app.theme.active);
    app.motion.elapse(Duration::from_millis(40));
    let exit = playback_frame(&app);
    assert_eq!(exit[(78, 5)].symbol(), "→");
    assert_eq!(exit[(0, 7)].symbol(), " ");
    app.motion.elapse(Duration::from_millis(40));
    let arriving = playback_frame(&app);
    assert_eq!(arriving[(79, 5)].symbol(), "→");
    assert_eq!(arriving[(2, 7)].symbol(), "→");
    assert_ne!(arriving[(5, 7)].bg, app.theme.active);
    assert_eq!(arriving[(5, 8)].bg, app.theme.active);
    for y in 5..=8 {
        assert_eq!(arriving[(40, y)].symbol(), " ");
    }
    press(&mut app, KeyCode::Left);
    app.motion.elapse(Duration::from_millis(110));
    let back = playback_frame(&app);
    assert_eq!(back[(0, 7)].symbol(), "←");
    assert_eq!(back[(77, 5)].symbol(), "←");
    assert_eq!(back[(75, 5)].symbol(), "7");
    assert_eq!(back[(5, 7)].symbol(), "8");
    app.motion.elapse(Duration::from_millis(90));
    assert_eq!(playback_frame(&app)[(0, 7)].symbol(), " ");
}

#[test]
fn fast_tape_trails_follow_visible_rows_without_overwriting_labels() {
    let program = Program::parse(">".repeat(40) + "+").unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    app.view = View::Tape;
    app.speed.faster();
    app.speed.faster();
    for _ in 0..41 {
        app.advance(State::Running);
    }
    let frame = playback_frame(&app);
    // The active row starts at 40, two rows below the start of the viewport.
    assert_eq!(frame[(20, 7)].symbol(), "─");
    assert_eq!(frame[(79, 7)].symbol(), "→");
    assert_eq!(frame[(5, 9)].symbol(), "0");
    assert_eq!(frame[(5, 10)].bg, app.theme.add);
    for (width, height) in [(24, 8), (36, 15), (60, 18), (80, 24), (120, 40)] {
        let draw = |app: &App| screen(app, width, height);
        app.monochrome = true;
        let plain = draw(&app);
        app.monochrome = false;
        let lit = draw(&app);
        for (a, b) in plain.chars().zip(lit.chars()) {
            if a != b {
                assert_eq!(a, ' ');
                assert!(matches!(b, '─' | '→'));
            }
        }
    }
    app.resize(Size::new(60, 18));
    assert!(!app.motion.active());
    assert!(!screen(&app, 60, 18).contains('─'));
}

fn heatmap_app(source: &str, cells: usize) -> App {
    let program = Program::parse(source.into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", cells, false).unwrap(), false);
    app.view = View::Heatmap;
    app
}

#[test]
fn heatmap_fades_departures_without_altering_visit_counts_or_density() {
    let mut app = heatmap_app("+>", 16);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    let start = playback_frame(&app);
    assert_eq!(start[(2, 9)].symbol(), "░");
    assert_ne!(start[(2, 9)].bg, app.theme.background);
    assert_eq!(start[(7, 9)].symbol(), "◆");
    assert_eq!(start[(7, 9)].fg, app.theme.flash);
    assert_ne!(start[(7, 9)].bg, start[(5, 5)].bg);
    assert_eq!(start[(12, 9)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(150));
    let fading = playback_frame(&app);
    assert_eq!(fading[(7, 9)].fg, app.theme.active);
    assert_ne!(fading[(2, 9)].bg, start[(2, 9)].bg);
    assert_ne!(fading[(2, 9)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(170));
    let settled = playback_frame(&app);
    assert_eq!(settled[(2, 9)].bg, app.theme.background);
    assert_eq!(settled[(7, 9)].bg, app.theme.background);
    for y in 4..13 {
        for x in 0..80 {
            assert_eq!(start[(x, y)].symbol(), settled[(x, y)].symbol());
        }
    }
    assert!(screen(&app, 80, 24).contains("◆1 hit"));
}

#[test]
fn heatmap_relights_a_shared_bin_without_leaving_a_trail_inside_it() {
    let mut app = heatmap_app("+>+", DEFAULT_CELLS);
    press(&mut app, KeyCode::Right);
    assert_eq!(playback_frame(&app)[(0, 5)].fg, app.theme.flash);
    press(&mut app, KeyCode::Right);
    let repeated = playback_frame(&app);
    assert_eq!(repeated[(0, 5)].symbol(), "◆");
    assert_ne!(repeated[(0, 5)].fg, app.theme.active);
    assert_ne!(repeated[(0, 5)].fg, app.theme.flash);
    assert_eq!(repeated[(1, 5)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(120));
    let quiet = playback_frame(&app);
    assert_eq!(quiet[(0, 5)].bg, app.theme.background);
    assert_eq!(quiet[(0, 5)].fg, app.theme.active);
    press(&mut app, KeyCode::Right);
    assert_eq!(playback_frame(&app)[(0, 5)], repeated[(0, 5)]);
    assert!(screen(&app, 80, 24).contains("◆3 hits"));
}

#[test]
fn heatmap_shows_activity_on_solid_blocks_and_limits_fast_flashes() {
    let mut app = heatmap_app(&"+".repeat(66), 16);
    app.speed.faster();
    app.speed.faster();
    for _ in 0..66 {
        app.advance(State::Running);
    }
    app.motion.elapse(Duration::from_millis(100));
    let lit = playback_frame(&app);
    assert_eq!(lit[(3, 9)].symbol(), "█");
    assert_ne!(lit[(3, 9)].fg, app.theme.accent);
    assert_ne!(lit[(2, 9)].fg, app.theme.flash);
    assert_ne!(lit[(2, 9)].fg, app.theme.active);
    assert!(screen(&app, 80, 24).contains("◆64 hits"));
    app.motion.drawn();
    app.motion.elapse(Duration::from_millis(100));
    let settled = playback_frame(&app);
    assert_eq!(settled[(3, 9)].fg, app.theme.accent);
    assert_eq!(settled[(2, 9)].fg, app.theme.active);
}

#[test]
fn heatmap_rewind_returns_light_across_rows_without_restoring_the_undone_visit() {
    let mut app = heatmap_app(&">".repeat(80), 640);
    for _ in 0..80 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::Left);
    let start = playback_frame(&app);
    assert_eq!(start[(79, 5)].symbol(), "◆");
    assert_eq!(start[(79, 5)].fg, app.theme.active);
    assert_eq!(start[(0, 6)].symbol(), "·");
    assert_ne!(start[(0, 6)].bg, app.theme.background);
    assert_eq!(start[(78, 5)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(100));
    let arrival = playback_frame(&app);
    assert_eq!(arrival[(79, 5)].fg, app.theme.flash);
    assert_eq!(arrival[(0, 6)].bg, app.theme.background);
    press(&mut app, KeyCode::Right);
    let replay = playback_frame(&app);
    assert_eq!(replay[(0, 6)].symbol(), "◆");
    assert_eq!(replay[(0, 6)].fg, app.theme.flash);
    assert!(app.motion.rewind().is_none());
}

#[test]
fn heatmap_rewind_inside_one_bin_preserves_the_marker_and_settles() {
    let mut app = heatmap_app("+>", DEFAULT_CELLS);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    app.motion.elapse(Duration::from_millis(100));
    let arrival = playback_frame(&app);
    assert_eq!(arrival[(0, 5)].symbol(), "◆");
    assert_ne!(arrival[(0, 5)].fg, app.theme.active);
    assert_ne!(arrival[(0, 5)].fg, app.theme.flash);
    assert!(screen(&app, 80, 24).contains("◆1 hit"));
    app.motion.elapse(Duration::from_millis(100));
    let settled = playback_frame(&app);
    assert_eq!(settled[(0, 5)].fg, app.theme.active);
    app.motion.set_enabled(false);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    assert_eq!(playback_frame(&app), settled);
}

#[test]
fn heatmap_labels_the_current_address_range_only_when_it_fits() {
    let mut app = heatmap_app(&">".repeat(47), DEFAULT_CELLS);
    assert!(screen(&app, 80, 24).contains("HEATMAP  Bin 0-46"));
    for _ in 0..47 {
        press(&mut app, KeyCode::Right);
    }
    assert!(screen(&app, 80, 24).contains("HEATMAP  Bin 47-93"));
    assert!(screen(&app, 80, 24).contains("◆1 hit"));
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 80, 24).contains("HEATMAP  Bin 0-46"));
    let narrow = screen(&app, 60, 18);
    assert!(!narrow.contains("  Bin "));
    assert!(narrow.contains("HEATMAP"));
    assert!(narrow.contains("cells/bin ◆46 hits"));
    assert!(screen(&app, 48, 18).contains("125 cells/bin  Bin 0-124"));
    assert!(!screen(&app, 24, 18).contains("  Bin "));
    assert!(!screen(&heatmap_app("+", 16), 80, 24).contains("  Bin "));
}

#[test]
fn heatmap_tracks_destinations_through_rewind_resize_and_reset() {
    let program = Program::parse("+>>+<".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 3, false).unwrap(), false);
    app.view = View::Heatmap;
    for _ in 0..5 {
        press(&mut app, KeyCode::Right);
    }
    let done = screen(&app, 80, 24);
    assert!(done.contains("5 steps 0-2 1 cell/bin ◆2 hits"));
    assert_eq!(done.matches('◆').count(), 2);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    let rewound = screen(&app, 80, 24);
    assert!(rewound.contains("3 steps 0-2 1 cell/bin ◆1 hit"));
    assert!(!rewound.contains('▒'));
    press(&mut app, KeyCode::Char('f'));
    app.resize(Size::new(24, 18));
    let compact = screen(&app, 24, 18);
    assert!(compact.contains("3 steps 0-2 ◆1"));
    assert!(compact.contains("1 cell/bin"));
    press(&mut app, KeyCode::Char('r'));
    assert!(screen(&app, 24, 18).contains("0 steps 0-2 ◆0"));
}

#[test]
fn additional_views_follow_the_last_cell_and_undo_in_focus_mode() {
    let program = Program::parse(">".repeat(16) + "-+").unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 17, false).unwrap(), false);
    for _ in 0..17 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::Char('f'));
    app.motion.set_enabled(false);
    for view in [View::Tape, View::Heatmap, View::Bars] {
        app.view = view;
        for (width, height) in [(24, 8), (36, 15), (80, 24), (120, 40)] {
            app.resize(Size::new(width, height));
            let before = screen(&app, width, height);
            assert!(before.contains("FF"));
            if width >= 36 {
                assert!(before.contains("@16  0xFF"));
            }
            press(&mut app, KeyCode::Right);
            let wrapped = screen(&app, width, height);
            if width >= 36 {
                assert!(wrapped.contains("@16  0x00"));
            }
            if view == View::Bars {
                assert!(!wrapped.contains('█'));
                if width >= 36 {
                    assert!(before.contains('█'));
                }
            }
            press(&mut app, KeyCode::Left);
            app.motion.elapse(Duration::from_millis(200));
            assert_eq!(screen(&app, width, height), before);
        }
    }
}

#[test]
fn help_names_the_next_memory_view_without_switching() {
    let mut app = test_app("+");
    for name in ["bits", "tape", "heatmap", "bars", "trace"] {
        let view = app.view;
        press(&mut app, KeyCode::Char('?'));
        assert!(screen(&app, 80, 24).contains(&format!("Show {name}")));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.view, view);
        press(&mut app, KeyCode::Char('m'));
    }
    assert_eq!(app.view, View::Trace);
}

#[test]
fn failed_apply_and_discard_keep_the_run_reversible() {
    for source in [",.", ",.<", ",.+"] {
        let mut app = test_app(source);
        app.interpreter.set_input(b"A!");
        app.advance(State::Running);
        app.advance(State::Running);
        if source.ends_with('<') {
            app.advance(State::Running);
        }
        let expected = if app.state == State::Running {
            State::Paused
        } else {
            app.state
        };
        let history = app.recent().copied().collect::<Vec<_>>();
        press(&mut app, KeyCode::Char('e'));
        app.editor.as_mut().unwrap().insert("あ\n語]");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.state, expected);
        assert_eq!(app.editor.as_ref().unwrap().cursor(), "あ\n語".len());
        for (w, h) in [(24, 8), (60, 18), (80, 24), (120, 40)] {
            let view = screen(&app, w, h);
            assert!(view.contains("2:2: unmatched ']'"));
            assert!(view.contains("PREVIOUS RUN"));
            assert!(view.contains("OUTPUT   1 B"));
        }
        for key in [
            KeyCode::Esc,
            KeyCode::Char('c'),
            KeyCode::Esc,
            KeyCode::Char('d'),
        ] {
            press(&mut app, key);
        }
        assert!(app.editor.is_none());
        assert_eq!(app.state, expected);
        assert_eq!(app.interpreter.program().source(), source);
        assert_eq!(app.interpreter.output(), b"A");
        assert_eq!(app.interpreter.unread_input(), b"!");
        assert_eq!(app.interpreter.memory(), b"A");
        assert_eq!(app.recent().copied().collect::<Vec<_>>(), history);
        press(&mut app, KeyCode::Left);
        assert!(app.interpreter.output().is_empty());
        press(&mut app, KeyCode::Left);
        assert_eq!(app.interpreter.unread_input(), b"A!");
    }
}

#[test]
fn only_changed_valid_drafts_restart_the_vm() {
    let mut app = test_app("+.");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('i'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.interpreter.total_step_count(), 1);
    press(&mut app, KeyCode::Char('e'));
    press(&mut app, KeyCode::Char('['));
    let apply = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);
    app.handle_key_event(apply);
    assert!(app.editor.as_ref().unwrap().error.is_some());
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Char(','));
    app.handle_key_event(apply);
    assert_eq!(app.interpreter.program().source(), ",+.");
    assert!(app.interpreter.program().reads_input());
    assert_eq!(app.state, State::Ready);
    assert_eq!(app.interpreter.memory(), &[0]);
    assert!(app.recent().next().is_none());
    assert!(app.step_back().is_err());
}

#[test]
fn invalid_startup_can_be_repaired_or_abandoned() {
    for discard in [false, true] {
        let mut app = test_app("");
        let error = Program::parse("語]".into()).unwrap_err();
        app.editor = Some(Editor::invalid_source("語]".into(), error));
        assert!(screen(&app, 80, 24).contains("Discard quits"));
        if !discard {
            press(&mut app, KeyCode::Char('['));
        }
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char(if discard { 'd' } else { 'a' }));
        assert_eq!(app.quit, discard);
        if !discard {
            assert_eq!(app.state, State::Ready);
            assert_eq!(app.interpreter.program().source(), "語[]");
        }
    }
}

#[test]
fn compact_playback_keeps_original_line_numbers_and_comments() {
    let program = Program::parse(include_str!("../../bf/termbf.bf").into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    for _ in 0..741 {
        app.advance(State::Paused);
    }
    for (width, height, expected) in [
        (80, 24, &[" 2", "›4", " 5"][..]),
        (60, 18, &["›4", " 5"][..]),
    ] {
        let text = screen(&app, width, height);
        for (i, label) in expected.iter().enumerate() {
            let row: String = text
                .chars()
                .skip((i + 1) * usize::from(width))
                .take(2)
                .collect();
            assert_eq!(row, *label);
        }
    }
    let mut app = test_app("first\n \t\ncomment\n\n+");
    let compact = screen(&app, 60, 18);
    assert!(compact.contains(" 3  comment"));
    assert!(compact.contains("›5  +"));
    press(&mut app, KeyCode::Char('e'));
    assert!(screen(&app, 80, 24).contains(" 4  "));
}

#[test]
fn first_output_and_rewind_keep_the_tape_and_output_in_place() {
    let program = Program::parse(include_str!("../../bf/termbf.bf").into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    for _ in 0..714 {
        app.advance(State::Paused);
    }
    for (width, height) in [(24, 8), (40, 10), (60, 18), (80, 24), (120, 40)] {
        app.resize(Size::new(width, height));
        let draw = |app: &App| screen(app, width, height);
        let waiting = "Waiting for output…";
        let before = draw(&app);
        assert!(before.contains(waiting));
        press(&mut app, KeyCode::Char('f'));
        assert!(!draw(&app).contains(waiting));
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Right);
        let after = draw(&app);
        assert!(!after.contains(waiting));
        let position = |text: &str, label: &str| text[..text.find(label).unwrap()].chars().count();
        for label in ["74", "OUTPUT"] {
            assert_eq!(position(&before, label), position(&after, label));
        }
        assert_eq!(after.chars().nth(position(&before, waiting)), Some('t'));
        press(&mut app, KeyCode::Left);
        app.motion.elapse(Duration::from_millis(200));
        assert_eq!(draw(&app), before);
    }
}

#[test]
fn help_keeps_actions_aligned_when_scrolling_to_the_longest_key() {
    let mut app = test_app("+");
    for (width, height) in [(24, 8), (40, 10), (60, 18), (80, 24), (120, 40)] {
        app.resize(Size::new(width, height));
        press(&mut app, KeyCode::Char('?'));
        let column = |text: &str, label: &str| {
            text[..text.find(label).unwrap()].chars().count() % usize::from(width)
        };
        let first = screen(&app, width, height);
        let x = column(&first, "Slower/faster");
        assert_eq!(column(&first, "HEX DEC ASCII"), x);
        for _ in 0..20 {
            press(&mut app, KeyCode::Down);
        }
        let last = screen(&app, width, height);
        assert!(last.contains("q/Ctrl+C"));
        assert_eq!(column(&last, "Quit"), x);
        assert!(last.contains("Esc Close"));
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn bars_undo_reverses_the_arrow_and_restores_the_committed_level() {
    let mut app = test_app("++++++++++++++++");
    app.view = View::Bars;
    for _ in 0..16 {
        press(&mut app, KeyCode::Right);
    }
    let forward = playback_frame(&app);
    assert_eq!(forward[(79, 12)].symbol(), "↑");
    press(&mut app, KeyCode::Left);
    let back = playback_frame(&app);
    assert_eq!(app.interpreter.memory(), &[15]);
    assert_eq!(back[(79, 12)].symbol(), "↓");
    assert_eq!(back[(79, 12)].fg, app.theme.add);
    assert_eq!(back[(40, 12)].symbol(), forward[(40, 12)].symbol());
    press(&mut app, KeyCode::Right);
    assert_eq!(playback_frame(&app), forward);
    press(&mut app, KeyCode::Left);
    app.motion.elapse(Duration::from_millis(200));
    let settled = playback_frame(&app);
    assert_eq!(settled[(79, 12)].symbol(), " ");
    assert_eq!(settled[(40, 12)].fg, app.theme.active);
}

#[test]
fn bars_rewind_distinguishes_wrapping_writes_and_input_at_the_endpoints() {
    let mut app = test_app("-,");
    app.view = View::Bars;
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    let input = playback_frame(&app);
    assert_eq!(input[(1, 15)].symbol(), "─");
    assert_eq!(input[(40, 5)].fg, app.theme.io);
    assert_eq!(input[(79, 5)].symbol(), " ");
    press(&mut app, KeyCode::Left);
    let wrap = playback_frame(&app);
    assert_eq!(wrap[(1, 5)].symbol(), "─");
    assert_eq!(wrap[(79, 15)].symbol(), "↻");
    assert!((5..=15).all(|y| wrap[(40, y)].symbol() == " "));
}

#[test]
fn bits_rewind_lights_the_highest_changed_bit_first_and_stops_on_replay() {
    let mut app = test_app("++++++++");
    app.view = View::Bits;
    for _ in 0..8 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::Left);
    assert_eq!(app.interpreter.memory(), &[7]);
    let start = playback_frame(&app);
    assert_eq!(start[(2, 9)].bg, app.theme.add);
    assert_eq!(start[(40, 10)].fg, app.theme.active);
    for y in 10..=12 {
        app.motion.elapse(Duration::from_millis(20));
        let frame = playback_frame(&app);
        assert_eq!(frame[(40, y)].fg, app.theme.flash);
        assert_eq!(frame[(40, 8)].bg, app.theme.panel);
    }
    press(&mut app, KeyCode::Right);
    assert_eq!(app.interpreter.memory(), &[8]);
    let replay = playback_frame(&app);
    assert_eq!(replay[(40, 9)].fg, app.theme.active);
    assert_eq!(replay[(2, 12)].bg, app.theme.add);
    press(&mut app, KeyCode::Left);
    app.motion.elapse(Duration::from_millis(200));
    assert_eq!(playback_frame(&app)[(40, 12)].fg, app.theme.active);
    assert!(!app.motion.active());
}

#[test]
fn bits_undoing_eof_restores_all_changed_bits_together() {
    let mut app = test_app(",,");
    app.interpreter.set_input(&[0x81]);
    app.view = View::Bits;
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    let frame = playback_frame(&app);
    assert_eq!(frame[(40, 7)].fg, app.theme.flash);
    assert_eq!(frame[(40, 14)].fg, app.theme.flash);
    assert_eq!(frame[(40, 8)].bg, app.theme.panel);
    assert_eq!(app.interpreter.input_pos(), 1);
}

#[test]
fn monochrome_packed_bits_show_the_committed_value_during_flashes() {
    let mut app = test_app("++++");
    app.monochrome = true;
    app.resize(Size::new(60, 18));
    press(&mut app, KeyCode::Char('m'));
    let x = app.tape_window(60).center(0).unwrap() as usize;
    for expected in ['▄', '▀', '█', ' '] {
        press(&mut app, KeyCode::Right);
        let flash = screen(&app, 60, 18);
        assert_eq!(flash.chars().nth(9 * 60 + x), Some(expected));
        app.motion.elapse(Duration::from_secs(1));
        assert_eq!(flash, screen(&app, 60, 18));
    }
}

#[test]
fn changing_views_during_output_rewinds_to_the_same_settled_frame() {
    let program = Program::parse(include_str!("../../bf/termbf.bf").into()).unwrap();
    let mut app = App::new(
        Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap(),
        false,
    );
    for _ in 0..714 {
        app.advance(State::Paused);
    }
    for (width, height) in [(24, 8), (40, 10), (60, 18), (80, 24), (120, 40)] {
        app.resize(Size::new(width, height));
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut draw = |app: &App| {
            terminal.draw(|frame| ui::render(frame, app)).unwrap();
            terminal.backend().buffer().clone()
        };
        for monochrome in [false, true] {
            app.monochrome = monochrome;
            let before = draw(&app);
            press(&mut app, KeyCode::Right);
            for view in [
                View::Bits,
                View::Tape,
                View::Heatmap,
                View::Bars,
                View::Trace,
            ] {
                press(&mut app, KeyCode::Char('m'));
                app.motion.elapse(Duration::from_millis(40));
                assert_eq!(app.view, view);
                assert!(app.motion.active());
                let frame = draw(&app);
                let output_y = height - 1 - ui::output_height(app.size, &app);
                assert_eq!(frame[(1, output_y)].symbol(), "t");
            }
            press(&mut app, KeyCode::Left);
            assert!(app.interpreter.output().is_empty());
            app.motion.elapse(Duration::from_millis(200));
            assert_eq!(draw(&app), before);
        }
    }
}

#[test]
fn hjkl_follow_the_active_screen() {
    use KeyCode::Char;
    let mut app = test_app("++");
    app.startup = Some(0);
    press(&mut app, Char('j'));
    assert_eq!(app.startup, Some(1));
    press(&mut app, Char('k'));
    assert_eq!(app.startup, Some(0));
    app.startup = None;
    press(&mut app, Char(' '));
    press(&mut app, Char('l'));
    assert_eq!(app.state, State::Paused);
    assert_eq!(app.interpreter.total_step_count(), 1);
    press(&mut app, Char('h'));
    assert_eq!(app.state, State::Ready);
    press(&mut app, Char('j'));
    assert_eq!(app.speed.rate(), 4);
    press(&mut app, Char('k'));
    assert_eq!(app.speed.rate(), 16);
    app.resize(Size::new(24, 8));
    press(&mut app, Char('?'));
    press(&mut app, Char('j'));
    assert_eq!(app.help_scroll, Some(1));
    press(&mut app, Char('k'));
    assert_eq!(app.help_scroll, Some(0));
    assert_eq!(app.speed.rate(), 16);
}

#[test]
fn playback_help_stays_right_aligned_across_states_and_widths() {
    let mut app = test_app("++");
    for (key, quit_width) in [
        (None, 28),
        (Some(' '), 29),
        (Some('l'), 30),
        (Some('l'), 30),
    ] {
        if let Some(ch) = key {
            press(&mut app, KeyCode::Char(ch));
        }
        for width in 24..=120 {
            let row = footer(&app, width, 8);
            assert!(row.ends_with("  ? Help "), "{width}: {row}");
            assert_eq!(row.contains("q Quit"), width >= quit_width);
        }
        if app.state == State::Paused {
            let row = footer(&app, 84, 8);
            assert!(row.contains("Space Resume  h Back  l Step"));
            assert!(row.contains("f Focus"));
            assert!(!row.contains("e Edit"));
        }
    }
    press(&mut app, KeyCode::Char('?'));
    assert!(screen(&app, 40, 24).contains("r/Enter"));
}
