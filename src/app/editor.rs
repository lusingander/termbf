use std::ops::Range;

use crate::program::ParseError;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Source,
    Input,
}

#[derive(Clone, Copy, Default)]
struct Selection {
    anchor: usize,
    head: usize,
}

struct Edit {
    start: usize,
    removed: String,
    inserted: String,
    before: Selection,
    after: Selection,
}

pub struct Editor {
    pub target: Target,
    pub text: String,
    pub confirm: bool,
    pub initial: bool,
    pub error: Option<String>,
    selection: Selection,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    preferred_column: Option<usize>,
}

pub(crate) fn display(glyph: &str) -> &str {
    match glyph {
        "\t" => "→",
        _ if glyph.chars().any(char::is_control) || glyph.width() == 0 => "�",
        _ => glyph,
    }
}

impl Editor {
    pub fn new(target: Target, text: String) -> Self {
        Self {
            target,
            text,
            confirm: false,
            initial: false,
            error: None,
            selection: Selection::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            preferred_column: None,
        }
    }

    pub fn invalid_source(text: String, error: ParseError) -> Self {
        let mut draft = Self::new(Target::Source, text);
        draft.initial = true;
        draft.report(error);
        draft
    }

    pub fn report(&mut self, error: ParseError) {
        self.confirm = false;
        self.seek(error.position.bytes().start);
        self.error = Some(error.to_string());
    }

    pub fn cursor(&self) -> usize {
        self.selection.head
    }

    pub fn selected(&self) -> Range<usize> {
        let Selection { anchor, head } = self.selection;
        anchor.min(head)..anchor.max(head)
    }

    fn left(&self) -> usize {
        self.text[..self.cursor()]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn right(&self) -> usize {
        self.cursor()
            + self.text[self.cursor()..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn line(&self, pos: usize) -> Range<usize> {
        let start = self.text[..pos].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[pos..]
            .find('\n')
            .map_or(self.text.len(), |i| pos + i);
        start..end - usize::from(end < self.text.len() && self.text[..end].ends_with('\r'))
    }

    fn vertical(&mut self, up: bool) -> usize {
        let line = self.line(self.cursor());
        let col = *self.preferred_column.get_or_insert_with(|| {
            self.text[line.start..self.selection.head]
                .graphemes(true)
                .map(|g| display(g).width())
                .sum()
        });
        let next = if up && line.start > 0 {
            self.line(line.start - 1)
        } else if !up && line.end < self.text.len() {
            self.line(line.end + self.text[line.end..].find('\n').unwrap() + 1)
        } else {
            return self.cursor();
        };
        let mut width = 0;
        for (offset, glyph) in self.text[next.clone()].grapheme_indices(true) {
            width += display(glyph).width();
            if width > col {
                return next.start + offset;
            }
        }
        next.end
    }

    pub fn seek(&mut self, pos: usize) {
        self.selection = Selection {
            anchor: pos,
            head: pos,
        };
        self.preferred_column = None;
    }

    pub fn insert(&mut self, text: &str) {
        self.replace(self.selected(), text);
    }

    fn replace(&mut self, range: Range<usize>, text: &str) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let start = range.start;
        let before = self.selection;
        let removed = self.text[range.clone()].to_owned();
        self.text.replace_range(range, text);
        // Inserting a base before a combining mark can join two graphemes.
        let end = start + text.len();
        let cursor = self
            .text
            .grapheme_indices(true)
            .find(|(i, _)| *i >= end)
            .map_or(self.text.len(), |(i, _)| i);
        self.seek(cursor);
        self.undo.push(Edit {
            start,
            removed,
            inserted: text.to_owned(),
            before,
            after: self.selection,
        });
        self.redo.clear();
        self.error = None;
    }

    fn replay(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(edit) = from.pop() else { return };
        let (old, new, selection) = if redo {
            (&edit.removed, &edit.inserted, edit.after)
        } else {
            (&edit.inserted, &edit.removed, edit.before)
        };
        self.text
            .replace_range(edit.start..edit.start + old.len(), new);
        self.selection = selection;
        self.error = None;
        to.push(edit);
    }

    pub fn key(&mut self, key: KeyEvent, clipboard: &mut String) {
        use KeyCode::*;
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if !matches!(key.code, Up | Down) {
            self.preferred_column = None;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                Char('a') => {
                    self.selection = Selection {
                        anchor: 0,
                        head: self.text.len(),
                    }
                }
                Char('c' | 'x') if !self.selected().is_empty() => {
                    *clipboard = self.text[self.selected()].to_owned();
                    if key.code == Char('x') {
                        self.insert("");
                    }
                }
                Char('v') if !clipboard.is_empty() => self.insert(clipboard),
                Char('z' | 'Z') => self.replay(shift || key.code == Char('Z')),
                Char('y') => self.replay(true),
                _ => {}
            }
            return;
        }
        let range = self.selected();
        let pos = match key.code {
            Left if !shift && !range.is_empty() => range.start,
            Right if !shift && !range.is_empty() => range.end,
            Left => self.left(),
            Right => self.right(),
            Home => self.line(self.cursor()).start,
            End => self.line(self.cursor()).end,
            Up | Down => self.vertical(key.code == Up),
            Backspace | Delete if !range.is_empty() => return self.insert(""),
            Backspace => return self.replace(self.left()..self.cursor(), ""),
            Delete => return self.replace(self.cursor()..self.right(), ""),
            Enter => return self.insert("\n"),
            Tab => return self.insert("\t"),
            Char(c) if !c.is_control() => return self.insert(c.encode_utf8(&mut [0; 4])),
            _ => return,
        };
        self.selection.head = pos;
        if !shift {
            self.selection.anchor = pos;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;

    #[test]
    fn selection_and_history_preserve_graphemes_and_line_endings() {
        let mut draft = Editor::new(Target::Input, String::new());
        let mut clipboard = String::new();
        draft.insert("あe\u{301}\r\n👩‍💻");
        for (key, modifier) in [
            (Up, KeyModifiers::NONE),
            (Right, KeyModifiers::SHIFT),
            (Right, KeyModifiers::SHIFT),
            (Char('x'), KeyModifiers::CONTROL),
        ] {
            draft.key(KeyEvent::new(key, modifier), &mut clipboard);
        }
        assert_eq!(clipboard, "e\u{301}\r\n");
        assert_eq!(draft.text, "あ👩‍💻");
        draft.replay(false);
        assert_eq!(&draft.text[draft.selected()], clipboard);
        draft.replay(true);
        draft.key(
            KeyEvent::new(Char('v'), KeyModifiers::CONTROL),
            &mut clipboard,
        );
        assert_eq!(draft.text, "あe\u{301}\r\n👩‍💻");
        draft.replay(false);
        draft.insert("!");
        draft.replay(true);
        assert_eq!(draft.text, "あ!👩‍💻");
    }
}
