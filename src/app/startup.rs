use std::path::PathBuf;

use super::{
    Action, App, Dialog, Document, Editor, KeyCode, KeyEvent, Program, Target, key_code_char,
};

pub const SAMPLES: [(&str, &str); 4] = [
    ("termbf.bf", include_str!("../../bf/termbf.bf")),
    ("hello.bf", include_str!("../../bf/hello.bf")),
    ("hello2.bf", include_str!("../../bf/hello2.bf")),
    ("echo.bf", include_str!("../../bf/echo.bf")),
];

impl App {
    pub fn open_document(&mut self, document: Document) {
        self.startup = None;
        match Program::parse(document.saved.clone()) {
            Ok(program) => self.install_program(program),
            Err(error) => {
                self.editor = Some(Editor::invalid_source(document.saved.clone(), error));
            }
        }
        self.document = document;
    }

    pub(super) fn open_path(&mut self, path: String) {
        match Document::open(PathBuf::from(&path)) {
            Ok(document) => self.open_document(document),
            Err(error) => {
                self.message = Some(format!("Open failed: {error}"));
                self.dialog = Some(Dialog::Path(Action::Open, path));
            }
        }
    }

    pub(super) fn startup_key(&mut self, key: KeyEvent, selected: usize) {
        use KeyCode::*;
        let count = SAMPLES.len() + 2;
        if matches!(key, key_code_char!('c', Ctrl) | key_code_char!('q')) {
            self.quit = true;
            return;
        }
        let choice = match key.code {
            Up => {
                self.startup = Some((selected + count - 1) % count);
                return;
            }
            Down => {
                self.startup = Some((selected + 1) % count);
                return;
            }
            Char('n') => 0,
            Char('o') => 1,
            Char(c @ '1'..='4') => c as usize - '1' as usize + 2,
            Enter => selected,
            _ => return,
        };
        match choice {
            0 => {
                self.startup = None;
                self.editor = Some(Editor::new(Target::Source, String::new()));
            }
            1 => self.dialog = Some(Dialog::Path(Action::Open, String::new())),
            i => {
                let (name, source) = SAMPLES[i - 2];
                self.open_document(Document::detached(name, source));
            }
        }
    }
}
