use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span, Text},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, State},
    interpreter::Change,
};

pub(super) fn source_text(app: &App, area: Rect) -> Text<'_> {
    let theme = &app.theme;
    let vm = &app.interpreter;
    let program = vm.program();
    let last = app.recent().next();
    let active = match (app.state, last) {
        (State::Error(error), _) => Some(error.position),
        (_, Some(event)) => Some(program.instructions[event.pc_before].position),
        _ => vm.current_position(),
    };
    let line = active.map_or(0, |pos| pos.line);
    let height = usize::from(area.height);
    let count = program.lines().len();
    let rows = program.lines().enumerate();
    let visible: Vec<_> = if matches!(height, 2 | 3) {
        // Prefer the next line in a two-row window. Backfill at EOF.
        let previous = rows
            .take(line)
            .rev()
            .filter(|(_, (_, text))| !text.trim().is_empty());
        let mut visible: Vec<_> = program
            .lines()
            .enumerate()
            .skip(line)
            .filter(|(_, (_, text))| !text.trim().is_empty())
            .take(height)
            .collect();
        for row in previous.take(height - visible.len().min(2)) {
            visible.insert(0, row);
        }
        visible.truncate(height);
        visible
    } else {
        let top = line
            .saturating_sub(height / 2)
            .min(count.saturating_sub(height));
        rows.skip(top).take(height).collect()
    };
    let digits = count.to_string().len();
    let width = usize::from(area.width).saturating_sub(digits + 3);
    let focus = active.map(|pos| pos.bytes().start);
    let jump = last
        .filter(|e| matches!(e.change, Change::Branch { taken: true, .. }))
        .and_then(|_| vm.current_position())
        .map(|p| p.bytes().start);
    let rewind = app.motion.rewind();
    let scope = app.motion.effects().find_map(|(event, t)| {
        let Change::Branch { taken, matching_pc } = event.change else {
            return None;
        };
        let from = event.pc_before;
        let head = if taken {
            let travel = if rewind.is_some() { 1. - t } else { t };
            let distance = (from.abs_diff(matching_pc) as f32 * travel).round() as usize;
            if from < matching_pc {
                from + distance
            } else {
                from - distance
            }
        } else {
            matching_pc
        };
        let pos = |pc: usize| program.instructions[pc].position.bytes().start;
        let range = pos(from.min(matching_pc))..=pos(from.max(matching_pc));
        Some((range, pos(head), t))
    });
    let recent: Vec<_> = app
        .recent()
        .take(4)
        .map(|e| program.instructions[e.pc_before].position.bytes().start)
        .collect();

    let lines = visible
        .into_iter()
        .map(|(i, (start, text))| {
            let current = active.is_some() && i == line;
            let mark = if current { '›' } else { ' ' };
            let color = if current { theme.active } else { theme.muted };
            let mut spans = vec![Span::styled(format!("{mark}{:>digits$}  ", i + 1), color)];
            if width < 3 {
                return Line::from(spans);
            }
            let anchor = focus
                .filter(|_| current)
                .or(jump)
                .filter(|&byte| (start..start + text.len()).contains(&byte))
                .map_or(0, |byte| byte - start);
            let (left, right) = window(text, anchor, width);
            if left > 0 {
                spans.push(Span::styled("…", theme.comment));
            }
            for (offset, glyph) in text[left..right].grapheme_indices(true) {
                let byte = start + left + offset;
                let mut style = if Some(byte) == focus {
                    let bg = if matches!(app.state, State::Error(_)) {
                        theme.error
                    } else {
                        theme.active
                    };
                    Style::new()
                        .fg(theme.ink)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD)
                } else if Some(byte) == jump {
                    Style::new()
                        .fg(theme.branch)
                        .add_modifier(Modifier::UNDERLINED)
                } else if recent.contains(&byte) {
                    Style::new().fg(theme.instruction(glyph.as_bytes()[0]))
                } else if "><+-.,[]".contains(glyph) {
                    Style::new().fg(if current { theme.text } else { theme.secondary })
                } else {
                    Style::new().fg(theme.comment)
                };
                if let Some((range, head, t)) = &scope
                    && range.contains(&byte)
                    && Some(byte) != focus
                {
                    let intensity = if byte == *head { 0.85 } else { 0.20 };
                    style = style.bg(super::glow::blend(
                        theme.panel,
                        theme.branch,
                        intensity * (1. - t),
                    ));
                    if byte == *head {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                }
                spans.push(Span::styled(display(glyph), style));
            }
            if right < text.len() {
                spans.push(Span::styled("…", theme.comment));
            }
            let row = Line::from(spans);
            if current {
                row.style(Style::new().bg(theme.panel))
            } else {
                row
            }
        })
        .collect::<Vec<_>>();
    Text::from(lines)
}

fn display(glyph: &str) -> &str {
    match glyph {
        "\t" => "    ",
        other if other.chars().any(char::is_control) => "·",
        other => other,
    }
}

// Scan outwards from the instruction, even on very long single-line programs.
fn window(text: &str, anchor: usize, width: usize) -> (usize, usize) {
    let mut left = anchor;
    let mut right = anchor;
    let mut remaining = width;
    let mut prefix = text[..anchor].grapheme_indices(true).rev().peekable();
    while let Some(&(index, glyph)) = prefix.peek() {
        let size = display(glyph).width();
        if size + width.div_ceil(2) > remaining {
            break;
        }
        left = index;
        remaining -= size;
        prefix.next();
    }
    for glyph in text[anchor..].graphemes(true) {
        let size = display(glyph).width();
        let markers = usize::from(left > 0) + usize::from(right + glyph.len() < text.len());
        if size + markers > remaining {
            break;
        }
        right += glyph.len();
        remaining -= size;
    }
    if right == text.len() {
        for (index, glyph) in prefix {
            let size = display(glyph).width();
            if size + usize::from(index > 0) > remaining {
                break;
            }
            left = index;
            remaining -= size;
        }
    }
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_fit_needs_no_ellipsis_even_when_focused_at_the_end() {
        for anchor in [0, 3, 7] {
            assert_eq!(window("++++++++", anchor, 8), (0, 8));
        }
        assert_eq!(window("あいう+", 9, 7), (0, 10));
    }
}
