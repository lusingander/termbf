use super::*;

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
