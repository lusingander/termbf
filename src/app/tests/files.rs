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
fn saving_a_draft_never_applies_it_or_rewinds_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ソース.bf");
    let mut app = test_app("+.");
    press(&mut app, Right);
    press(&mut app, Right);
    press(&mut app, Char('e'));
    press(&mut app, Char('['));
    assert!(screen(&app, 80, 24).contains("draft *"));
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
    assert!(screen(&app, 24, 8).contains("Unsaved source"));
    press(&mut app, Char('s'));
    assert!(screen(&app, 24, 8).contains("Overwrite file?"));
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
        assert!(screen(&app, 40, 10).contains("Discard and reload?"));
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
    assert!(!app.dirty() && app.editor.is_none() && app.reads_input);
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
