use std::fmt::Write;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

enum Piece<'a> {
    Text(&'a str),
    Escape(u8),
    Break,
}

impl Piece<'_> {
    fn width(&self) -> usize {
        match self {
            Self::Text(s) => s.width(),
            Self::Escape(_) => 4,
            Self::Break => 0,
        }
    }

    fn append(&self, line: &mut String) {
        match self {
            Self::Text(s) => line.push_str(s),
            Self::Escape(b) => write!(line, "\\x{b:02X}").unwrap(),
            Self::Break => {}
        }
    }
}

// Each piece starts at a byte offset and occupies a whole number of terminal cells.
fn visit(bytes: &[u8], mut emit: impl FnMut(usize, Piece<'_>)) {
    let mut offset = 0;
    for chunk in bytes.utf8_chunks() {
        for glyph in chunk.valid().graphemes(true) {
            if glyph.chars().any(char::is_control) {
                for byte in glyph.bytes() {
                    emit(
                        offset,
                        if byte == b'\n' {
                            Piece::Break
                        } else {
                            Piece::Escape(byte)
                        },
                    );
                    offset += 1;
                }
            } else {
                emit(offset, Piece::Text(glyph));
                offset += glyph.len();
            }
        }
        for &byte in chunk.invalid() {
            emit(offset, Piece::Escape(byte));
            offset += 1;
        }
    }
}

pub(super) fn input_preview(bytes: &[u8], width: usize) -> String {
    let mut line = String::new();
    let mut remaining = width;
    visit(&bytes[..bytes.len().min(width * 4 + 64)], |_, piece| {
        let piece = if matches!(piece, Piece::Break) {
            Piece::Escape(b'\n')
        } else {
            piece
        };
        if piece.width() <= remaining {
            piece.append(&mut line);
        }
        remaining = remaining.saturating_sub(piece.width());
    });
    line
}

// Store offsets, not copies of output. The VM limits output to 16 MiB.
pub struct OutputView {
    starts: Vec<u32>,
    width: usize,
    anchor: Option<u32>,
}

impl OutputView {
    pub fn new() -> Self {
        Self {
            starts: vec![0],
            width: 0,
            anchor: None,
        }
    }

    pub fn update(&mut self, bytes: &[u8], width: u16) {
        let columns = usize::from(width.saturating_sub(2)).max(4);
        if self.width != columns {
            self.width = columns;
            self.starts.truncate(1);
        } else {
            // An appended/removed byte may change the preceding partial UTF-8
            // sequence and pull a newly completed glyph onto the previous row.
            let stable = bytes.len().saturating_sub(4);
            while self.starts.len() > 1 && self.starts.last().copied().unwrap() as usize >= stable {
                self.starts.pop();
            }
        }
        let start = *self.starts.last().unwrap() as usize;
        let mut used = 0;
        visit(&bytes[start..], |offset, piece| {
            if matches!(piece, Piece::Break) {
                self.starts.push((start + offset + 1) as u32);
                used = 0;
            } else {
                let size = piece.width();
                if used + size > columns {
                    self.starts.push((start + offset) as u32);
                    used = 0;
                }
                used += size;
            }
        });
    }

    fn top(&self, height: usize) -> usize {
        let tail = self.starts.len().saturating_sub(height);
        self.anchor.map_or(tail, |offset| {
            (self.starts.partition_point(|&v| v <= offset) - 1).min(tail)
        })
    }

    pub fn page(&mut self, height: u16, down: bool) {
        let height = usize::from(height);
        let top = self.top(height);
        let next = if down {
            top + height
        } else {
            top.saturating_sub(height)
        };
        let tail = self.starts.len().saturating_sub(height);
        self.anchor = (next < tail).then(|| self.starts[next]);
    }

    pub fn end(&mut self) {
        self.anchor = None;
    }

    pub fn can_scroll(&self, height: u16) -> bool {
        self.starts.len() > usize::from(height)
    }

    pub fn following(&self) -> bool {
        self.anchor.is_none()
    }

    pub fn lines(&self, bytes: &[u8], height: u16) -> Vec<String> {
        let height = usize::from(height);
        let first = self.top(height);
        (first..(first + height).min(self.starts.len()))
            .map(|row| {
                let start = self.starts[row] as usize;
                let end = self
                    .starts
                    .get(row + 1)
                    .map_or(bytes.len(), |&n| n as usize);
                let mut line = String::from(" ");
                visit(&bytes[start..end], |_, piece| piece.append(&mut line));
                line
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_controls_unicode_and_newlines_without_splitting_glyphs() {
        let bytes = "abあe\u{301}👩‍💻\nZ".as_bytes();
        let mut view = OutputView::new();
        for n in 1..=bytes.len() {
            view.update(&bytes[..n], 6);
        }
        assert_eq!(view.lines(bytes, 4), [" abあ", " e\u{301}👩‍💻", " Z"]);
        let bytes = b"\x00\x1b\xff\n";
        let mut view = OutputView::new();
        view.update(bytes, 10);
        assert_eq!(view.lines(bytes, 4), [r" \x00\x1B", r" \xFF", " "]);
        assert_eq!(input_preview(&[0x81, 0x82], 8), r"\x81\x82");
        assert_eq!(input_preview("あb".as_bytes(), 2), "あ");
    }

    #[test]
    fn completed_and_retracted_utf8_rewrap_the_previous_row() {
        let bytes = "abあ".as_bytes();
        let mut view = OutputView::new();
        for n in [1, 2, 3, 4, 5, 4, 3, 2, 1, 0] {
            view.update(&bytes[..n], 6);
            let mut fresh = OutputView::new();
            fresh.update(&bytes[..n], 6);
            assert_eq!(view.starts, fresh.starts);
        }
    }
}
