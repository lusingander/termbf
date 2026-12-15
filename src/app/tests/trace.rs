use super::*;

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
