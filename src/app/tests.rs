mod editor;
mod event_loop;
mod files;
mod heatmap;
mod history;
mod layout;
mod motion;
mod tape;
mod trace;
mod views;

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
