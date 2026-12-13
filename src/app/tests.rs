mod event_loop;

use super::*;

use crate::{interpreter::DEFAULT_CELLS, program::Program};
use ratatui::backend::TestBackend;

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

#[test]
fn right_pauses_and_steps_once_then_space_replays_from_done() {
    let mut app = test_app("+.");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.state, State::Paused);
    assert_eq!(app.interpreter.total_step_count(), 1);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.state, State::Done);
    assert_eq!(app.interpreter.output(), &[1]);
    assert!(screen(&app, 80, 24).contains("DONE   2 steps   16/s"));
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
        KeyCode::Tab,
        KeyCode::Char('e'),
        KeyCode::Char('q'),
        KeyCode::Char(' '),
        KeyCode::Char('r'),
        KeyCode::Right,
        KeyCode::Esc,
    ] {
        press(&mut app, key);
    }
    assert_eq!(app.interpreter.unread_input(), b"q r");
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
        assert_eq!(app.history.recent().next_back(), Some(&event));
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
    assert_eq!(app.step_back().unwrap().pc_before, 0);
    assert_eq!(app.state, State::Ready);
    assert_eq!(app.interpreter.memory(), &[0]);
    assert_eq!(app.step_back(), Err("At start of program"));

    let mut app = test_app("<");
    app.advance(State::Paused);
    assert_eq!(app.step_back(), Err("At start of program"));
    assert!(matches!(app.state, State::Error(_)));
}

#[test]
fn default_history_keeps_ten_thousand_undos_and_recent_events() {
    let mut app = test_app("+[]");
    for _ in 0..10_100 {
        app.advance(State::Running);
    }
    for _ in 0..10_000 {
        app.step_back().unwrap();
    }
    assert_eq!(app.state, State::Paused);
    assert_eq!(app.step_back(), Err("History limit reached"));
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
    app.advance(State::Paused);
    assert_eq!(app.interpreter.output(), b"t");
    let event = app.step_back().unwrap();
    assert_eq!(app.interpreter.total_step_count(), 714);
    assert_eq!(app.interpreter.current_ptr(), 6);
    assert!(app.interpreter.output().is_empty());
    assert!(app.history.recent().eq(&recent));
    app.advance(State::Paused);
    assert_eq!(app.history.recent().next_back(), Some(&event));
    assert_eq!(app.interpreter.output(), b"t");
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
            assert!(view.contains(&format!("{ptr:02}")));
            assert!(view.contains(&format!("Output ({} B)", output.len())));
            assert!(view.contains(&format!("│ {output} ")));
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
        KeyCode::Tab,
        KeyCode::Char('e'),
        KeyCode::Char('あ'),
        KeyCode::Esc,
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
            app.selected = SelectItem::Step;
            app.handle_key_event(enter);
            app.handle_key_event(enter);
        }
        assert!(matches!(app.state, State::Error(_)));
        assert_eq!(app.selected, SelectItem::Reset);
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
    use ratatui::style::Color;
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
            ("+", Color::Yellow),
            ("+", Color::Yellow),
            (">", Color::Red),
        ] {
            terminal.draw(|frame| ui::render(frame, &app)).unwrap();
            let cells = terminal.backend().buffer().content();
            assert!(cells.iter().any(|c| c.symbol() == symbol && c.bg == color));
            assert_eq!(cells.iter().filter(|c| c.symbol() == "…").count(), 2);
            press(&mut app, KeyCode::Right);
        }
    }
}
