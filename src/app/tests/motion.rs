use super::*;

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
