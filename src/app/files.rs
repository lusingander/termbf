use std::path::PathBuf;

use ratatui::crossterm::event::KeyCode;
use unicode_segmentation::UnicodeSegmentation;

use super::{App, Document, Program, Target};

#[derive(Clone, Copy)]
pub enum Action {
    Open,
    Save,
    SaveAndQuit,
}

pub enum Dialog {
    Path(Action, String),
    Overwrite(Action, PathBuf),
    Reload,
    Quit,
}

impl App {
    fn source_text(&self) -> &str {
        self.editor
            .as_ref()
            .filter(|draft| draft.target == Target::Source)
            .map_or_else(|| self.interpreter.program().source(), |draft| &draft.text)
    }

    pub fn dirty(&self) -> bool {
        self.source_text() != self.document.saved
    }

    pub(super) fn request_quit(&mut self) {
        if self.dirty() {
            self.pause();
            self.dialog = Some(Dialog::Quit);
        } else {
            self.quit = true;
        }
    }

    pub(super) fn save(&mut self, action: Action) {
        self.pause();
        match self.document.path.clone() {
            Some(path) => self.save_to(action, path, false),
            None => self.dialog = Some(Dialog::Path(action, String::new())),
        }
    }

    fn save_to(&mut self, action: Action, path: PathBuf, overwrite: bool) {
        if !overwrite && path.is_symlink() {
            self.message = Some("Cannot replace a symbolic link".into());
            return;
        }
        if !overwrite && path.exists() {
            self.dialog = Some(Dialog::Overwrite(action, path));
            return;
        }
        match Document::save(&path, self.source_text(), overwrite) {
            Ok(document) => {
                self.document = document;
                self.quit = matches!(action, Action::SaveAndQuit);
                self.message = Some(format!("Saved {}", self.document.name));
            }
            Err(error) => {
                self.message = Some(format!("Save failed: {error}"));
                if self.document.path.is_none() {
                    self.dialog = Some(Dialog::Path(action, path.to_string_lossy().into_owned()));
                }
            }
        }
    }

    pub(super) fn request_reload(&mut self) {
        self.pause();
        if self.document.path.is_none() {
            self.message = Some("Save to a file first".into());
        } else if self.dirty() || self.editor.is_some() {
            self.dialog = Some(Dialog::Reload);
        } else {
            self.reload();
        }
    }

    fn reload(&mut self) {
        let path = self.document.path.clone().unwrap();
        let document = match Document::open(path) {
            Ok(doc) => doc,
            Err(error) => {
                self.message = Some(format!("Reload failed: {error}"));
                return;
            }
        };
        let program = match Program::parse(document.saved.clone()) {
            Ok(program) => program,
            Err(error) => {
                self.message = Some(format!("Reload failed: {error}"));
                return;
            }
        };
        self.document = document;
        self.editor = None;
        self.install_program(program);
        self.message = Some(format!("Reloaded {}", self.document.name));
    }

    pub(super) fn install_program(&mut self, program: Program) {
        self.reads_input = program.reads_input();
        self.interpreter.set_program(program);
        self.reset_views();
    }

    pub(super) fn dialog_key(&mut self, code: KeyCode) {
        use KeyCode::*;
        let dialog = self.dialog.take().unwrap();
        if code == Esc {
            return;
        }
        match (dialog, code) {
            (Dialog::Quit, Char('s')) => self.save(Action::SaveAndQuit),
            (Dialog::Quit, Char('d')) => self.quit = true,
            (Dialog::Reload, Char('d')) => self.reload(),
            (Dialog::Overwrite(action, path), Char('y')) => self.save_to(action, path, true),
            (Dialog::Path(action, mut text), code) => {
                match code {
                    Enter if !text.is_empty() => {
                        return match action {
                            Action::Open => self.open_path(text),
                            _ => self.save_to(action, text.into(), false),
                        };
                    }
                    Backspace => {
                        if let Some((i, _)) = text.grapheme_indices(true).next_back() {
                            text.truncate(i);
                        }
                    }
                    Char(c) if !c.is_control() => text.push(c),
                    _ => {}
                }
                self.dialog = Some(Dialog::Path(action, text));
            }
            (_, Char('c' | 'n')) => {}
            (dialog, _) => self.dialog = Some(dialog),
        }
    }
}
