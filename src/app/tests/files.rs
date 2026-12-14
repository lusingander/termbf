use super::*;
use KeyCode::*;
use std::{fs, path::Path};

fn ctrl(app: &mut App, ch: char) {
    app.handle_key_event(KeyEvent::new(Char(ch), KeyModifiers::CONTROL));
}

fn enter_path(app: &mut App, path: &Path) {
    for ch in path.to_str().unwrap().chars() {
        press(app, Char(ch));
    }
    press(app, Enter);
}

#[test]
fn editor_header_keeps_the_filename_tail_and_draft_location() {
    let mut app = test_app("+.");
    press(&mut app, Char('e'));
    press(&mut app, Char('['));
    app.document.name = format!("{}例.bf", "長".repeat(50));
    for width in [24, 40, 60, 80, 120] {
        let heading = header(&app, width);
        assert!(heading.ends_with("draft  1:2 "));
        assert!(heading.contains('*'));
        if width >= 40 {
            assert!(heading.contains("EDIT SOURCE  …"));
            assert!(heading.replace(' ', "").contains("例.bf*"));
        }
    }
}

#[test]
fn saving_a_draft_never_applies_it_or_rewinds_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ソース.bf");
    let mut app = test_app("+.");
    press(&mut app, Right);
    press(&mut app, Right);
    press(&mut app, Char('e'));
    press(&mut app, Char('['));
    ctrl(&mut app, 's');
    enter_path(&mut app, &path);
    assert_eq!(fs::read_to_string(&path).unwrap(), "[+.");
    assert!(!app.dirty());
    assert_eq!(app.interpreter.program().source(), "+.");
    assert_eq!(app.state, State::Done);
    assert_eq!(app.interpreter.output(), &[1]);
    ctrl(&mut app, 'z');
    assert!(app.dirty());
    press(&mut app, Esc);
    assert!(app.editor.is_none());
    press(&mut app, Left);
    assert!(app.interpreter.output().is_empty());
    assert_eq!(app.interpreter.total_step_count(), 1);
    press(&mut app, Char('q'));
    assert!(screen(&app, 24, 8).contains("UNSAVED SOURCE"));
    assert!(screen(&app, 24, 8).contains("s Save d Drop Esc Back"));
    press(&mut app, Char('s'));
    assert!(screen(&app, 24, 8).contains("OVERWRITE AND QUIT?"));
    press(&mut app, Esc);
    assert!(!app.quit && app.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "[+.");
    ctrl(&mut app, 'c');
    press(&mut app, Char('s'));
    press(&mut app, Char('y'));
    assert!(app.quit);
    assert_eq!(fs::read_to_string(&path).unwrap(), "+.");
}

#[test]
fn failed_save_and_cancelled_or_invalid_reload_preserve_draft_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.bf");
    let mut app = test_app("+.");
    press(&mut app, Right);
    press(&mut app, Char('e'));
    press(&mut app, Char('-'));
    ctrl(&mut app, 's');
    enter_path(&mut app, &dir.path().join("missing/file.bf"));
    assert!(screen(&app, 80, 24).contains("Save failed"));
    assert!(app.document.path.is_none());
    press(&mut app, Esc);
    app.document = Document::save(&path, "+.", false).unwrap();
    for cancel in [true, false] {
        fs::write(&path, if cancel { "-" } else { "]" }).unwrap();
        ctrl(&mut app, 'r');
        assert!(screen(&app, 40, 10).contains("DISCARD AND RELOAD?"));
        press(&mut app, if cancel { Esc } else { Char('d') });
        if !cancel {
            assert!(screen(&app, 80, 24).contains("1:1: unmatched"));
        }
        assert_eq!(app.document.saved, "+.");
        assert_eq!(app.editor.as_ref().unwrap().text, "-+.");
        assert_eq!(app.interpreter.memory(), &[1]);
        assert_eq!(app.recent().count(), 1);
    }
    fs::write(path, ",.").unwrap();
    ctrl(&mut app, 'r');
    press(&mut app, Char('d'));
    assert!(!app.dirty() && app.editor.is_none() && app.interpreter.program().reads_input());
    assert_eq!(app.interpreter.program().source(), ",.");
    assert_eq!(app.interpreter.memory(), &[0]);
    assert_eq!(app.recent().count(), 0);
}

#[test]
fn unsaved_source_survives_cancelled_quit_and_failed_save_on_exit() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_app("+.");
    for key in [Char('e'), Char('+'), Esc, Char('a'), Char(' '), Char('q')] {
        press(&mut app, key);
    }
    assert_eq!(app.state, State::Paused);
    press(&mut app, Esc);
    assert!(!app.quit && app.dirty());
    press(&mut app, Char('q'));
    press(&mut app, Char('s'));
    enter_path(&mut app, &dir.path().join("missing/file"));
    press(&mut app, Esc);
    assert!(!app.quit && app.dirty());
    assert_eq!(app.interpreter.program().source(), "++.");
    press(&mut app, Char('q'));
    press(&mut app, Char('d'));
    assert!(app.quit);
}

fn start_menu() -> App {
    let mut app = test_app("");
    app.startup = Some(0);
    app
}

#[test]
fn new_source_can_be_applied_run_saved_and_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new file.bf");
    let mut app = start_menu();
    for key in [
        Char('n'),
        Char('+'),
        Char('.'),
        Esc,
        Char('a'),
        Right,
        Right,
    ] {
        press(&mut app, key);
    }
    assert!(app.dirty());
    assert_eq!(app.state, State::Done);
    assert_eq!(app.interpreter.output(), &[1]);
    ctrl(&mut app, 's');
    assert!(screen(&app, 24, 8).contains("SAVE AS"));
    enter_path(&mut app, &path);
    assert!(!app.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "+.");
    assert_eq!(app.recent().count(), 2);
    ctrl(&mut app, 'r');
    assert_eq!(app.state, State::Ready);
    assert_eq!(app.interpreter.program().source(), "+.");
    assert!(app.interpreter.output().is_empty());
    assert_eq!(app.recent().count(), 0);
}

#[test]
fn samples_are_detached_and_always_ask_for_a_destination() {
    for (i, (name, text)) in startup::SAMPLES.iter().enumerate() {
        let mut app = start_menu();
        for (w, h) in [(24, 8), (40, 10), (60, 18), (120, 40)] {
            let menu = screen(&app, w, h);
            for label in ["New source", "Open file", name, "q Quit"] {
                assert!(menu.contains(label), "{w}x{h}: {menu}");
            }
        }
        press(&mut app, Char((b'1' + i as u8) as char));
        assert_eq!(app.state, State::Ready);
        assert_eq!(app.interpreter.program().source(), *text);
        assert!(app.document.path.is_none() && !app.dirty());
        ctrl(&mut app, 's');
        assert!(matches!(app.dialog, Some(Dialog::Path(Action::Save, _))));
    }
}

#[test]
fn open_menu_recovers_from_a_missing_path_and_locates_parse_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.bf");
    let mut app = start_menu();
    press(&mut app, Down);
    press(&mut app, Enter);
    enter_path(&mut app, &path);
    assert!(screen(&app, 80, 24).contains("Open failed"));
    assert!(app.startup.is_some());
    fs::write(&path, "語]").unwrap();
    press(&mut app, Enter);
    assert!(app.startup.is_none());
    assert!(screen(&app, 80, 24).contains("1:2: unmatched"));
    press(&mut app, Char('['));
    press(&mut app, Esc);
    press(&mut app, Char('a'));
    assert!(app.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "語]");
    assert_eq!(app.interpreter.program().source(), "語[]");
}

#[test]
fn a_failed_overwrite_can_be_retried_at_a_new_path() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("original.bf");
    let mut app = test_app("+.");
    app.document = Document::save(&old, "+.", false).unwrap();
    fs::remove_file(&old).unwrap();
    fs::create_dir(&old).unwrap();
    ctrl(&mut app, 's');
    press(&mut app, Char('y'));
    assert!(screen(&app, 80, 24).contains("Save failed"));
    assert_eq!(app.document.path.as_ref(), Some(&old));
    press(&mut app, Char('2'));
    press(&mut app, Enter);
    assert!(old.is_dir());
    assert_eq!(app.document.path, Some(dir.path().join("original.bf2")));
    assert!(!app.dirty());
}

#[test]
fn startup_marks_the_selected_sample_even_without_section_headings() {
    let mut app = start_menu();
    press(&mut app, Down);
    press(&mut app, Down);
    for (width, height) in [(24, 8), (24, 9), (40, 10), (60, 18), (80, 24), (120, 40)] {
        let menu = screen(&app, width, height);
        assert_eq!(menu.matches('›').count(), 1);
        assert!(menu.contains("›  1 termbf.bf"));
        assert_eq!(menu.contains("FILES"), height >= 10);
        assert_eq!(menu.contains("SAMPLES"), height >= 9);
        assert!(menu.contains("q Quit"));
    }
}

#[test]
fn file_prompts_keep_padding_cancel_and_the_end_of_unicode_paths() {
    use ratatui::style::Modifier;
    let path = format!("{}例é👩‍💻.bf", "長".repeat(45));
    for (width, height) in [(24, 8), (40, 10), (60, 18), (80, 24), (120, 40)] {
        let mut app = test_app("+");
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        for (dialog, action) in [
            (Dialog::Path(Action::Save, path.clone()), "Enter Save"),
            (
                Dialog::Overwrite(Action::Save, path.clone().into()),
                "y Overwrite",
            ),
        ] {
            app.dialog = Some(dialog);
            terminal.draw(|f| ui::render(f, &app)).unwrap();
            let backend = terminal.backend();
            let buf = backend.buffer();
            let row = |y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>();
            let top = (height - 7) / 2;
            for i in [0, 2, 4, 6] {
                assert!(row(top + i).trim().is_empty());
            }
            let target = row(top + 3);
            assert!(target.contains('…'));
            assert!(target.replace(' ', "").ends_with("例é👩‍💻.bf"));
            let keys = row(top + 5);
            assert!(keys.contains(action) && keys.contains("Esc Cancel"));
            assert_eq!(
                backend.cursor_visible(),
                matches!(app.dialog, Some(Dialog::Path(..)))
            );
            if backend.cursor_visible() {
                let cursor = backend.cursor_position();
                assert_eq!(cursor.y, top + 3);
                assert_eq!(buf[cursor].symbol(), " ");
            }
            assert!(buf[(1, height - 1)].modifier.contains(Modifier::DIM));
            press(&mut app, Esc);
            assert!(app.dialog.is_none());
        }
    }
}

#[test]
fn reload_clears_the_previous_runs_rewind_notice() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_app("+");
    app.document = Document::save(&dir.path().join("run.bf"), "+", false).unwrap();
    press(&mut app, Left);
    assert!(app.rewind_notice.is_some());
    ctrl(&mut app, 'r');
    assert!(app.rewind_notice.is_none());
}
