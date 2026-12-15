use super::*;

fn footer(app: &App, width: u16, height: u16) -> String {
    screen(app, width, height)
        .chars()
        .skip(usize::from(height - 1) * usize::from(width))
        .collect()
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
fn compact_playback_keeps_original_line_numbers_and_comments() {
    let program = Program::parse(include_str!("../../../bf/termbf.bf").into()).unwrap();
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
