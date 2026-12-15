use super::*;

#[test]
fn all_views_agree_at_step_579_across_terminal_sizes() {
    let program = Program::parse(include_str!("../../../bf/termbf.bf").into()).unwrap();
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
    let program = Program::parse(include_str!("../../../bf/termbf.bf").into()).unwrap();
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
