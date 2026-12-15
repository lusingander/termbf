use super::*;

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
fn left_retraces_echo_input_branches_and_output_from_done() {
    let mut app = test_app(include_str!("../../../bf/echo.bf"));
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
