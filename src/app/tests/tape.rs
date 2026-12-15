use super::*;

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
